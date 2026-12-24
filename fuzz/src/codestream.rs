use justjp2::marker::{
    write_siz, write_sot, PocChange, SizComp, SizMarker, SotMarker, EOC, POC, PPM, SOC, SOD,
};
use justjp2::stream::VecWriter;

pub const MAX_TILES: u32 = 65_534;
const MAX_LEN: usize = 2 << 20;
const MARKER_LEN: usize = 2;
const SOT_LEN: usize = 12;
const NPPM_LEN: usize = 4;
const MAX_SPLIT_SEGMENTS: usize = 256;
const SPLIT_SEGMENT_OVERHEAD: usize = MARKER_LEN + 3;

/// A J2K codestream whose tiles all hold the same tile-parts.
pub struct Codestream {
    pub tile_width: u32,
    pub tile_height: u32,
    pub x_offset: u32,
    pub comps: Vec<SizComp>,
    pub main_segments: Vec<u8>,
    pub ppm: Option<Split>,
    pub first_part: TilePart,
    pub later_part: TilePart,
}

#[derive(Default)]
pub struct TilePart {
    pub segments: Vec<u8>,
    pub packet_headers: Vec<u8>,
    pub data: Vec<u8>,
}

impl TilePart {
    fn len(&self) -> usize {
        SOT_LEN + self.segments.len() + MARKER_LEN + self.data.len()
    }
}

impl Codestream {
    /// Writes it with as many of `tiles` tiles, each in as many of `parts`
    /// tile-parts, as fit.
    pub fn write(&self, tiles: u32, parts: u32) -> Vec<u8> {
        let siz_len = 40 + 3 * self.comps.len();
        let ppm_overhead = self
            .ppm
            .as_ref()
            .map_or(0, |_| MAX_SPLIT_SEGMENTS * SPLIT_SEGMENT_OVERHEAD);
        let room = MAX_LEN - siz_len - self.main_segments.len() - ppm_overhead - 2 * MARKER_LEN;
        let len_of = |part: &TilePart| {
            let ppm_entry = self
                .ppm
                .as_ref()
                .map_or(0, |_| NPPM_LEN + part.packet_headers.len());
            part.len() + ppm_entry
        };
        let (first_len, later_len) = (len_of(&self.first_part), len_of(&self.later_part));
        let parts = parts.min(1 + ((room - first_len) / later_len) as u32);
        let tile_len = first_len + (parts as usize - 1) * later_len;
        let tiles = tiles.min((room / tile_len) as u32);

        let mut out = VecWriter::with_capacity(MAX_LEN);
        out.write_u16_be(SOC);
        write_siz(
            &mut out,
            &SizMarker {
                profile: 0,
                width: self.tile_width * tiles,
                height: self.tile_height,
                x_offset: self.x_offset,
                y_offset: 0,
                tile_width: self.tile_width,
                tile_height: self.tile_height,
                tile_x_offset: 0,
                tile_y_offset: 0,
                num_comps: self.comps.len() as u16,
                comps: self.comps.clone(),
            },
        );
        out.write_bytes(&self.main_segments);
        let part_of_tile = |part| {
            if part == 0 {
                &self.first_part
            } else {
                &self.later_part
            }
        };
        if let Some(split) = &self.ppm {
            let mut series = Vec::new();
            let mut entries = Vec::new();
            for _ in 0..tiles {
                for part in 0..parts {
                    let headers = &part_of_tile(part).packet_headers;
                    entries.push(series.len());
                    series.extend((headers.len() as u32).to_be_bytes());
                    series.extend(headers);
                }
            }
            split.write(&mut out, PPM, &series, &entries);
        }
        for tile in 0..tiles {
            for part in 0..parts {
                let rest = part_of_tile(part);
                write_sot(
                    &mut out,
                    &SotMarker {
                        tile_index: tile as u16,
                        tile_part_len: rest.len() as u32,
                        tile_part_no: part as u8,
                        num_tile_parts: parts as u8,
                    },
                );
                out.write_bytes(&rest.segments);
                out.write_u16_be(SOD);
                out.write_bytes(&rest.data);
            }
        }
        out.write_u16_be(EOC);
        out.into_vec()
    }
}

/// How packed packet headers are cut into PPM or PPT segments, and the order
/// the segments are written in.
pub struct Split {
    pub segment_len: usize,
    pub order: Order,
}

impl Split {
    pub const MAX_SEGMENT_LEN: usize = u16::MAX as usize - 3;

    /// Writes `bytes` as `marker` segments, none ending inside one of the
    /// Nppm that start at `entries`.
    pub fn write(&self, out: &mut VecWriter, marker: u16, bytes: &[u8], entries: &[usize]) {
        let least = bytes.len().div_ceil(MAX_SPLIT_SEGMENTS) + NPPM_LEN - 1;
        let segment_len = self.segment_len.max(least);
        let mut segments = Vec::new();
        let mut start = 0;
        while start < bytes.len() {
            let mut end = (start + segment_len).min(bytes.len());
            let entry = entries[..entries.partition_point(|&entry| entry < end)].last();
            if let Some(&entry) = entry.filter(|&&entry| end < entry + NPPM_LEN) {
                end = if entry > start {
                    entry
                } else {
                    entry + NPPM_LEN
                };
            }
            segments.push((segments.len() as u8, &bytes[start..end]));
            start = end;
        }
        self.order.arrange(&mut segments);
        for (index, segment) in segments {
            write_segment(out, marker, &[&[index], segment].concat());
        }
    }
}

#[derive(Clone, Copy)]
pub enum Order {
    Ascending,
    Descending,
    SecondHalfFirst,
}

impl Order {
    pub fn arrange<T>(&self, items: &mut [T]) {
        match self {
            Self::Ascending => {}
            Self::Descending => items.reverse(),
            Self::SecondHalfFirst => items.rotate_left(items.len() / 2),
        }
    }
}

pub fn write_segment(out: &mut VecWriter, marker: u16, payload: &[u8]) {
    out.write_u16_be(marker);
    out.write_u16_be(2 + payload.len() as u16);
    out.write_bytes(payload);
}

pub fn write_component_index(out: &mut VecWriter, comps: u32, index: u16) {
    if component_index_len(comps) == 2 {
        out.write_u16_be(index);
    } else {
        out.write_u8(index as u8);
    }
}

fn component_index_len(comps: u32) -> u32 {
    if comps > 256 {
        2
    } else {
        1
    }
}

pub fn max_poc_changes(comps: u32) -> u32 {
    (u32::from(u16::MAX) - 2) / (5 + 2 * component_index_len(comps))
}

pub fn write_poc(out: &mut VecWriter, changes: &[PocChange], comps: u32) {
    if changes.is_empty() {
        return;
    }
    let mut payload = VecWriter::new();
    for change in changes {
        payload.write_u8(change.res_start);
        write_component_index(&mut payload, comps, change.comp_start);
        payload.write_u16_be(change.layer_end);
        payload.write_u8(change.res_end);
        write_component_index(&mut payload, comps, change.comp_end);
        payload.write_u8(change.order);
    }
    write_segment(out, POC, payload.as_slice());
}
