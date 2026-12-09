/// Phase 9: JPEG 2000 marker segment definitions and read/write functions.
use crate::budget::Budget;
use crate::error::{Jp2Error, Result};
use crate::stream::{SliceReader, VecWriter};

// ── Marker codes (2 bytes each) ──

pub const SOC: u16 = 0xFF4F; // Start of codestream
pub const SOT: u16 = 0xFF90; // Start of tile-part
pub const SOD: u16 = 0xFF93; // Start of data
pub const EOC: u16 = 0xFFD9; // End of codestream
pub const SIZ: u16 = 0xFF51; // Image and tile size
pub const COD: u16 = 0xFF52; // Coding style default
pub const COC: u16 = 0xFF53; // Coding style component
pub const QCD: u16 = 0xFF5C; // Quantization default
pub const QCC: u16 = 0xFF5D; // Quantization component
pub const RGN: u16 = 0xFF5E;
pub const POC: u16 = 0xFF5F; // Progression order change
pub const PPM: u16 = 0xFF60;
pub const PPT: u16 = 0xFF61;
pub const PLT: u16 = 0xFF58;
pub const TLM: u16 = 0xFF55;
pub const PLM: u16 = 0xFF57;
pub const CRG: u16 = 0xFF63;
pub const COM: u16 = 0xFF64; // Comment
pub const SOP: u16 = 0xFF91; // Start of packet
pub const EPH: u16 = 0xFF92; // End of packet header

// ── SIZ marker data ──

#[derive(Debug, Clone)]
pub struct SizMarker {
    pub profile: u16,       // Rsiz
    pub width: u32,         // Xsiz - reference grid width
    pub height: u32,        // Ysiz - reference grid height
    pub x_offset: u32,      // XOsiz
    pub y_offset: u32,      // YOsiz
    pub tile_width: u32,    // XTsiz
    pub tile_height: u32,   // YTsiz
    pub tile_x_offset: u32, // XTOsiz
    pub tile_y_offset: u32, // YTOsiz
    pub num_comps: u16,     // Csiz
    pub comps: Vec<SizComp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizComp {
    pub precision: u8, // Ssiz: bit 7 = signed, bits 0-6 = precision-1
    pub dx: u8,        // XRsiz: horizontal sub-sampling
    pub dy: u8,        // YRsiz: vertical sub-sampling
}

impl SizComp {
    /// The sample precision in bits: Ssiz bits 0 to 6, plus one.
    pub fn bit_depth(&self) -> u32 {
        u32::from(self.precision & 0x7F) + 1
    }

    /// Whether the samples are signed: Ssiz bit 7.
    pub fn is_signed(&self) -> bool {
        self.precision & 0x80 != 0
    }
}

// ── COD marker data ──

#[derive(Debug, Clone)]
pub struct CodMarker {
    pub coding_style: u8,    // Scod
    pub prog_order: u8,      // SGcod: progression order
    pub num_layers: u16,     // SGcod: number of layers
    pub mct: u8,             // SGcod: multiple component transform (0 or 1)
    pub num_decomp: u8,      // SPcod: number of decomposition levels
    pub cblk_width_exp: u8,  // SPcod: code-block width exponent offset (actual = 2^(exp+2))
    pub cblk_height_exp: u8, // SPcod: code-block height exponent offset
    pub cblk_style: u8,      // SPcod: code-block coding style
    pub transform: u8,       // SPcod: wavelet transform (0=9/7, 1=5/3)
    /// SPcod precinct sizes (Table A.21), one byte per resolution level from
    /// the NL·LL band up, PPx in the low four bits and PPy in the high four;
    /// present when Scod bit 0 is set, empty otherwise.
    pub precinct_sizes: Vec<u8>,
}

impl CodMarker {
    /// The coding style COD gives every component a COC does not override:
    /// its SPcod, with the precinct bit of Scod.
    pub fn component_style(&self) -> CocMarker {
        CocMarker {
            coding_style: self.coding_style & 0x01,
            num_decomp: self.num_decomp,
            cblk_width_exp: self.cblk_width_exp,
            cblk_height_exp: self.cblk_height_exp,
            cblk_style: self.cblk_style,
            transform: self.transform,
            precinct_sizes: self.precinct_sizes.clone(),
        }
    }
}

/// The coding style of one component, as a COC marker segment gives it
/// (T.800 A.6.2): Scoc and the SPcoc fields, laid out as COD's SPcod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CocMarker {
    /// Scoc: bit 0 set when the precinct sizes follow.
    pub coding_style: u8,
    pub num_decomp: u8,
    pub cblk_width_exp: u8,
    pub cblk_height_exp: u8,
    pub cblk_style: u8,
    pub transform: u8,
    /// One byte per resolution level from the NL·LL band up, PPx in the low
    /// four bits and PPy in the high four; empty when Scoc bit 0 is clear.
    pub precinct_sizes: Vec<u8>,
}

