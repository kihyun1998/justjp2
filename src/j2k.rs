//! J2K codestream decoding (ITU-T T.800 Annex A).
//!
//! Reads the main header, checks that the codestream uses only what the tile
//! decoder reads, gathers each tile's tile-parts, decodes every tile with
//! [`tcd::decode_tile`] and places it in the image.
//!
//! What is read: any number of tiles, each in any number of tile-parts,
//! with COD, COC, QCD, QCC and RGN in the main header or in a tile's first
//! tile-part header, each component coded and quantized as its own COC and
//! QCC say where it has them; the reversible 5/3 transform without
//! quantization, with or without
//! the reversible colour transform, or the irreversible 9/7 transform with
//! derived or expounded scalar quantization, with or without the irreversible
//! colour transform; all five progression orders, changed by POC in the main
//! header or in tile-part headers, any precinct sizes, SOP and
//! EPH markers, any number of layers and every code-block style flag of
//! Part 1; packet headers in the tile data or packed in PPM or PPT marker
//! segments; any sub-sampling of components and any image and tile offsets;
//! a region of interest by the Maxshift method.
//! Anything else T.800 allows is refused with
//! [`Jp2Error::UnsupportedFeature`]; what it does not allow, such as a
//! quantization style the transform does not take, is
//! [`Jp2Error::InvalidData`].

use std::collections::BTreeMap;

use crate::budget::{grow, Budget};
use crate::error::{Jp2Error, Result};
use crate::marker::*;
use crate::pi::Progression;
use crate::quantize::{self, StepSize};
use crate::stream::SliceReader;
use crate::t1::{CblkStyle, T1};
use crate::tcd::{
    self, ComponentCoding, Quantization, Rect, TileCoding, TileComponent, TilePackets,
    DEFAULT_PRECINCT_EXP,
};
use crate::types::ProgOrder;
use crate::{ChannelType, Component, Image, DEFAULT_LIMIT};

/// J2K codestream header information (parsed from SIZ, COD, COC, QCD, QCC
/// and RGN).
#[derive(Debug, Clone)]
pub struct J2kHeader {
    pub siz: SizMarker,
    pub cod: CodMarker,
    pub qcd: QcdMarker,
    /// The main header's QCC markers, by the index of the component each
    /// one is for.
    pub qcc: BTreeMap<u16, QcdMarker>,
    /// The main header's COC markers, by the index of the component each
    /// one is for.
    pub coc: BTreeMap<u16, CocMarker>,
    /// The main header's RGN markers, by the index of the component each
    /// one is for.
    pub rgn: BTreeMap<u16, RgnMarker>,
    /// The main header's POC marker.
    pub poc: Option<PocMarker>,
}

pub(crate) const MAX_PRECISION: u32 = 30;

/// Decode a J2K codestream.
pub fn j2k_decode(data: &[u8]) -> Result<Image> {
    j2k_decode_with_reduce(data, 0)
}

/// Decode a J2K codestream at a reduced resolution: the finest `reduce`
/// resolution levels of every tile-component are discarded, and each
/// component is the image of its resolution `NL − reduce`, of size
/// `ceil(width / 2^reduce)` × `ceil(height / 2^reduce)` on its grid.
///
/// # Errors
/// `InvalidData` when `reduce` exceeds the decomposition levels of a
/// tile-component;
/// `LimitExceeded` when the decode would allocate more than
/// [`DEFAULT_LIMIT`] bytes, counted as
/// [`decode_with_limit`](crate::decode_with_limit) counts them.
pub fn j2k_decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image> {
    j2k_decode_with_budget(data, reduce, &mut Budget::new(DEFAULT_LIMIT))
}

