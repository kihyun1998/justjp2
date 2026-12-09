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
//! Where the code-block style terminates passes inside a contribution, one
//! length is read per codeword segment (B.10.7.2). An SOP marker segment may
//! precede a packet and an EPH marker follow its header, as COD allows (A.8).
//! Where PPM or PPT carry the packet headers (A.7.4, A.7.5), the header is
//! read from them, its EPH marker with it, and the body, with its SOP marker
//! segment, from the tile data.

use crate::bio::BioReader;
use crate::budget::Budget;
use crate::error::{Jp2Error, Result};
use crate::marker::{EPH, SOP};
use crate::t1::CblkStyle;
use crate::tgt::TgtTree;

const MAX_MB: i32 = 37;
const MAX_ROI_SHIFT: i32 = 255;
const MAX_ZERO_BITPLANES: i32 = MAX_MB + MAX_ROI_SHIFT;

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
    /// The byte length of each codeword segment in `data`, in order; a
    /// segment left open by one packet goes on in the next.
    pub segments: Vec<usize>,
    body_len: usize,
}

impl Default for CodeBlock {
    fn default() -> Self {
        Self {
            included: false,
            zero_bitplanes: 0,
            lblock: 3,
            num_passes: 0,
            data: Vec::new(),
            segments: Vec::new(),
            body_len: 0,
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
    /// Its code-block records and its two tag trees are charged to `budget`
    /// before they are allocated.
    ///
    /// # Errors
    /// `LimitExceeded` when `budget` cannot take them.
    pub fn new(width: u32, height: u32, budget: &mut Budget) -> Result<Self> {
        budget.charge::<CodeBlock>(u64::from(width) * u64::from(height))?;
        budget.charge_bytes(2 * TgtTree::heap_bytes(width, height))?;
        Ok(Self {
            width,
            height,
            blocks: vec![CodeBlock::default(); width as usize * height as usize],
            inclusion: TgtTree::create(width, height),
            zero_bitplanes: TgtTree::create(width, height),
        })
    }
}

/// What COD says about the syntax of every packet of a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketSyntax {
    /// Scod bit 1: an SOP marker segment may precede each packet.
    pub sop: bool,
    /// Scod bit 2: an EPH marker follows each packet header.
    pub eph: bool,
    /// The code-block style, which decides where codeword segments end.
    pub cblk_style: CblkStyle,
}

impl Default for PacketSyntax {
    fn default() -> Self {
        Self {
            sop: false,
            eph: false,
            cblk_style: CblkStyle::empty(),
        }
    }
}

/// Read one packet of layer `layer` from the start of `data`, adding what it
/// carries to `bands`: the precinct's sub-bands in packet order (LL alone at
/// resolution 0; HL, LH, HH above it).
///
/// The segment lengths it adds are charged to `budget` as their storage
/// grows; the bytes it adds are not, since each is a byte of `data`.
///
/// Returns the number of bytes the packet takes.
///
/// # Errors
/// `OutOfBounds` when the header runs past `data`; `InvalidData` when a body
/// does, when a required EPH marker is missing, or when a header field is
/// outside what T.800 allows; `LimitExceeded` when `budget` cannot take the
/// segment lengths.
pub fn read_packet(
    data: &[u8],
    layer: u32,
    bands: &mut [PrecinctBand],
    syntax: PacketSyntax,
    budget: &mut Budget,
) -> Result<usize> {
    let start = skip_sop(data, syntax)?;
    let header_len = read_header(&data[start..], layer, bands, syntax, budget)?;
    read_bodies(data, start + header_len, bands)
}

/// Read one packet of layer `layer` whose header was moved out of the tile
/// data into PPM or PPT marker segments (T.800 A.7.4, A.7.5): the header from
/// the start of `headers`, with its EPH marker where COD requires one, and
/// the body from the start of `body`, after an SOP marker segment where COD
/// allows one (A.8.1). What it carries is added to `bands`, and charged to
/// `budget`, as [`read_packet`] adds and charges it.
///
/// Returns the number of bytes the packet takes in `headers` and in `body`.
///
/// # Errors
/// `OutOfBounds` when the header runs past `headers`; `InvalidData` when a
/// body runs past `body`, when a required EPH marker is missing, or when a
/// header field is outside what T.800 allows; `LimitExceeded` when `budget`
/// cannot take the segment lengths.
pub fn read_packed_packet(
    headers: &[u8],
    body: &[u8],
    layer: u32,
    bands: &mut [PrecinctBand],
    syntax: PacketSyntax,
    budget: &mut Budget,
) -> Result<(usize, usize)> {
    let header_len = read_header(headers, layer, bands, syntax, budget)?;
    let start = skip_sop(body, syntax)?;
    let end = read_bodies(body, start, bands)?;
    Ok((header_len, end))
}

fn skip_sop(data: &[u8], syntax: PacketSyntax) -> Result<usize> {
    if !syntax.sop || !data.starts_with(&SOP.to_be_bytes()) {
        return Ok(0);
    }
    if data.get(2..4) != Some(&[0, 4][..]) || data.len() < 6 {
        return Err(Jp2Error::InvalidData(
            "SOP marker segment is not 6 bytes".to_string(),
        ));
    }
    Ok(6)
}

fn read_header(
    data: &[u8],
    layer: u32,
    bands: &mut [PrecinctBand],
    syntax: PacketSyntax,
    budget: &mut Budget,
) -> Result<usize> {
    let mut bio = BioReader::new(data);

    if bio.read(1)? == 1 {
        let threshold = i32::try_from(layer)
            .ok()
            .and_then(|l| l.checked_add(1))
            .ok_or_else(|| Jp2Error::InvalidData(format!("layer {layer} out of range")))?;

        for band in bands.iter_mut() {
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

                    let first = block.num_passes;
                    let end = first.saturating_add(passes);
                    let style = syntax.cblk_style;
                    let ends_piece = |pass: u32| pass + 1 == end || style.terminates_after(pass);
                    let mut open = first > 0
                        && !style.terminates_after(first - 1)
                        && !block.segments.is_empty();
                    let pieces = (first..end).filter(|&pass| ends_piece(pass)).count();
                    grow_segments(&mut block.segments, pieces - usize::from(open), budget)?;
                    let mut segment_start = first;
                    for pass in (first..end).filter(|&pass| ends_piece(pass)) {
                        let count = pass + 1 - segment_start;
                        let bits = block.lblock.saturating_add(31 - count.leading_zeros());
                        if bits > 32 {
                            return Err(Jp2Error::InvalidData(format!(
                                "code-block length field of {bits} bits"
                            )));
                        }
                        let length = bio.read(bits)? as usize;
                        match block.segments.last_mut() {
                            Some(last) if open => *last = last.saturating_add(length),
                            _ => block.segments.push(length),
                        }
                        block.body_len = block.body_len.saturating_add(length);
                        open = false;
                        segment_start = pass + 1;
                    }
                    block.num_passes = end;
                }
            }
        }
    }
    bio.inalign()?;

    let mut pos = bio.numbytes();
    if syntax.eph {
        if data.get(pos..pos + 2) != Some(&EPH.to_be_bytes()[..]) {
            return Err(Jp2Error::InvalidData(
                "packet header not followed by an EPH marker".to_string(),
            ));
        }
        pos += 2;
    }
    Ok(pos)
}

fn grow_segments(segments: &mut Vec<usize>, more: usize, budget: &mut Budget) -> Result<()> {
    let needed = segments.len().saturating_add(more);
    if needed <= segments.capacity() {
        return Ok(());
    }
    let capacity = needed.max(segments.capacity().saturating_mul(2));
    budget.charge::<usize>(capacity as u64)?;
    segments.reserve_exact(capacity - segments.len());
    Ok(())
}

fn read_bodies(data: &[u8], mut pos: usize, bands: &mut [PrecinctBand]) -> Result<usize> {
    for block in bands.iter_mut().flat_map(|band| &mut band.blocks) {
        let length = std::mem::take(&mut block.body_len);
        if length == 0 {
            continue;
        }
        let end = pos
            .checked_add(length)
            .filter(|&end| end <= data.len())
            .ok_or_else(|| {
                Jp2Error::InvalidData(format!(
                    "code-block contribution of {length} bytes runs past the tile data"
                ))
            })?;
        block.data.extend_from_slice(&data[pos..end]);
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