// ── QCD marker data ──

#[derive(Debug, Clone)]
pub struct QcdMarker {
    pub quant_style: u8, // Sqcd: quantization style (bits 0-4) + guard bits (bits 5-7)
    pub stepsizes: Vec<u16>, // SPqcd: step sizes
}

// ── Read functions ──

/// Read a 2-byte marker code from the stream.
pub fn read_marker(reader: &mut SliceReader) -> Result<u16> {
    let marker = reader.read_u16_be()?;
    if marker & 0xFF00 != 0xFF00 {
        return Err(Jp2Error::InvalidMarker(marker));
    }
    Ok(marker)
}

/// Read SIZ marker segment (after marker code has been consumed).
/// Reads the length field, then the SIZ payload.
pub fn read_siz(reader: &mut SliceReader) -> Result<SizMarker> {
    read_siz_with_budget(reader, &mut Budget::new(u64::MAX))
}

pub(crate) fn read_siz_with_budget(
    reader: &mut SliceReader,
    budget: &mut Budget,
) -> Result<SizMarker> {
    let length = reader.read_u16_be()? as usize; // Lsiz
    if length < 41 {
        return Err(Jp2Error::InvalidData("SIZ marker too short".to_string()));
    }

    let profile = reader.read_u16_be()?;
    let width = reader.read_u32_be()?;
    let height = reader.read_u32_be()?;
    let x_offset = reader.read_u32_be()?;
    let y_offset = reader.read_u32_be()?;
    let tile_width = reader.read_u32_be()?;
    let tile_height = reader.read_u32_be()?;
    let tile_x_offset = reader.read_u32_be()?;
    let tile_y_offset = reader.read_u32_be()?;
    let num_comps = reader.read_u16_be()?;

    if num_comps == 0 {
        return Err(Jp2Error::InvalidData("SIZ: zero components".to_string()));
    }

    // Expected length: 38 + 3 * num_comps + 2 (Lsiz field itself counted in length)
    let expected = 38 + 3 * num_comps as usize;
    if length < expected {
        return Err(Jp2Error::InvalidData(format!(
            "SIZ marker length mismatch: got {length}, expected at least {expected}"
        )));
    }

    budget.charge::<SizComp>(u64::from(num_comps))?;
    let mut comps = Vec::with_capacity(num_comps as usize);
    for _ in 0..num_comps {
        let precision = reader.read_u8()?;
        let dx = reader.read_u8()?;
        let dy = reader.read_u8()?;
        comps.push(SizComp { precision, dx, dy });
    }

    Ok(SizMarker {
        profile,
        width,
        height,
        x_offset,
        y_offset,
        tile_width,
        tile_height,
        tile_x_offset,
        tile_y_offset,
        num_comps,
        comps,
    })
}

