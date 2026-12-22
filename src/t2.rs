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

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::num::NonZeroU32;

use crate::bio::BioReader;
use crate::budget::{grow, Budget};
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
    next_to_read: Option<NonZeroU32>,
    inclusion_level: u8,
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
            next_to_read: None,
            inclusion_level: 0,
        }
    }
}

impl CodeBlock {
    fn read_contribution(
        &mut self,
        bio: &mut BioReader,
        style: CblkStyle,
        budget: &mut Budget,
    ) -> Result<()> {
        let passes = read_num_passes(bio)?;
        while bio.read(1)? == 1 {
            self.lblock = self.lblock.saturating_add(1);
        }

        let first = self.num_passes;
        let end = first.saturating_add(passes);
        let ends_piece = |pass: u32| pass + 1 == end || style.terminates_after(pass);
        let mut open = first > 0 && !style.terminates_after(first - 1) && !self.segments.is_empty();
        let pieces = (first..end).filter(|&pass| ends_piece(pass)).count();
        grow(&mut self.segments, pieces - usize::from(open), budget)?;
        let mut segment_start = first;
        for pass in (first..end).filter(|&pass| ends_piece(pass)) {
            let count = pass + 1 - segment_start;
            let bits = self.lblock.saturating_add(31 - count.leading_zeros());
            if bits > 32 {
                return Err(Jp2Error::InvalidData(format!(
                    "code-block length field of {bits} bits"
                )));
            }
            let length = bio.read(bits)? as usize;
            match self.segments.last_mut() {
                Some(last) if open => *last = last.saturating_add(length),
                _ => self.segments.push(length),
            }
            self.body_len = self.body_len.saturating_add(length);
            open = false;
            segment_start = pass + 1;
        }
        self.num_passes = end;
        Ok(())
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
        let inclusion = TgtTree::create(width, height);
        let mut blocks = vec![CodeBlock::default(); width as usize * height as usize];
        if let Some(first) = blocks.first_mut() {
            first.inclusion_level = (inclusion.num_levels() - 1) as u8;
        }
        Ok(Self {
            width,
            height,
            blocks,
            inclusion,
            zero_bitplanes: TgtTree::create(width, height),
        })
    }

    fn first_to_read(&self) -> Option<u32> {
        (!self.blocks.is_empty()).then_some(0)
    }

    fn read_first_inclusion(
        &mut self,
        bio: &mut BioReader,
        index: u32,
        threshold: i32,
        found: &mut FoundBlocks,
        budget: &mut Budget,
    ) -> Result<bool> {
        let (x, y) = (index % self.width, index / self.width);
        let mut level = self.blocks[index as usize].inclusion_level;
        let mut least = self.inclusion.parent_value(level.into(), x, y).unwrap_or(0);
        loop {
            budget.count_work(1);
            let node = self
                .inclusion
                .decode_node(bio, level.into(), x, y, least, threshold)?;
            let Some(value) = node else {
                return Ok(false);
            };
            least = value;
            let Some(below) = level.checked_sub(1) else {
                return Ok(true);
            };
            level = below;
            self.blocks[index as usize].inclusion_level = below;
            let half = 1 << below;
            for (x, y) in [(x + half, y), (x, y + half), (x + half, y + half)] {
                if x < self.width && y < self.height {
                    let child = y * self.width + x;
                    self.blocks[child as usize].inclusion_level = below;
                    found.push(child, budget)?;
                }
            }
        }
    }

    fn advance(&mut self, index: u32, found: &mut FoundBlocks) -> Option<u32> {
        let linked = self.blocks[index as usize].next_to_read;
        let Some(first) = found.pop_before(linked) else {
            return linked.map(NonZeroU32::get);
        };
        self.blocks[index as usize].next_to_read = NonZeroU32::new(first);
        self.blocks[first as usize].next_to_read = linked;
        Some(first)
    }
}

#[derive(Default)]
struct FoundBlocks(BinaryHeap<Reverse<u32>>);

impl FoundBlocks {
    fn push(&mut self, index: u32, budget: &mut Budget) -> Result<()> {
        if self.0.len() == self.0.capacity() {
            let mut grown = std::mem::take(&mut self.0).into_vec();
            grow(&mut grown, 1, budget)?;
            self.0 = grown.into();
        }
        self.0.push(Reverse(index));
        budget.count_work(u64::from(self.0.len().ilog2()) + 1);
        Ok(())
    }

