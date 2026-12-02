//! Tier-2 decoding: packet headers and bodies (ITU-T T.800 B.9 and B.10).
//!
//! A packet carries, for one layer of one precinct, the coding passes each
//! code-block of the precinct adds in that layer. Its header says which
//! code-blocks contribute (an inclusion tag tree, then one bit per block), how
//! many zero bit-planes a block starts with (a second tag tree, on first
//! inclusion), how many passes it adds (Table B.4) and how many bytes they take
//! (the `Lblock` mechanism of B.10.7.1). The body follows: those bytes, block
//! after block in header order.
//!
//! Only a single codeword segment per code-block contribution is read, which is
//! what a code-block style without termination on every pass and without the
//! arithmetic coding bypass produces; SOP and EPH markers are not read.

use crate::bio::BioReader;
use crate::error::{Jp2Error, Result};
use crate::tgt::TgtTree;

const MAX_ZERO_BITPLANES: i32 = 37;

/// What the packets read so far said about one code-block.
#[derive(Debug, Clone)]
pub struct CodeBlock {
    /// Whether the block was included in an earlier packet.
    pub included: bool,
    /// The number of missing most significant bit-planes, P (B.10.5).
    pub zero_bitplanes: u32,
    /// The `Lblock` state variable (B.10.7.1).
    pub lblock: u32,
    /// Coding passes received so far, over all layers.
    pub num_passes: u32,
    /// The block's codeword bytes received so far, over all layers.
    pub data: Vec<u8>,
}

impl Default for CodeBlock {
    fn default() -> Self {
        Self {
            included: false,
            zero_bitplanes: 0,
            lblock: 3,
            num_passes: 0,
            data: Vec::new(),
        }
    }
}

/// The code-blocks of one sub-band confined to one precinct, with the two tag
/// trees their packet headers share across layers.
#[derive(Debug)]
pub struct PrecinctBand {
    /// Code-blocks across.
    pub width: u32,
    /// Code-blocks down.
    pub height: u32,
    /// The code-blocks in raster order.
    pub blocks: Vec<CodeBlock>,
    inclusion: TgtTree,
    zero_bitplanes: TgtTree,
}

impl PrecinctBand {
    /// A precinct band of `width` × `height` code-blocks, none received yet.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            blocks: vec![CodeBlock::default(); width as usize * height as usize],
            inclusion: TgtTree::create(width, height),
            zero_bitplanes: TgtTree::create(width, height),
        }
    }
}

/// Read one packet of layer `layer` from the start of `data`, adding what it
/// carries to `bands`: the precinct's sub-bands in packet order (LL alone at
/// resolution 0; HL, LH, HH above it).
///
/// Returns the number of bytes the packet takes.
///
/// # Errors
/// `OutOfBounds` when the header runs past `data`; `InvalidData` when a body
/// does, or when a header field is outside what T.800 allows.
pub fn read_packet(data: &[u8], layer: u32, bands: &mut [PrecinctBand]) -> Result<usize> {
    let mut bio = BioReader::new(data);
    let mut lengths: Vec<(usize, usize, u32)> = Vec::new();

    if bio.read(1)? == 1 {
        let threshold = i32::try_from(layer)
            .ok()
            .and_then(|l| l.checked_add(1))
            .ok_or_else(|| Jp2Error::InvalidData(format!("layer {layer} out of range")))?;

        for (band_index, band) in bands.iter_mut().enumerate() {
            for y in 0..band.height {
                for x in 0..band.width {
                    let index = (y * band.width + x) as usize;
                    let block = &mut band.blocks[index];

                    let included = if block.included {
                        bio.read(1)? == 1
                    } else {
                        band.inclusion.decode(&mut bio, x, y, threshold)?.is_some()
                    };
                    if !included {
                        continue;
                    }

                    if !block.included {
                        block.zero_bitplanes =
                            read_zero_bitplanes(&mut band.zero_bitplanes, &mut bio, x, y)?;
                        block.included = true;
                    }

                    let passes = read_num_passes(&mut bio)?;
                    while bio.read(1)? == 1 {
                        block.lblock = block.lblock.saturating_add(1);
                    }
                    let bits = block.lblock.saturating_add(31 - passes.leading_zeros());
                    if bits > 32 {
                        return Err(Jp2Error::InvalidData(format!(
                            "code-block length field of {bits} bits"
                        )));
                    }
                    let length = bio.read(bits)?;

                    block.num_passes = block.num_passes.saturating_add(passes);
                    lengths.push((band_index, index, length));
                }
            }
        }
    }
    bio.inalign()?;

    let mut pos = bio.numbytes();
    for (band_index, index, length) in lengths {
        let end = pos
            .checked_add(length as usize)
            .filter(|&end| end <= data.len())
            .ok_or_else(|| {
                Jp2Error::InvalidData(format!(
                    "code-block contribution of {length} bytes runs past the tile data"
                ))
            })?;
        bands[band_index].blocks[index]
            .data
            .extend_from_slice(&data[pos..end]);
        pos = end;
    }
    Ok(pos)
}

fn read_zero_bitplanes(tree: &mut TgtTree, bio: &mut BioReader, x: u32, y: u32) -> Result<u32> {
    for threshold in 1..=MAX_ZERO_BITPLANES + 1 {
        if let Some(value) = tree.decode(bio, x, y, threshold)? {
            return Ok(value as u32);
        }
    }
    Err(Jp2Error::InvalidData(format!(
        "more than {MAX_ZERO_BITPLANES} zero bit-planes"
    )))
}

/// The number of coding passes a block adds to a packet (Table B.4).
pub fn read_num_passes(bio: &mut BioReader) -> Result<u32> {
    if bio.read(1)? == 0 {
        return Ok(1);
    }
    if bio.read(1)? == 0 {
        return Ok(2);
    }
    let n = bio.read(2)?;
    if n != 3 {
        return Ok(3 + n);
    }
    let n = bio.read(5)?;
    if n != 31 {
        return Ok(6 + n);
    }
    Ok(37 + bio.read(7)?)
}