/// Write SIZ marker segment (marker code + length + payload).
pub fn write_siz(writer: &mut VecWriter, siz: &SizMarker) {
    writer.write_u16_be(SIZ);
    let length = 38 + 3 * siz.num_comps;
    writer.write_u16_be(length); // Lsiz
    writer.write_u16_be(siz.profile);
    writer.write_u32_be(siz.width);
    writer.write_u32_be(siz.height);
    writer.write_u32_be(siz.x_offset);
    writer.write_u32_be(siz.y_offset);
    writer.write_u32_be(siz.tile_width);
    writer.write_u32_be(siz.tile_height);
    writer.write_u32_be(siz.tile_x_offset);
    writer.write_u32_be(siz.tile_y_offset);
    writer.write_u16_be(siz.num_comps);
    for c in &siz.comps {
        writer.write_u8(c.precision);
        writer.write_u8(c.dx);
        writer.write_u8(c.dy);
    }
}

/// Read COD marker segment (after marker code has been consumed).
pub fn read_cod(reader: &mut SliceReader) -> Result<CodMarker> {
    read_cod_with_budget(reader, &mut Budget::new(u64::MAX))
}

pub(crate) fn read_cod_with_budget(
    reader: &mut SliceReader,
    budget: &mut Budget,
) -> Result<CodMarker> {
    let length = reader.read_u16_be()? as usize; // Lcod
    if length < 12 {
        return Err(Jp2Error::InvalidData("COD marker too short".to_string()));
    }

    let coding_style = reader.read_u8()?; // Scod
    let prog_order = reader.read_u8()?; // SGcod: progression order
    let num_layers = reader.read_u16_be()?; // SGcod: number of layers
    let mct = reader.read_u8()?; // SGcod: MCT
    let num_decomp = reader.read_u8()?; // SPcod: decomposition levels
    let cblk_width_exp = reader.read_u8()?; // SPcod: cblk width exp
    let cblk_height_exp = reader.read_u8()?; // SPcod: cblk height exp
    let cblk_style = reader.read_u8()?; // SPcod: cblk style
    let transform = reader.read_u8()?; // SPcod: wavelet transform
    let precinct_sizes = if coding_style & 0x01 != 0 {
        let count = usize::from(num_decomp) + 1;
        if length < 12 + count {
            return Err(Jp2Error::InvalidData(format!(
                "COD of {length} bytes cannot hold {count} precinct sizes"
            )));
        }
        read_precinct_sizes(reader, count, budget)?
    } else {
        Vec::new()
    };
    reader.skip(length - 12 - precinct_sizes.len())?;

    Ok(CodMarker {
        coding_style,
        prog_order,
        num_layers,
        mct,
        num_decomp,
        cblk_width_exp,
        cblk_height_exp,
        cblk_style,
        transform,
        precinct_sizes,
    })
}

/// Write COD marker segment (marker code + length + payload).
pub fn write_cod(writer: &mut VecWriter, cod: &CodMarker) {
    writer.write_u16_be(COD);
    writer.write_u16_be(12 + cod.precinct_sizes.len() as u16);
    writer.write_u8(cod.coding_style);
    writer.write_u8(cod.prog_order);
    writer.write_u16_be(cod.num_layers);
    writer.write_u8(cod.mct);
    writer.write_u8(cod.num_decomp);
    writer.write_u8(cod.cblk_width_exp);
    writer.write_u8(cod.cblk_height_exp);
    writer.write_u8(cod.cblk_style);
    writer.write_u8(cod.transform);
    for &size in &cod.precinct_sizes {
        writer.write_u8(size);
    }
}

fn read_precinct_sizes(
    reader: &mut SliceReader,
    count: usize,
    budget: &mut Budget,
) -> Result<Vec<u8>> {
    let sizes = reader.read_bytes(count)?;
    budget.charge::<u8>(count as u64)?;
    Ok(sizes.to_vec())
}

fn read_component_index(reader: &mut SliceReader, num_comps: u16) -> Result<u16> {
    if num_comps < 257 {
        Ok(u16::from(reader.read_u8()?))
    } else {
        reader.read_u16_be()
    }
}

fn component_index_len(num_comps: u16) -> usize {
    if num_comps < 257 {
        1
    } else {
        2
    }
}