    fn pop_before(&mut self, linked: Option<NonZeroU32>) -> Option<u32> {
        let &Reverse(first) = self.0.peek()?;
        if linked.is_some_and(|linked| linked.get() < first) {
            return None;
        }
        self.0.pop();
        Some(first)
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
/// The segment lengths and the bytes it adds to each code-block, and the list
/// of the code-blocks its header first reaches in the inclusion tag tree, are
/// charged to `budget` as their storage grows, each growth at its whole new
/// capacity.
///
/// Returns the number of bytes the packet takes.
///
/// # Errors
/// `OutOfBounds` when the header runs past `data`; `InvalidData` when a body
/// does, when a required EPH marker is missing, or when a header field is
/// outside what T.800 allows; `LimitExceeded` when `budget` cannot take what
/// the packet is charged.
pub fn read_packet(
    data: &[u8],
    layer: u32,
    bands: &mut [PrecinctBand],
    syntax: PacketSyntax,
    budget: &mut Budget,
) -> Result<usize> {
    let start = skip_sop(data, syntax)?;
    let header = read_header(&data[start..], layer, bands, syntax, budget)?;
    read_bodies(data, start + header.len, header.has_bodies, bands, budget)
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
/// cannot take what the packet is charged.
pub fn read_packed_packet(
    headers: &[u8],
    body: &[u8],
    layer: u32,
    bands: &mut [PrecinctBand],
    syntax: PacketSyntax,
    budget: &mut Budget,
) -> Result<(usize, usize)> {
    let header = read_header(headers, layer, bands, syntax, budget)?;
    let start = skip_sop(body, syntax)?;
    let end = read_bodies(body, start, header.has_bodies, bands, budget)?;
    Ok((header.len, end))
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

struct PacketHeader {
    len: usize,
    has_bodies: bool,
}

fn read_header(
    data: &[u8],
    layer: u32,
    bands: &mut [PrecinctBand],
    syntax: PacketSyntax,
    budget: &mut Budget,
) -> Result<PacketHeader> {
    let mut bio = BioReader::new(data);

    let has_bodies = bio.read(1)? == 1;
    if has_bodies {
        let threshold = i32::try_from(layer)
            .ok()
            .and_then(|l| l.checked_add(1))
            .ok_or_else(|| Jp2Error::InvalidData(format!("layer {layer} out of range")))?;

        let mut found = FoundBlocks::default();
        for band in bands.iter_mut() {
            let mut next = band.first_to_read();
            while let Some(index) = next {
                budget.count_work(1);
                let included = if band.blocks[index as usize].included {
                    bio.read(1)? == 1
                } else {
                    band.read_first_inclusion(&mut bio, index, threshold, &mut found, budget)?
                };
                next = band.advance(index, &mut found);
                if !included {
                    continue;
                }

                let block = &mut band.blocks[index as usize];
                if !block.included {
                    let (x, y) = (index % band.width, index / band.width);
                    budget.count_work(band.zero_bitplanes.num_levels() as u64);
                    block.zero_bitplanes =
                        read_zero_bitplanes(&mut band.zero_bitplanes, &mut bio, x, y)?;
                    block.included = true;
                }
                block.read_contribution(&mut bio, syntax.cblk_style, budget)?;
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
    Ok(PacketHeader {
        len: pos,
        has_bodies,
    })
}

fn read_bodies(
    data: &[u8],
    mut pos: usize,
    has_bodies: bool,
    bands: &mut [PrecinctBand],
    budget: &mut Budget,
) -> Result<usize> {
    if !has_bodies {
        return Ok(pos);
    }
    for band in bands {
        let mut next = band.first_to_read();
        while let Some(index) = next {
            budget.count_work(1);
            let block = &mut band.blocks[index as usize];
            next = block.next_to_read.map(NonZeroU32::get);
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
            grow(&mut block.data, length, budget)?;
            block.data.extend_from_slice(&data[pos..end]);
            pos = end;
        }
    }
    Ok(pos)
}

fn read_zero_bitplanes(tree: &mut TgtTree, bio: &mut BioReader, x: u32, y: u32) -> Result<u32> {
    let value = tree.decode(bio, x, y, MAX_ZERO_BITPLANES + 1)?;
    value.map(|value| value as u32).ok_or_else(|| {
        Jp2Error::InvalidData(format!("more than {MAX_ZERO_BITPLANES} zero bit-planes"))
    })
}

/// The number of coding passes a block adds to a packet (Table B.4).
pub fn read_num_passes(bio: &mut BioReader) -> Result<u32> {
    if bio.read(1)? == 0 {
        return Ok(1);
    }
    if bio.read(1)? == 0 {
        return Ok(2);
    }
    let passes = match bio.read(2)? {
        0b11 => match bio.read(5)? {
            0b11111 => 37 + bio.read(7)?,
            more => 6 + more,
        },
        more => 3 + more,
    };
    Ok(passes)
}
