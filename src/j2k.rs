//! J2K codestream decoding (ITU-T T.800 Annex A).
//!
//! Reads the main header, checks that the codestream uses only what the tile
//! decoder reads, finds the tile's data and hands it to [`tcd::decode_tile`].
//!
//! What is read: one tile in one tile-part; the reversible 5/3 transform
//! without quantization, with or without the reversible colour transform, or
//! the irreversible 9/7 transform with derived or expounded scalar
//! quantization, with or without the irreversible colour transform; LRCP
//! progression, default precincts, no SOP or EPH markers, no code-block
//! style flags, components without sub-sampling and an image without
//! offsets. Anything else T.800 allows is refused with
//! [`Jp2Error::UnsupportedFeature`]; what it does not allow, such as a
//! quantization style the transform does not take, is
//! [`Jp2Error::InvalidData`].

use crate::error::{Jp2Error, Result};
use crate::marker::*;
use crate::quantize::{self, StepSize};
use crate::stream::SliceReader;
use crate::tcd::{self, TcdComponent, TileCoding, TileComponent};

/// J2K codestream header information (parsed from SIZ + COD + QCD).
#[derive(Debug, Clone)]
pub struct J2kHeader {
    pub siz: SizMarker,
    pub cod: CodMarker,
    pub qcd: QcdMarker,
}

const MAX_PRECISION: u32 = 30;

/// Decode a J2K codestream.
///
/// # Returns
/// A tuple of (per-component samples, component info).
pub fn j2k_decode(data: &[u8]) -> Result<(Vec<Vec<i32>>, Vec<TcdComponent>)> {
    let mut reader = SliceReader::new(data);
    let (header, others, stop) = read_main_header(&mut reader)?;
    check_main_header(&header, &others)?;
    let step_sizes = step_sizes(&header.qcd, u32::from(header.cod.num_decomp))?;
    if stop != SOT {
        return Err(Jp2Error::InvalidData(
            "codestream has no tile-part".to_string(),
        ));
    }

    let body = read_tile_part(data, &mut reader)?;

    let siz = &header.siz;
    let tx0 = siz.tile_x_offset.max(siz.x_offset);
    let ty0 = siz.tile_y_offset.max(siz.y_offset);
    let tx1 = siz
        .tile_x_offset
        .saturating_add(siz.tile_width)
        .min(siz.width);
    let ty1 = siz
        .tile_y_offset
        .saturating_add(siz.tile_height)
        .min(siz.height);

    let components: Vec<TileComponent> = siz
        .comps
        .iter()
        .map(|c| {
            let (dx, dy) = (u32::from(c.dx), u32::from(c.dy));
            TileComponent {
                x0: tx0.div_ceil(dx),
                y0: ty0.div_ceil(dy),
                x1: tx1.div_ceil(dx),
                y1: ty1.div_ceil(dy),
                precision: c.bit_depth(),
                signed: c.is_signed(),
            }
        })
        .collect();

    let coding = TileCoding {
        num_decomp: u32::from(header.cod.num_decomp),
        cblk_w_exp: u32::from(header.cod.cblk_width_exp) + 2,
        cblk_h_exp: u32::from(header.cod.cblk_height_exp) + 2,
        num_layers: u32::from(header.cod.num_layers),
        reversible: header.cod.transform == 1,
        use_mct: header.cod.mct == 1,
        guard_bits: u32::from(header.qcd.quant_style >> 5),
        step_sizes,
    };

    let samples = tcd::decode_tile(body, &components, &coding)?;

    let info = components
        .iter()
        .zip(&siz.comps)
        .map(|(c, s)| TcdComponent {
            width: c.width(),
            height: c.height(),
            precision: c.precision,
            signed: c.signed,
            dx: u32::from(s.dx),
            dy: u32::from(s.dy),
        })
        .collect();

    Ok((samples, info))
}

/// Decode a J2K codestream at a reduced resolution.
///
/// Only `reduce == 0` is decoded; reduced-resolution decoding of standard
/// codestreams is not implemented yet.
///
/// # Errors
/// `UnsupportedFeature` for `reduce > 0`.
pub fn j2k_decode_with_reduce(
    data: &[u8],
    reduce: u32,
) -> Result<(Vec<Vec<i32>>, Vec<TcdComponent>)> {
    if reduce > 0 {
        return Err(Jp2Error::UnsupportedFeature(
            "decoding at a reduced resolution".to_string(),
        ));
    }
    j2k_decode(data)
}

/// Read just the J2K header (SIZ + COD + QCD) without decoding tile data.
pub fn j2k_read_header(data: &[u8]) -> Result<J2kHeader> {
    let mut reader = SliceReader::new(data);
    read_main_header(&mut reader).map(|(header, _, _)| header)
}