/// Read a COC marker segment (after the marker code has been consumed): the
/// index of the component it applies to, `Ccoc`, one byte when the image has
/// fewer than 257 components and two otherwise, and that component's coding
/// style (T.800 A.6.2).
///
/// # Errors
/// `InvalidData` when `Lcoc` cannot hold the fields, or the precinct sizes
/// Scoc announces.
pub fn read_coc(reader: &mut SliceReader, num_comps: u16) -> Result<(u16, CocMarker)> {
    read_coc_with_budget(reader, num_comps, &mut Budget::new(u64::MAX))
}

pub(crate) fn read_coc_with_budget(
    reader: &mut SliceReader,
    num_comps: u16,
    budget: &mut Budget,
) -> Result<(u16, CocMarker)> {
    let length = reader.read_u16_be()? as usize;
    let fixed = 8 + component_index_len(num_comps);
    if length < fixed {
        return Err(Jp2Error::InvalidData("COC marker too short".to_string()));
    }
    let comp = read_component_index(reader, num_comps)?;
    let coding_style = reader.read_u8()?;
    let num_decomp = reader.read_u8()?;
    let cblk_width_exp = reader.read_u8()?;
    let cblk_height_exp = reader.read_u8()?;
    let cblk_style = reader.read_u8()?;
    let transform = reader.read_u8()?;
    let precinct_sizes = if coding_style & 0x01 != 0 {
        let count = usize::from(num_decomp) + 1;
        if length < fixed + count {
            return Err(Jp2Error::InvalidData(format!(
                "COC of {length} bytes cannot hold {count} precinct sizes"
            )));
        }
        read_precinct_sizes(reader, count, budget)?
    } else {
        Vec::new()
    };
    reader.skip(length - fixed - precinct_sizes.len())?;
    Ok((
        comp,
        CocMarker {
            coding_style,
            num_decomp,
            cblk_width_exp,
            cblk_height_exp,
            cblk_style,
            transform,
            precinct_sizes,
        },
    ))
}

/// An RGN marker segment's fields after its component index (T.800 A.6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgnMarker {
    /// The ROI style, `Srgn`: 0, implicit (Maxshift), is the only one T.800
    /// defines.
    pub style: u8,
    /// The ROI scaling value, `SPrgn`.
    pub shift: u8,
}

/// Read an RGN marker segment (after the marker code has been consumed): the
/// index of the component it applies to, `Crgn`, sized as `Ccoc` is, and
/// its style and scaling value. The style is not checked here.
///
/// # Errors
/// `InvalidData` when `Lrgn` is not the length of those fields.
pub fn read_rgn(reader: &mut SliceReader, num_comps: u16) -> Result<(u16, RgnMarker)> {
    let length = reader.read_u16_be()? as usize;
    let index_len = component_index_len(num_comps);
    if length != 4 + index_len {
        return Err(Jp2Error::InvalidData(format!(
            "RGN of {length} bytes with a component index of {index_len}"
        )));
    }
    let comp = read_component_index(reader, num_comps)?;
    let style = reader.read_u8()?;
    let shift = reader.read_u8()?;
    Ok((comp, RgnMarker { style, shift }))
}

/// One progression order change of a POC marker segment (T.800 A.6.6,
/// Table A.32), as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PocChange {
    /// RSpoc: the first resolution level.
    pub res_start: u8,
    /// CSpoc: the first component.
    pub comp_start: u16,
    /// LYEpoc: the layer the change ends before.
    pub layer_end: u16,
    /// REpoc: the resolution level the change ends before.
    pub res_end: u8,
    /// CEpoc: the component the change ends before, a 0 read as 256.
    pub comp_end: u16,
    /// Ppoc: the progression order, as COD's SGcod gives one.
    pub order: u8,
}

/// A POC marker segment: its progression order changes, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PocMarker {
    pub changes: Vec<PocChange>,
}

