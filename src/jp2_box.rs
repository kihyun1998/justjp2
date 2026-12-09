/// Phase 10: JP2 Box Parser
///
/// JP2 wraps a J2K codestream in a box-based file format (ISO 15444-1 Annex I).
use crate::budget::Budget;
use crate::error::{Jp2Error, Result};
use crate::j2k;
use crate::stream::{SliceReader, VecWriter};
use crate::{ChannelType, ColorSpec};

// ── Box type constants (4-byte big-endian) ──

pub const JP2_JP: u32 = 0x6A502020; // JPEG 2000 signature
pub const JP2_FTYP: u32 = 0x66747970; // File type
pub const JP2_JP2H: u32 = 0x6A703268; // JP2 header (super box)
pub const JP2_IHDR: u32 = 0x69686472; // Image header
pub const JP2_COLR: u32 = 0x636F6C72; // Color specification
pub const JP2_JP2C: u32 = 0x6A703263; // Contiguous codestream
pub const JP2_PCLR: u32 = 0x70636C72; // Palette
pub const JP2_CMAP: u32 = 0x636D6170; // Component mapping
pub const JP2_CDEF: u32 = 0x63646566; // Channel definition
pub const JP2_RES: u32 = 0x72657320; // Resolution (super box)

/// JP2 signature magic value (content of the JP box)
pub const JP2_SIGNATURE: u32 = 0x0D0A870A;

/// JP2 brand value "jp2\040"
pub const JP2_BRAND: u32 = 0x6A703220;

// ── Box header ──

/// A JP2 box header
#[derive(Debug, Clone)]
pub struct BoxHeader {
    pub box_type: u32,
    /// Total box length including header (0 = to end of file)
    pub length: u64,
    /// 8 for normal, 16 for extended length
    pub header_size: u8,
}

/// Read a box header from stream.
pub fn read_box_header(reader: &mut SliceReader) -> Result<BoxHeader> {
    let lbox = reader.read_u32_be()? as u64;
    let tbox = reader.read_u32_be()?;

    let (length, header_size) = if lbox == 1 {
        // Extended length: next 8 bytes are the real length
        let xl = reader.read_u64_be()?;
        (xl, 16u8)
    } else if lbox == 0 {
        // Box extends to end of file
        (0u64, 8u8)
    } else {
        (lbox, 8u8)
    };

    Ok(BoxHeader {
        box_type: tbox,
        length,
        header_size,
    })
}

/// Write a normal box header (8-byte header).
/// `data_len` is the length of the box content (not including header).
pub fn write_box_header(writer: &mut VecWriter, box_type: u32, data_len: u64) {
    let total = data_len + 8;
    writer.write_u32_be(total as u32);
    writer.write_u32_be(box_type);
}

/// Write an extended-length box header (16-byte header).
/// `data_len` is the length of the box content (not including header).
pub fn write_box_header_xl(writer: &mut VecWriter, box_type: u32, data_len: u64) {
    let total = data_len + 16;
    writer.write_u32_be(1); // signals extended length
    writer.write_u32_be(box_type);
    writer.write_u64_be(total);
}

// ── Image Header Box (IHDR) ──

#[derive(Debug, Clone)]
pub struct IhdrBox {
    pub height: u32,
    pub width: u32,
    pub num_comps: u16,
    /// Bits per component (7 bits precision + sign bit at bit 7)
    pub bpc: u8,
    /// Compression type: 7 = JPEG 2000
    pub compression: u8,
    /// Unknown colorspace flag
    pub unk_colorspace: u8,
    /// Intellectual property flag
    pub ipr: u8,
}