/// Decode a J2K codestream as [`j2k_decode_with_reduce`] does, charging to
/// `budget` each buffer [`decode_with_limit`](crate::decode_with_limit)
/// counts before allocating it.
///
/// # Errors
/// As [`j2k_decode_with_reduce`], with `LimitExceeded` at `budget`'s limit.
pub fn j2k_decode_with_budget(data: &[u8], reduce: u32, budget: &mut Budget) -> Result<Image> {
    let mut reader = SliceReader::new(data);
    let header = read_main_header(&mut reader, budget)?;
    check_main_header(&header)?;
    if header.stop != SOT {
        return Err(Jp2Error::InvalidData(
            "codestream has no tile-part".to_string(),
        ));
    }

    let siz = &header.siz;
    let image_rect = image_rect(siz);
    let origin = |c: &SizComp| reduced(component_rect(image_rect, c), reduce);
    budget.charge::<i32>(siz.comps.iter().map(origin).fold(0u64, |sum, r| {
        sum.saturating_add(u64::from(r.width()) * u64::from(r.height()))
    }))?;
    let num_comps = siz.comps.len() as u64;
    budget.charge::<Rect>(num_comps)?;
    budget.charge::<Vec<i32>>(num_comps)?;
    budget.charge::<Component>(num_comps)?;
    let origins: Vec<Rect> = siz.comps.iter().map(origin).collect();

    let (across, down) = tile_grid(siz);
    let ppm = if header.ppm.is_empty() {
        None
    } else {
        Some(ppm_series(&header.ppm, budget)?)
    };
    let tiles = read_tile_parts(
        data,
        &mut reader,
        siz,
        across * down,
        ppm.as_deref(),
        budget,
    )?;
    let mut main_coding: Option<TileCoding> = None;
    let mut blocks = T1::new(0, 0);

    let mut samples: Vec<Vec<i32>> = origins
        .iter()
        .map(|r| vec![0; r.width() as usize * r.height() as usize])
        .collect();

    for (index, tile) in tiles.iter().enumerate() {
        let rect = tile_rect(siz, index as u32);
        budget.charge::<TileComponent>(num_comps)?;
        let components: Vec<TileComponent> = siz
            .comps
            .iter()
            .map(|c| {
                let r = component_rect(rect, c);
                TileComponent {
                    x0: r.x0,
                    y0: r.y0,
                    x1: r.x1,
                    y1: r.y1,
                    precision: c.bit_depth(),
                    signed: c.is_signed(),
                    dx: u32::from(c.dx),
                    dy: u32::from(c.dy),
                }
            })
            .collect();
        let own = tile.cod.is_some()
            || tile.poc.is_some()
            || tile.qcd.is_some()
            || !tile.per_component.is_empty();
        let tile_own;
        let coding = if own {
            tile_own = tile_coding(&header, Some(tile), budget)?;
            &tile_own
        } else {
            match &main_coding {
                Some(coding) => coding,
                None => main_coding.insert(tile_coding(&header, None, budget)?),
            }
        };
        let packets = TilePackets {
            body: &tile.body,
            headers: tile.headers.as_deref(),
        };
        let decoded = tcd::decode_tile(
            packets,
            rect,
            &components,
            coding,
            reduce,
            budget,
            &mut blocks,
        )?;

        for (((comp, origin), out), image) in components
            .iter()
            .zip(&origins)
            .zip(decoded)
            .zip(samples.iter_mut())
        {
            let place = reduced(comp.rect(), reduce);
            let stride = (origin.x1 - origin.x0) as usize;
            let width = (place.x1 - place.x0) as usize;
            for (row, chunk) in out.chunks(width.max(1)).enumerate() {
                let y = (place.y0 - origin.y0) as usize + row;
                let start = y * stride + (place.x0 - origin.x0) as usize;
                image[start..start + chunk.len()].copy_from_slice(chunk);
            }
        }
    }

    let area = reduced(image_rect, reduce);
    let components = siz
        .comps
        .iter()
        .zip(origins)
        .zip(samples)
        .map(|((c, rect), data)| Component {
            data,
            x0: rect.x0,
            y0: rect.y0,
            width: rect.width(),
            height: rect.height(),
            precision: c.bit_depth(),
            signed: c.is_signed(),
            dx: u32::from(c.dx),
            dy: u32::from(c.dy),
            channel_type: ChannelType::Unspecified,
        })
        .collect();
    Ok(Image {
        x0: area.x0,
        y0: area.y0,
        width: area.width(),
        height: area.height(),
        components,
        color: None,
    })
}

/// Read just the J2K main header (SIZ, COD, COC, QCD, QCC and RGN) without
/// decoding tile data. The segments are read, not checked: a COD, COC or RGN
/// that `j2k_decode` refuses is returned as it is. The POC and PPM segments are
/// read too, though not returned: one that cannot be read, a second POC, or a
/// second PPM of one Zppm is `InvalidData` here as in `j2k_decode`.
pub fn j2k_read_header(data: &[u8]) -> Result<J2kHeader> {
    let mut reader = SliceReader::new(data);
    let main = read_main_header(&mut reader, &mut Budget::new(u64::MAX))?;
    Ok(J2kHeader {
        siz: main.siz,
        cod: main.cod,
        qcd: main.qcd,
        qcc: main.per_component.qcc.entries.into_iter().collect(),
        coc: main.per_component.coc.entries.into_iter().collect(),
        rgn: main.per_component.rgn.entries.into_iter().collect(),
        poc: main.poc,
    })
}