/// Read a POC marker segment (after the marker code has been consumed). Its
/// component indices take one byte when the image has fewer than 257
/// components and two otherwise; a CEpoc of 0 is read as 256 (Table A.32).
/// The values are not checked here.
///
/// # Errors
/// `InvalidData` when `Lpoc` is not 2 plus a whole, non-zero number of
/// changes (A-6); `OutOfBounds` when they run past the data.
pub fn read_poc(reader: &mut SliceReader, num_comps: u16) -> Result<PocMarker> {
    read_poc_with_budget(reader, num_comps, &mut Budget::new(u64::MAX))
}

pub(crate) fn read_poc_with_budget(
    reader: &mut SliceReader,
    num_comps: u16,
    budget: &mut Budget,
) -> Result<PocMarker> {
    let length = reader.read_u16_be()? as usize;
    let index_len = component_index_len(num_comps);
    let change_len = 5 + 2 * index_len;
    let body = length.saturating_sub(2);
    if body == 0 || body % change_len != 0 {
        return Err(Jp2Error::InvalidData(format!(
            "POC of {length} bytes with changes of {change_len}"
        )));
    }
    let count = body / change_len;
    budget.charge::<PocChange>(count as u64)?;
    let mut changes = Vec::with_capacity(count);
    for _ in 0..count {
        let res_start = reader.read_u8()?;
        let comp_start = read_component_index(reader, num_comps)?;
        let layer_end = reader.read_u16_be()?;
        let res_end = reader.read_u8()?;
        let comp_end = match read_component_index(reader, num_comps)? {
            0 => 256,
            end => end,
        };
        let order = reader.read_u8()?;
        changes.push(PocChange {
            res_start,
            comp_start,
            layer_end,
            res_end,
            comp_end,
            order,
        });
    }
    Ok(PocMarker { changes })
}

/// Read a PPM or PPT marker segment (after the marker code has been
/// consumed; T.800 A.7.4, A.7.5): its index, Zppm or Zppt, and the bytes
/// after it. `name` names the marker in an error.
///
/// # Errors
/// `InvalidData` when the length leaves no byte after the index;
/// `OutOfBounds` when the segment runs past the data.
pub fn read_packed_headers<'a>(reader: &mut SliceReader<'a>, name: &str) -> Result<(u8, &'a [u8])> {
    let length = reader.read_u16_be()? as usize;
    if length < 4 {
        return Err(Jp2Error::InvalidData(format!("{name} of {length} bytes")));
    }
    let index = reader.read_u8()?;
    Ok((index, reader.read_bytes(length - 3)?))
}

/// Read QCD marker segment (after marker code has been consumed).
pub fn read_qcd(reader: &mut SliceReader) -> Result<QcdMarker> {
    read_qcd_with_budget(reader, &mut Budget::new(u64::MAX))
}

pub(crate) fn read_qcd_with_budget(
    reader: &mut SliceReader,
    budget: &mut Budget,
) -> Result<QcdMarker> {
    let length = reader.read_u16_be()? as usize; // Lqcd
    if length < 3 {
        return Err(Jp2Error::InvalidData("QCD marker too short".to_string()));
    }
    read_quantization(reader, length - 2, budget)
}

/// Read a QCC marker segment (after the marker code has been consumed): the
/// index of the component it applies to, `Cqcc`, one byte when the image has
/// fewer than 257 components and two otherwise, and the quantization it gives
/// that component, laid out as in QCD (T.800 A.6.5).
pub fn read_qcc(reader: &mut SliceReader, num_comps: u16) -> Result<(u16, QcdMarker)> {
    read_qcc_with_budget(reader, num_comps, &mut Budget::new(u64::MAX))
}

pub(crate) fn read_qcc_with_budget(
    reader: &mut SliceReader,
    num_comps: u16,
    budget: &mut Budget,
) -> Result<(u16, QcdMarker)> {
    let length = reader.read_u16_be()? as usize;
    let index_len = component_index_len(num_comps);
    if length < 3 + index_len {
        return Err(Jp2Error::InvalidData("QCC marker too short".to_string()));
    }
    let comp = read_component_index(reader, num_comps)?;
    Ok((
        comp,
        read_quantization(reader, length - 2 - index_len, budget)?,
    ))
}