/// Read an IHDR box payload (14 bytes).
pub fn read_ihdr(reader: &mut SliceReader) -> Result<IhdrBox> {
    let height = reader.read_u32_be()?;
    let width = reader.read_u32_be()?;
    let num_comps = reader.read_u16_be()?;
    let bpc = reader.read_u8()?;
    let compression = reader.read_u8()?;
    let unk_colorspace = reader.read_u8()?;
    let ipr = reader.read_u8()?;

    if compression != 7 {
        return Err(Jp2Error::UnsupportedFeature(format!(
            "IHDR compression type {compression}, expected 7"
        )));
    }

    Ok(IhdrBox {
        height,
        width,
        num_comps,
        bpc,
        compression,
        unk_colorspace,
        ipr,
    })
}

/// Write an IHDR box payload (14 bytes) to the writer.
pub fn write_ihdr(writer: &mut VecWriter, ihdr: &IhdrBox) {
    writer.write_u32_be(ihdr.height);
    writer.write_u32_be(ihdr.width);
    writer.write_u16_be(ihdr.num_comps);
    writer.write_u8(ihdr.bpc);
    writer.write_u8(ihdr.compression);
    writer.write_u8(ihdr.unk_colorspace);
    writer.write_u8(ihdr.ipr);
}

// ── Color Specification Box (COLR) ──

/// Enumerated color space: sRGB
pub const CS_SRGB: u32 = 16;
/// Enumerated color space: grayscale
pub const CS_GRAYSCALE: u32 = 17;
/// Enumerated color space: YCC
pub const CS_YCC: u32 = 18;

/// Read a COLR box's content (T.800 I.5.3.3): method 1 as its EnumCS,
/// method 2 as its ICC profile, and `None` for any other method, which
/// I.5.3.3 says to ignore. Bytes past EnumCS are ignored.
///
/// # Errors
/// `InvalidData` for content shorter than METH, PREC and APPROX, or of
/// method 1 without the four bytes of EnumCS.
pub fn read_colr(body: &[u8]) -> Result<Option<ColorSpec>> {
    match body {
        [1, _, _, rest @ ..] => match rest {
            [a, b, c, d, ..] => Ok(Some(ColorSpec::Enumerated(u32::from_be_bytes([
                *a, *b, *c, *d,
            ])))),
            _ => Err(invalid("colr: method 1 without its EnumCS")),
        },
        [2, _, _, profile @ ..] => Ok(Some(ColorSpec::Icc(profile.to_vec()))),
        [_, _, _, ..] => Ok(None),
        _ => Err(invalid("colr: shorter than METH, PREC and APPROX")),
    }
}