fn image_rect(siz: &SizMarker) -> Rect {
    Rect {
        x0: siz.x_offset,
        y0: siz.y_offset,
        x1: siz.width,
        y1: siz.height,
    }
}

fn tile_grid(siz: &SizMarker) -> (u32, u32) {
    (
        (siz.width - siz.tile_x_offset).div_ceil(siz.tile_width),
        (siz.height - siz.tile_y_offset).div_ceil(siz.tile_height),
    )
}

fn tile_rect(siz: &SizMarker, index: u32) -> Rect {
    let (across, _) = tile_grid(siz);
    let (p, q) = (index % across, index / across);
    let edge = |offset: u32, size: u32, n: u32| {
        (u64::from(offset) + u64::from(size) * u64::from(n)).min(u64::from(u32::MAX)) as u32
    };
    Rect {
        x0: edge(siz.tile_x_offset, siz.tile_width, p).max(siz.x_offset),
        y0: edge(siz.tile_y_offset, siz.tile_height, q).max(siz.y_offset),
        x1: edge(siz.tile_x_offset, siz.tile_width, p + 1).min(siz.width),
        y1: edge(siz.tile_y_offset, siz.tile_height, q + 1).min(siz.height),
    }
}

fn component_rect(rect: Rect, comp: &SizComp) -> Rect {
    let (dx, dy) = (u32::from(comp.dx), u32::from(comp.dy));
    Rect {
        x0: rect.x0.div_ceil(dx),
        y0: rect.y0.div_ceil(dy),
        x1: rect.x1.div_ceil(dx),
        y1: rect.y1.div_ceil(dy),
    }
}

fn reduced(rect: Rect, reduce: u32) -> Rect {
    tcd::resolution_rect(rect, reduce, 0)
}

fn tile_coding(
    header: &MainHeader,
    tile: Option<&TileData>,
    budget: &mut Budget,
) -> Result<TileCoding> {
    let tile_cod = tile.and_then(|t| t.cod.as_ref());
    let cod = tile_cod.unwrap_or(&header.cod);
    let tile_style = tile_cod.map(CodMarker::component_style);
    let main_style = header.cod.component_style();
    let none = TileData::default();
    let tile = tile.unwrap_or(&none);

    let num_comps = header.siz.num_comps;
    budget.charge::<ComponentCoding>(u64::from(num_comps))?;
    let mut components = Vec::with_capacity(usize::from(num_comps));
    for i in 0..num_comps {
        let style = tile
            .per_component
            .coc
            .get(i)
            .or(tile_style.as_ref())
            .or(header.per_component.coc.get(i))
            .unwrap_or(&main_style);
        let qcd = tile
            .per_component
            .qcc
            .get(i)
            .or(tile.qcd.as_ref())
            .or(header.per_component.qcc.get(i))
            .unwrap_or(&header.qcd);
        let shift = tile
            .per_component
            .rgn
            .get(i)
            .or(header.per_component.rgn.get(i))
            .map_or(0, |rgn| rgn.shift);
        components.push(component_coding(style, qcd, shift, budget)?);
    }
    let order = |code: u8, name: &str| {
        ProgOrder::from_u8(code)
            .ok_or_else(|| Jp2Error::InvalidData(format!("{name}: progression order {code}")))
    };
    let poc = tile.poc.as_ref().or(header.poc.as_ref());
    let progressions = match poc {
        Some(poc) => {
            budget.charge::<Progression>(poc.changes.len() as u64)?;
            let mut progressions = Vec::with_capacity(poc.changes.len());
            for change in &poc.changes {
                progressions.push(Progression {
                    order: order(change.order, "POC")?,
                    layer_end: u32::from(change.layer_end),
                    res_start: u32::from(change.res_start),
                    res_end: u32::from(change.res_end),
                    comp_start: u32::from(change.comp_start),
                    comp_end: u32::from(change.comp_end),
                });
            }
            progressions
        }
        None => {
            budget.charge::<Progression>(1)?;
            vec![Progression::whole(order(cod.prog_order, "COD")?)]
        }
    };
    Ok(TileCoding {
        num_layers: u32::from(cod.num_layers),
        progressions,
        from_poc: poc.is_some(),
        sop: cod.coding_style & 0x02 != 0,
        eph: cod.coding_style & 0x04 != 0,
        use_mct: cod.mct == 1,
        components,
    })
}