fn step_sizes(qcd: &QcdMarker, num_decomp: u32) -> Result<Vec<StepSize>> {
    let style = qcd.quant_style & 0x1F;
    let bands = if style == 1 {
        1
    } else {
        1 + 3 * num_decomp as usize
    };
    if qcd.stepsizes.len() < bands {
        return Err(Jp2Error::InvalidData(format!(
            "QCD: {} exponents for {bands} sub-bands",
            qcd.stepsizes.len()
        )));
    }
    match style {
        0 => Ok(qcd
            .stepsizes
            .iter()
            .map(|&s| StepSize {
                exponent: (s >> 3) as u8,
                mantissa: 0,
            })
            .collect()),
        1 => quantize::derive_step_sizes(StepSize::from_u16(qcd.stepsizes[0]), num_decomp)
            .ok_or_else(|| {
                Jp2Error::InvalidData("QCD: a derived step size exponent falls below 0".to_string())
            }),
        _ => Ok(qcd
            .stepsizes
            .iter()
            .map(|&s| StepSize::from_u16(s))
            .collect()),
    }
}

fn read_main_header(reader: &mut SliceReader) -> Result<(J2kHeader, Vec<u16>, u16)> {
    let soc = read_marker(reader)?;
    if soc != SOC {
        return Err(Jp2Error::InvalidData(format!(
            "expected SOC (0xFF4F), got 0x{soc:04X}"
        )));
    }

    let mut siz: Option<SizMarker> = None;
    let mut cod: Option<CodMarker> = None;
    let mut qcd: Option<QcdMarker> = None;
    let mut others = Vec::new();
    let mut stop = 0;

    while reader.remaining() >= 2 {
        let marker = read_marker(reader)?;
        match marker {
            SIZ => siz = Some(read_siz(reader)?),
            COD => cod = Some(read_cod(reader)?),
            QCD => qcd = Some(read_qcd(reader)?),
            SOT | SOD | EOC => {
                stop = marker;
                break;
            }
            _ => {
                others.push(marker);
                skip_segment(reader)?;
            }
        }
    }

    let siz = siz.ok_or_else(|| Jp2Error::InvalidData("missing SIZ marker".to_string()))?;
    let cod = cod.ok_or_else(|| Jp2Error::InvalidData("missing COD marker".to_string()))?;
    let qcd = qcd.ok_or_else(|| Jp2Error::InvalidData("missing QCD marker".to_string()))?;

    Ok((J2kHeader { siz, cod, qcd }, others, stop))
}

fn skip_segment(reader: &mut SliceReader) -> Result<()> {
    let len = reader.read_u16_be()? as usize;
    if len < 2 {
        return Err(Jp2Error::InvalidData(format!(
            "marker segment length {len}"
        )));
    }
    reader.skip(len - 2)
}

fn unsupported(what: impl Into<String>) -> Jp2Error {
    Jp2Error::UnsupportedFeature(what.into())
}