/// Write a COLR box's content: the method of `color`, PREC and APPROX of
/// 0, then its EnumCS or its ICC profile.
pub fn write_colr(writer: &mut VecWriter, color: &ColorSpec) {
    match color {
        ColorSpec::Enumerated(cs) => {
            writer.write_bytes(&[1, 0, 0]);
            writer.write_u32_be(*cs);
        }
        ColorSpec::Icc(profile) => {
            writer.write_bytes(&[2, 0, 0]);
            writer.write_bytes(profile);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Palette {
    pub(crate) entries: usize,
    pub(crate) columns: Vec<PaletteColumn>,
    pub(crate) values: Vec<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PaletteColumn {
    pub(crate) precision: u32,
    pub(crate) signed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelMapping {
    pub(crate) component: u16,
    pub(crate) column: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelDescription {
    pub(crate) channel: u16,
    pub(crate) channel_type: ChannelType,
    pub(crate) association: u16,
}

pub(crate) fn invalid(what: impl Into<String>) -> Jp2Error {
    Jp2Error::InvalidData(what.into())
}

pub(crate) fn read_palette(body: &[u8], budget: &mut Budget) -> Result<Palette> {
    let [e0, e1, count, rest @ ..] = body else {
        return Err(invalid("pclr: shorter than NE and NPC"));
    };
    let entries = usize::from(u16::from_be_bytes([*e0, *e1]));
    if !(1..=1024).contains(&entries) {
        return Err(invalid(format!("pclr: {entries} entries, not 1 to 1024")));
    }
    let count = usize::from(*count);
    if count == 0 {
        return Err(invalid("pclr: no palette columns"));
    }
    let (depths, table) = rest
        .split_at_checked(count)
        .ok_or_else(|| invalid("pclr: shorter than its column depths"))?;
    budget.charge::<PaletteColumn>(count as u64)?;
    let mut columns = Vec::with_capacity(count);
    for (i, &b) in depths.iter().enumerate() {
        let precision = u32::from(b & 0x7F) + 1;
        if precision > j2k::MAX_PRECISION {
            return Err(Jp2Error::UnsupportedFeature(format!(
                "pclr: palette column {i} of {precision} bits; at most {} is decoded",
                j2k::MAX_PRECISION
            )));
        }
        columns.push(PaletteColumn {
            precision,
            signed: b & 0x80 != 0,
        });
    }
    budget.charge::<usize>(count as u64)?;
    let widths: Vec<usize> = columns
        .iter()
        .map(|c| c.precision.div_ceil(8) as usize)
        .collect();
    let entry_len: usize = widths.iter().sum();
    if table.len() < entries * entry_len {
        return Err(invalid(format!(
            "pclr: {} bytes for {entries} entries of {entry_len}",
            table.len()
        )));
    }
    budget.charge::<i32>((entries * count) as u64)?;
    let mut values = Vec::with_capacity(entries * count);
    let mut at = 0;
    for _ in 0..entries {
        for (column, &width) in columns.iter().zip(&widths) {
            let raw = table[at..at + width]
                .iter()
                .fold(0u32, |v, &b| (v << 8) | u32::from(b));
            at += width;
            let unused = 32 - column.precision;
            let low = raw << unused;
            values.push(if column.signed {
                (low as i32) >> unused
            } else {
                (low >> unused) as i32
            });
        }
    }
    Ok(Palette {
        entries,
        columns,
        values,
    })
}

pub(crate) fn read_mapping(body: &[u8], budget: &mut Budget) -> Result<Vec<ChannelMapping>> {
    if body.is_empty() || body.len() % 4 != 0 {
        return Err(invalid(format!(
            "cmap: {} bytes, not a whole number of 4-byte channels",
            body.len()
        )));
    }
    budget.charge::<ChannelMapping>((body.len() / 4) as u64)?;
    let mut mapping = Vec::with_capacity(body.len() / 4);
    for (i, e) in body.chunks_exact(4).enumerate() {
        let component = u16::from_be_bytes([e[0], e[1]]);
        let column = match (e[2], e[3]) {
            (0, 0) => None,
            (0, pcol) => {
                return Err(invalid(format!(
                    "cmap: channel {i} used directly with PCOL {pcol}"
                )))
            }
            (1, pcol) => Some(pcol),
            (mtyp, _) => {
                return Err(invalid(format!(
                    "cmap: channel {i} of reserved MTYP {mtyp}"
                )))
            }
        };
        mapping.push(ChannelMapping { component, column });
    }
    Ok(mapping)
}

pub(crate) fn read_channels(body: &[u8], budget: &mut Budget) -> Result<Vec<ChannelDescription>> {
    let [n0, n1, rest @ ..] = body else {
        return Err(invalid("cdef: shorter than N"));
    };
    let n = usize::from(u16::from_be_bytes([*n0, *n1]));
    if rest.len() < 6 * n {
        return Err(invalid(format!(
            "cdef: {} bytes for {n} descriptions",
            rest.len()
        )));
    }
    budget.charge::<ChannelDescription>(n as u64)?;
    let mut descriptions = Vec::with_capacity(n);
    for d in rest.chunks_exact(6).take(n) {
        let field = |i: usize| u16::from_be_bytes([d[i], d[i + 1]]);
        let channel_type = match field(2) {
            0 => ChannelType::Color,
            1 => ChannelType::Opacity,
            2 => ChannelType::PremultipliedOpacity,
            65535 => ChannelType::Unspecified,
            typ => return Err(invalid(format!("cdef: reserved Typ {typ}"))),
        };
        descriptions.push(ChannelDescription {
            channel: field(0),
            channel_type,
            association: field(4),
        });
    }
    Ok(descriptions)
}