fn component_coding(
    style: &CocMarker,
    qcd: &QcdMarker,
    roi_shift: u8,
    budget: &mut Budget,
) -> Result<ComponentCoding> {
    let num_decomp = u32::from(style.num_decomp);
    budget.charge::<(u32, u32)>(u64::from(num_decomp) + 1)?;
    let precinct_exps = if style.coding_style & 0x01 != 0 {
        style
            .precinct_sizes
            .iter()
            .map(|&b| (u32::from(b & 0x0F), u32::from(b >> 4)))
            .collect()
    } else {
        vec![(DEFAULT_PRECINCT_EXP, DEFAULT_PRECINCT_EXP); num_decomp as usize + 1]
    };
    check_quantization(style.transform, qcd)?;
    Ok(ComponentCoding {
        num_decomp,
        cblk_w_exp: u32::from(style.cblk_width_exp) + 2,
        cblk_h_exp: u32::from(style.cblk_height_exp) + 2,
        precinct_exps,
        cblk_style: CblkStyle::from_bits_truncate(style.cblk_style),
        reversible: style.transform == 1,
        quantization: Quantization {
            guard_bits: u32::from(qcd.quant_style >> 5),
            step_sizes: step_sizes(qcd, num_decomp, budget)?,
        },
        roi_shift: u32::from(roi_shift),
    })
}

fn step_sizes(qcd: &QcdMarker, num_decomp: u32, budget: &mut Budget) -> Result<Vec<StepSize>> {
    let style = qcd.quant_style & 0x1F;
    let bands = 1 + 3 * u64::from(num_decomp);
    let signalled = qcd.stepsizes.len() as u64;
    let (needed, built) = if style == 1 {
        (1, bands)
    } else {
        (bands, signalled)
    };
    if signalled < needed {
        return Err(Jp2Error::InvalidData(format!(
            "QCD: {signalled} exponents for {needed} sub-bands"
        )));
    }
    budget.charge::<StepSize>(built)?;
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

struct MainHeader<'a> {
    siz: SizMarker,
    cod: CodMarker,
    qcd: QcdMarker,
    per_component: PerComponent,
    poc: Option<PocMarker>,
    ppm: ByIndex<u8, &'a [u8]>,
    unsupported: Option<u16>,
    stop: u16,
}

struct ByIndex<K, V> {
    entries: Vec<(K, V)>,
}

impl<K, V> Default for ByIndex<K, V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<K: Ord + Copy, V> ByIndex<K, V> {
    fn push(&mut self, index: K, value: V, budget: &mut Budget) -> Result<()> {
        grow(&mut self.entries, 1, budget)?;
        self.entries.push((index, value));
        Ok(())
    }

    fn sort(&mut self, second: impl Fn(K) -> Jp2Error) -> Result<()> {
        self.entries.sort_unstable_by_key(|&(index, _)| index);
        match self.entries.windows(2).find(|pair| pair[0].0 == pair[1].0) {
            Some(pair) => Err(second(pair[0].0)),
            None => Ok(()),
        }
    }

    fn get(&self, index: K) -> Option<&V> {
        self.entries
            .binary_search_by_key(&index, |&(at, _)| at)
            .ok()
            .map(|at| &self.entries[at].1)
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, value)| value)
    }
}