fn read_quantization(
    reader: &mut SliceReader,
    len: usize,
    budget: &mut Budget,
) -> Result<QcdMarker> {
    let quant_style = reader.read_u8()?; // Sqcd

    let style_bits = quant_style & 0x1F;
    let remaining = len - 1;

    let stepsizes = if style_bits == 0 {
        // No quantization: each step size is 1 byte (exponent only)
        budget.charge::<u16>(remaining as u64)?;
        let mut steps = Vec::with_capacity(remaining);
        for _ in 0..remaining {
            steps.push(reader.read_u8()? as u16);
        }
        steps
    } else {
        // Scalar quantization: each step size is 2 bytes
        let num_steps = remaining / 2;
        budget.charge::<u16>(num_steps as u64)?;
        let mut steps = Vec::with_capacity(num_steps);
        for _ in 0..num_steps {
            steps.push(reader.read_u16_be()?);
        }
        reader.skip(remaining % 2)?;
        steps
    };

    Ok(QcdMarker {
        quant_style,
        stepsizes,
    })
}

/// Write QCD marker segment (marker code + length + payload).
pub fn write_qcd(writer: &mut VecWriter, qcd: &QcdMarker) {
    writer.write_u16_be(QCD);

    let style_bits = qcd.quant_style & 0x1F;
    let step_bytes = if style_bits == 0 {
        qcd.stepsizes.len() // 1 byte each
    } else {
        qcd.stepsizes.len() * 2 // 2 bytes each
    };
    let length = 3 + step_bytes as u16; // Lqcd(2) + Sqcd(1) + step data
    writer.write_u16_be(length);
    writer.write_u8(qcd.quant_style);

    if style_bits == 0 {
        for &s in &qcd.stepsizes {
            writer.write_u8(s as u8);
        }
    } else {
        for &s in &qcd.stepsizes {
            writer.write_u16_be(s);
        }
    }
}

/// SOT marker data (parsed fields).
#[derive(Debug, Clone)]
pub struct SotMarker {
    pub tile_index: u16,    // Isot
    pub tile_part_len: u32, // Psot: length of tile-part (0 = until EOC)
    pub tile_part_no: u8,   // TPsot
    pub num_tile_parts: u8, // TNsot (0 = unknown)
}

/// Read SOT marker segment (after marker code has been consumed).
pub fn read_sot(reader: &mut SliceReader) -> Result<SotMarker> {
    let length = reader.read_u16_be()?; // Lsot = 10
    if length != 10 {
        return Err(Jp2Error::InvalidData(format!(
            "SOT marker length should be 10, got {length}"
        )));
    }
    let tile_index = reader.read_u16_be()?;
    let tile_part_len = reader.read_u32_be()?;
    let tile_part_no = reader.read_u8()?;
    let num_tile_parts = reader.read_u8()?;
    Ok(SotMarker {
        tile_index,
        tile_part_len,
        tile_part_no,
        num_tile_parts,
    })
}

/// Write SOT marker segment. Returns the byte offset of the Psot field
/// so it can be back-patched with the actual tile-part length later.
pub fn write_sot(writer: &mut VecWriter, sot: &SotMarker) -> usize {
    writer.write_u16_be(SOT);
    writer.write_u16_be(10); // Lsot
    writer.write_u16_be(sot.tile_index);
    let psot_offset = writer.tell();
    writer.write_u32_be(sot.tile_part_len);
    writer.write_u8(sot.tile_part_no);
    writer.write_u8(sot.num_tile_parts);
    psot_offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_constants() {
        assert_eq!(SOC, 0xFF4F);
        assert_eq!(EOC, 0xFFD9);
        assert_eq!(SIZ, 0xFF51);
        assert_eq!(COD, 0xFF52);
        assert_eq!(QCD, 0xFF5C);
        assert_eq!(SOT, 0xFF90);
        assert_eq!(SOD, 0xFF93);
    }
}