fn check_main_header(header: &J2kHeader, others: &[u16]) -> Result<()> {
    for &marker in others {
        match marker {
            COC => return Err(unsupported("COC marker (per-component coding style)")),
            QCC => return Err(unsupported("QCC marker (per-component quantization)")),
            RGN => return Err(unsupported("RGN marker (region of interest)")),
            POC => return Err(unsupported("POC marker (progression order change)")),
            PPM => return Err(unsupported("PPM marker (packed packet headers)")),
            TLM | PLM | CRG | COM => {}
            _ => {
                return Err(unsupported(format!(
                    "marker 0x{marker:04X} in the main header"
                )))
            }
        }
    }

    let siz = &header.siz;
    if siz.x_offset >= siz.width || siz.y_offset >= siz.height {
        return Err(Jp2Error::InvalidData("SIZ: empty image area".to_string()));
    }
    if siz.tile_width == 0 || siz.tile_height == 0 {
        return Err(Jp2Error::InvalidData("SIZ: zero tile size".to_string()));
    }
    if siz.tile_x_offset > siz.x_offset || siz.tile_y_offset > siz.y_offset {
        return Err(Jp2Error::InvalidData(
            "SIZ: tile offset beyond the image offset".to_string(),
        ));
    }
    if siz.x_offset != 0 || siz.y_offset != 0 {
        return Err(unsupported("image offset"));
    }
    let tiles_across = (siz.width - siz.tile_x_offset).div_ceil(siz.tile_width);
    let tiles_down = (siz.height - siz.tile_y_offset).div_ceil(siz.tile_height);
    if tiles_across != 1 || tiles_down != 1 {
        return Err(unsupported(format!(
            "{tiles_across}x{tiles_down} tiles; one tile is decoded"
        )));
    }
    for (i, c) in siz.comps.iter().enumerate() {
        if c.dx == 0 || c.dy == 0 {
            return Err(Jp2Error::InvalidData(format!(
                "SIZ: component {i} has a sub-sampling factor of 0"
            )));
        }
        if c.dx != 1 || c.dy != 1 {
            return Err(unsupported(format!("sub-sampled component {i}")));
        }
        let precision = c.bit_depth();
        if precision > 38 {
            return Err(Jp2Error::InvalidData(format!(
                "SIZ: component {i} precision {precision}"
            )));
        }
        if precision > MAX_PRECISION {
            return Err(unsupported(format!(
                "component {i} precision {precision}; at most {MAX_PRECISION} is decoded"
            )));
        }
    }

    let cod = &header.cod;
    if cod.coding_style & 0x01 != 0 {
        return Err(unsupported("precinct sizes other than the default"));
    }
    if cod.coding_style & 0x02 != 0 {
        return Err(unsupported("SOP markers"));
    }
    if cod.coding_style & 0x04 != 0 {
        return Err(unsupported("EPH markers"));
    }
    if cod.coding_style & !0x07 != 0 {
        return Err(unsupported(format!(
            "coding style 0x{:02X}",
            cod.coding_style
        )));
    }
    match cod.prog_order {
        0 => {}
        1..=4 => {
            return Err(unsupported(format!(
                "progression order {}; LRCP is decoded",
                cod.prog_order
            )))
        }
        p => return Err(Jp2Error::InvalidData(format!("COD: progression order {p}"))),
    }
    if cod.num_layers == 0 {
        return Err(Jp2Error::InvalidData("COD: zero layers".to_string()));
    }
    if cod.mct > 1 {
        return Err(Jp2Error::InvalidData(format!(
            "COD: multiple component transform {}",
            cod.mct
        )));
    }
    if cod.num_decomp > 32 {
        return Err(Jp2Error::InvalidData(format!(
            "COD: {} decomposition levels",
            cod.num_decomp
        )));
    }
    if cod.cblk_width_exp > 8
        || cod.cblk_height_exp > 8
        || cod.cblk_width_exp + cod.cblk_height_exp > 8
    {
        return Err(Jp2Error::InvalidData(format!(
            "COD: code-block size exponents {} and {}",
            cod.cblk_width_exp, cod.cblk_height_exp
        )));
    }
    if cod.cblk_style != 0 {
        return Err(unsupported(format!(
            "code-block style 0x{:02X}",
            cod.cblk_style
        )));
    }
    let style = header.qcd.quant_style & 0x1F;
    let transform = match (cod.transform, style) {
        (1, 0) | (0, 1) | (0, 2) => return Ok(()),
        (1, _) => "reversible",
        (0, _) => "irreversible 9/7",
        (t, _) => return Err(Jp2Error::InvalidData(format!("COD: wavelet transform {t}"))),
    };
    Err(Jp2Error::InvalidData(format!(
        "QCD: quantization style {style} with the {transform} transform"
    )))
}

fn read_tile_part<'a>(data: &'a [u8], reader: &mut SliceReader) -> Result<&'a [u8]> {
    let sot_start = reader.tell() - 2;
    let sot = read_sot(reader)?;
    if sot.tile_index != 0 {
        return Err(Jp2Error::InvalidData(format!(
            "SOT: tile {} in a codestream of one tile",
            sot.tile_index
        )));
    }
    if sot.tile_part_no != 0 || sot.num_tile_parts > 1 {
        return Err(unsupported("a tile in more than one tile-part"));
    }

    loop {
        let marker = read_marker(reader)?;
        match marker {
            SOD => break,
            PLT | COM => skip_segment(reader)?,
            COD | COC | QCD | QCC | RGN | POC | PPT => {
                return Err(unsupported(format!(
                    "marker 0x{marker:04X} in a tile-part header"
                )))
            }
            _ => {
                return Err(Jp2Error::InvalidData(format!(
                    "marker 0x{marker:04X} in a tile-part header"
                )))
            }
        }
    }
    let body_start = reader.tell();

    let end = if sot.tile_part_len == 0 {
        if data.ends_with(&EOC.to_be_bytes()) {
            data.len() - 2
        } else {
            data.len()
        }
    } else {
        sot_start
            .checked_add(sot.tile_part_len as usize)
            .filter(|&end| end >= body_start && end <= data.len())
            .ok_or_else(|| {
                Jp2Error::InvalidData(format!(
                    "SOT: tile-part length {} does not fit the codestream",
                    sot.tile_part_len
                ))
            })?
    };

    if data.get(end..end + 2) == Some(&SOT.to_be_bytes()[..]) {
        return Err(unsupported("a tile in more than one tile-part"));
    }

    Ok(&data[body_start..end])
}