fn read_main_header<'a>(
    reader: &mut SliceReader<'a>,
    budget: &mut Budget,
) -> Result<MainHeader<'a>> {
    let soc = read_marker(reader)?;
    if soc != SOC {
        return Err(Jp2Error::InvalidData(format!(
            "expected SOC (0xFF4F), got 0x{soc:04X}"
        )));
    }

    let mut siz: Option<SizMarker> = None;
    let mut cod: Option<CodMarker> = None;
    let mut qcd: Option<QcdMarker> = None;
    let mut per_component = PerComponent::default();
    let mut poc: Option<PocMarker> = None;
    let mut ppm = ByIndex::default();
    let mut unsupported = None;
    let mut stop = 0;

    while reader.remaining() >= 2 {
        let marker = read_marker(reader)?;
        match marker {
            SIZ => siz = Some(read_siz_with_budget(reader, budget)?),
            COD => cod = Some(read_cod_with_budget(reader, budget)?),
            QCD => qcd = Some(read_qcd_with_budget(reader, budget)?),
            QCC | COC | RGN => {
                let siz = siz.as_ref().ok_or_else(|| {
                    Jp2Error::InvalidData(format!("marker 0x{marker:04X} before SIZ"))
                })?;
                per_component.read(reader, marker, siz, budget)?;
            }
            POC => {
                let siz = siz
                    .as_ref()
                    .ok_or_else(|| Jp2Error::InvalidData("POC before SIZ".to_string()))?;
                if poc.is_some() {
                    return Err(Jp2Error::InvalidData(
                        "a second POC in the main header".to_string(),
                    ));
                }
                poc = Some(read_poc_with_budget(reader, siz.num_comps, budget)?);
            }
            PPM => {
                let (index, headers) = read_packed_headers(reader, "PPM")?;
                ppm.push(index, headers, budget)?;
            }
            SOT | SOD | EOC => {
                stop = marker;
                break;
            }
            _ => {
                if !matches!(marker, TLM | PLM | CRG | COM) {
                    unsupported.get_or_insert(marker);
                }
                skip_segment(reader)?;
            }
        }
    }

    let siz = siz.ok_or_else(|| Jp2Error::InvalidData("missing SIZ marker".to_string()))?;
    let cod = cod.ok_or_else(|| Jp2Error::InvalidData("missing COD marker".to_string()))?;
    let qcd = qcd.ok_or_else(|| Jp2Error::InvalidData("missing QCD marker".to_string()))?;
    per_component.sort()?;
    ppm.sort(|index| Jp2Error::InvalidData(format!("a second PPM with Zppm {index}")))?;

    Ok(MainHeader {
        siz,
        cod,
        qcd,
        per_component,
        poc,
        ppm,
        unsupported,
        stop,
    })
}

#[derive(Default)]
struct PerComponent {
    qcc: ByIndex<u16, QcdMarker>,
    coc: ByIndex<u16, CocMarker>,
    rgn: ByIndex<u16, RgnMarker>,
}

impl PerComponent {
    fn read(
        &mut self,
        reader: &mut SliceReader,
        marker: u16,
        siz: &SizMarker,
        budget: &mut Budget,
    ) -> Result<()> {
        match marker {
            QCC => {
                let (comp, read) = read_qcc_with_budget(reader, siz.num_comps, budget)?;
                keep_for_component(&mut self.qcc, comp, read, siz, "QCC", budget)
            }
            COC => {
                let (comp, read) = read_coc_with_budget(reader, siz.num_comps, budget)?;
                keep_for_component(&mut self.coc, comp, read, siz, "COC", budget)
            }
            _ => {
                let (comp, read) = read_rgn(reader, siz.num_comps)?;
                keep_for_component(&mut self.rgn, comp, read, siz, "RGN", budget)
            }
        }
    }

    fn sort(&mut self) -> Result<()> {
        let second = |name: &'static str| {
            move |comp| {
                Jp2Error::InvalidData(format!(
                    "a second {name} for component {comp} in one header"
                ))
            }
        };
        self.qcc.sort(second("QCC"))?;
        self.coc.sort(second("COC"))?;
        self.rgn.sort(second("RGN"))
    }

    fn is_empty(&self) -> bool {
        self.qcc.is_empty() && self.coc.is_empty() && self.rgn.is_empty()
    }
}

fn keep_for_component<T>(
    kept: &mut ByIndex<u16, T>,
    comp: u16,
    marker: T,
    siz: &SizMarker,
    name: &str,
    budget: &mut Budget,
) -> Result<()> {
    if usize::from(comp) >= siz.comps.len() {
        return Err(Jp2Error::InvalidData(format!(
            "{name} for component {comp} of {}",
            siz.comps.len()
        )));
    }
    kept.push(comp, marker, budget)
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

fn check_main_header(header: &MainHeader) -> Result<()> {
    if let Some(marker) = header.unsupported {
        return Err(unsupported(format!(
            "marker 0x{marker:04X} in the main header"
        )));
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
    if u64::from(siz.tile_x_offset) + u64::from(siz.tile_width) <= u64::from(siz.x_offset)
        || u64::from(siz.tile_y_offset) + u64::from(siz.tile_height) <= u64::from(siz.y_offset)
    {
        return Err(Jp2Error::InvalidData(
            "SIZ: the first tile ends before the image offset".to_string(),
        ));
    }
    if siz.comps.len() > 16_384 {
        return Err(Jp2Error::InvalidData(format!(
            "SIZ: {} components",
            siz.comps.len()
        )));
    }
    let (across, down) = tile_grid(siz);
    if u64::from(across) * u64::from(down) > 65_535 {
        return Err(Jp2Error::InvalidData(format!(
            "SIZ: {across}x{down} tiles, more than a tile index can name"
        )));
    }
    for (i, c) in siz.comps.iter().enumerate() {
        if c.dx == 0 || c.dy == 0 {
            return Err(Jp2Error::InvalidData(format!(
                "SIZ: component {i} has a sub-sampling factor of 0"
            )));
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
    check_coding(&siz.comps, &header.cod)?;
    if let Some(poc) = &header.poc {
        check_poc(&siz.comps, poc)?;
    }
    check_per_component(&header.per_component)
}

fn check_poc(comps: &[SizComp], poc: &PocMarker) -> Result<()> {
    let wide = comps.len() >= 257;
    for change in &poc.changes {
        let invalid = |what: String| Err(Jp2Error::InvalidData(format!("POC: {what}")));
        if change.order > 4 {
            return invalid(format!("progression order {}", change.order));
        }
        if change.res_end <= change.res_start || change.res_end > 33 {
            return invalid(format!(
                "resolution levels {} to {}",
                change.res_start, change.res_end
            ));
        }
        if change.layer_end == 0 {
            return invalid("a change ending before layer 0".to_string());
        }
        let comp_end_max = if wide { 16_384 } else { 256 };
        if change.comp_end <= change.comp_start || change.comp_end > comp_end_max {
            return invalid(format!(
                "components {} to {}",
                change.comp_start, change.comp_end
            ));
        }
        check_position_order(comps, change.order, "POC")?;
    }
    Ok(())
}

fn check_per_component(per_component: &PerComponent) -> Result<()> {
    per_component.coc.values().try_for_each(check_coc)?;
    per_component.rgn.values().try_for_each(check_rgn)
}

fn check_rgn(rgn: &RgnMarker) -> Result<()> {
    if rgn.style != 0 {
        return Err(unsupported(format!("RGN: ROI style {}", rgn.style)));
    }
    Ok(())
}

fn check_coding(comps: &[SizComp], cod: &CodMarker) -> Result<()> {
    check_cod(cod)?;
    check_colour_transform(comps, cod)?;
    check_position_order(comps, cod.prog_order, "COD")
}

fn check_cod(cod: &CodMarker) -> Result<()> {
    if cod.coding_style & !0x07 != 0 {
        return Err(unsupported(format!(
            "COD: coding style 0x{:02X}",
            cod.coding_style
        )));
    }
    if cod.prog_order > 4 {
        return Err(Jp2Error::InvalidData(format!(
            "COD: progression order {}",
            cod.prog_order
        )));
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
    check_component_style("COD", &cod.component_style())
}

fn check_coc(coc: &CocMarker) -> Result<()> {
    if coc.coding_style & !0x01 != 0 {
        return Err(unsupported(format!(
            "COC: coding style 0x{:02X}",
            coc.coding_style
        )));
    }
    check_component_style("COC", coc)
}

fn check_component_style(name: &str, style: &CocMarker) -> Result<()> {
    if style.num_decomp > 32 {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: {} decomposition levels",
            style.num_decomp
        )));
    }
    if style.cblk_width_exp > 8
        || style.cblk_height_exp > 8
        || style.cblk_width_exp + style.cblk_height_exp > 8
    {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: code-block size exponents {} and {}",
            style.cblk_width_exp, style.cblk_height_exp
        )));
    }
    if style.cblk_style & 0xC0 != 0 {
        return Err(unsupported(format!(
            "{name}: code-block style 0x{:02X}, outside ITU-T T.800",
            style.cblk_style
        )));
    }
    if let Some(r) = style
        .precinct_sizes
        .iter()
        .skip(1)
        .position(|&b| b & 0x0F == 0 || b >> 4 == 0)
    {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: a precinct exponent of 0 at resolution {}",
            r + 1
        )));
    }
    if style.transform > 1 {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: wavelet transform {}",
            style.transform
        )));
    }
    Ok(())
}

fn check_quantization(transform: u8, qcd: &QcdMarker) -> Result<()> {
    let style = qcd.quant_style & 0x1F;
    let transform = match (transform, style) {
        (1, 0) | (0, 1) | (0, 2) => return Ok(()),
        (1, _) => "reversible",
        _ => "irreversible 9/7",
    };
    Err(Jp2Error::InvalidData(format!(
        "QCD: quantization style {style} with the {transform} transform"
    )))
}

fn check_position_order(comps: &[SizComp], code: u8, name: &str) -> Result<()> {
    let order = ProgOrder::from_u8(code);
    let uneven = comps
        .iter()
        .position(|c| !c.dx.is_power_of_two() || !c.dy.is_power_of_two());
    match (order, uneven) {
        (Some(ProgOrder::Rpcl | ProgOrder::Pcrl), Some(i)) => Err(Jp2Error::InvalidData(format!(
            "{name}: progression order {code} with component {i} sub-sampled by a factor that is \
             not a power of two"
        ))),
        _ => Ok(()),
    }
}

fn check_colour_transform(comps: &[SizComp], cod: &CodMarker) -> Result<()> {
    let differ =
        |a: &SizComp, b: &SizComp| (a.dx, a.dy, a.bit_depth()) != (b.dx, b.dy, b.bit_depth());
    match comps {
        [first, second, third, ..]
            if cod.mct == 1 && (differ(first, second) || differ(first, third)) =>
        {
            Err(Jp2Error::InvalidData(
                "COD: the colour transform over components of differing sub-sampling or precision"
                    .to_string(),
            ))
        }
        _ => Ok(()),
    }
}

#[derive(Default)]
struct TileData {
    cod: Option<CodMarker>,
    poc: Option<PocMarker>,
    qcd: Option<QcdMarker>,
    per_component: PerComponent,
    body: Vec<u8>,
    headers: Option<Vec<u8>>,
    parts: u32,
}

fn ppm_series(segments: &ByIndex<u8, &[u8]>, budget: &mut Budget) -> Result<Vec<u8>> {
    let mut series = Vec::with_capacity(segments.values().map(|s| s.len()).sum());
    for segment in segments.values() {
        series.extend_from_slice(segment);
    }
    let mut end = 0;
    budget.charge::<(u8, usize)>(segments.entries.len() as u64)?;
    let ends: Vec<(u8, usize)> = segments
        .entries
        .iter()
        .map(|&(index, segment)| {
            end += segment.len();
            (index, end)
        })
        .collect();
    let mut walk = SliceReader::new(&series);
    let mut entry = 0u32;
    while walk.remaining() > 0 {
        let start = walk.tell();
        if let Some((index, _)) = ends
            .iter()
            .find(|&&(_, end)| start < end && end < start + 4)
        {
            return Err(Jp2Error::InvalidData(format!(
                "PPM: the segment with Zppm {index} ends inside an Nppm"
            )));
        }
        let length = walk.read_u32_be()? as usize;
        if length > walk.remaining() {
            return Err(Jp2Error::InvalidData(format!(
                "PPM: Nppm of {length} bytes in entry {entry} runs past the PPM data"
            )));
        }
        walk.read_bytes(length)?;
        entry += 1;
    }
    Ok(series)
}

struct PpmEntries<'a> {
    reader: SliceReader<'a>,
    read: u32,
}

impl<'a> PpmEntries<'a> {
    fn next_entry(&mut self) -> Result<&'a [u8]> {
        if self.reader.remaining() == 0 {
            return Err(Jp2Error::InvalidData(format!(
                "PPM: no Nppm for tile-part {} of the codestream",
                self.read
            )));
        }
        self.read += 1;
        let length = self.reader.read_u32_be()? as usize;
        self.reader.read_bytes(length)
    }
}

fn read_tile_parts(
    data: &[u8],
    reader: &mut SliceReader,
    siz: &SizMarker,
    num_tiles: u32,
    ppm: Option<&[u8]>,
    budget: &mut Budget,
) -> Result<Vec<TileData>> {
    let mut ppm = ppm.map(|data| PpmEntries {
        reader: SliceReader::new(data),
        read: 0,
    });
    budget.charge::<TileData>(u64::from(num_tiles))?;
    let mut tiles: Vec<TileData> = (0..num_tiles).map(|_| TileData::default()).collect();

    loop {
        let sot_start = reader.tell() - 2;
        let sot = read_sot(reader)?;
        let tile = tiles.get_mut(usize::from(sot.tile_index)).ok_or_else(|| {
            Jp2Error::InvalidData(format!(
                "SOT: tile {} of a grid of {num_tiles}",
                sot.tile_index
            ))
        })?;
        if u32::from(sot.tile_part_no) != tile.parts {
            return Err(Jp2Error::InvalidData(format!(
                "SOT: tile-part {} of tile {} where tile-part {} is next",
                sot.tile_part_no, sot.tile_index, tile.parts
            )));
        }
        if sot.num_tile_parts != 0 && sot.tile_part_no >= sot.num_tile_parts {
            return Err(Jp2Error::InvalidData(format!(
                "SOT: tile-part {} of a tile in {}",
                sot.tile_part_no, sot.num_tile_parts
            )));
        }
        let first = tile.parts == 0;
        tile.parts += 1;
        let mut header_poc = false;
        let mut ppt = ByIndex::default();

        loop {
            let marker = read_marker(reader)?;
            match marker {
                SOD => break,
                PLT | COM => skip_segment(reader)?,
                POC => {
                    if header_poc {
                        return Err(Jp2Error::InvalidData(
                            "a second POC in a tile-part header".to_string(),
                        ));
                    }
                    header_poc = true;
                    let read = read_poc_with_budget(reader, siz.num_comps, budget)?;
                    check_poc(&siz.comps, &read)?;
                    match &mut tile.poc {
                        Some(poc) if !first => {
                            grow(&mut poc.changes, read.changes.len(), budget)?;
                            poc.changes.extend(read.changes);
                        }
                        None if first => tile.poc = Some(read),
                        _ => {
                            return Err(Jp2Error::InvalidData(format!(
                                "POC in tile-part {} of tile {} whose first tile-part has none",
                                sot.tile_part_no, sot.tile_index
                            )))
                        }
                    }
                }
                COD | QCD | COC | QCC | RGN if !first => {
                    return Err(Jp2Error::InvalidData(format!(
                        "marker 0x{marker:04X} in a tile-part header other than the first"
                    )))
                }
                COD if tile.cod.is_none() => {
                    let cod = read_cod_with_budget(reader, budget)?;
                    check_coding(&siz.comps, &cod)?;
                    tile.cod = Some(cod);
                }
                QCD if tile.qcd.is_none() => tile.qcd = Some(read_qcd_with_budget(reader, budget)?),
                QCC | COC | RGN => tile.per_component.read(reader, marker, siz, budget)?,
                COD | QCD => {
                    return Err(Jp2Error::InvalidData(format!(
                        "a second marker 0x{marker:04X} in a tile-part header"
                    )))
                }
                PPT => {
                    if ppm.is_some() {
                        return Err(Jp2Error::InvalidData(
                            "PPT in a codestream whose main header has PPM".to_string(),
                        ));
                    }
                    let (index, headers) = read_packed_headers(reader, "PPT")?;
                    ppt.push(index, headers, budget)?;
                }
                _ => {
                    return Err(Jp2Error::InvalidData(format!(
                        "marker 0x{marker:04X} in a tile-part header"
                    )))
                }
            }
        }
        if first {
            tile.per_component.sort()?;
            check_per_component(&tile.per_component)?;
        }
        ppt.sort(|index| {
            Jp2Error::InvalidData(format!(
                "a second PPT with Zppt {index} in a tile-part header"
            ))
        })?;
        if let Some(entries) = &mut ppm {
            let entry = entries.next_entry()?;
            let headers = tile.headers.get_or_insert_with(Vec::new);
            grow(headers, entry.len(), budget)?;
            headers.extend_from_slice(entry);
        } else if !ppt.is_empty() {
            if tile.headers.is_none() && !tile.body.is_empty() {
                return Err(Jp2Error::InvalidData(format!(
                    "PPT in tile-part {} of tile {} whose earlier tile-parts carry their packet \
                     headers in their data",
                    sot.tile_part_no, sot.tile_index
                )));
            }
            let headers = tile.headers.get_or_insert_with(Vec::new);
            grow(headers, ppt.values().map(|s| s.len()).sum(), budget)?;
            for &segment in ppt.values() {
                headers.extend_from_slice(segment);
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
        grow(&mut tile.body, end - body_start, budget)?;
        tile.body.extend_from_slice(&data[body_start..end]);

        reader.seek(end)?;
        if sot.tile_part_len == 0 || reader.remaining() < 2 || read_marker(reader)? != SOT {
            break;
        }
    }

    if let Some(missing) = tiles.iter().position(|t| t.parts == 0) {
        return Err(Jp2Error::InvalidData(format!(
            "tile {missing} has no tile-part"
        )));
    }
    Ok(tiles)
}
