use justjp2::bio::BioWriter;
use justjp2::budget::Budget;
use justjp2::marker::{ComponentStyle, PocChange, QcdMarker, EPH, SOP};
use justjp2::pi::{PacketIndex, PacketOrder, PiComponent, PiResolution, Progression};
use justjp2::quantize::{derive_step_sizes, StepSize};
use justjp2::t1::CblkStyle;
use justjp2::tcd::{band_rect, precinct_count, resolution_rect, Rect, DEFAULT_PRECINCT_EXP};
use justjp2::tgt::TgtTree;
use justjp2::types::ProgOrder;

use crate::choices::Choices;

pub const GUARD_BITS: u32 = 2;
const MAX_PACKETS_LEN: usize = 640 << 10;
const MAX_CODED_LEN: usize = 64 << 10;
const MAX_CODED_PACKETS: u64 = 4096;
const MAX_CODED_SAMPLE_PASSES: u64 = 2 << 20;
const MAX_CODED_RESOLUTIONS: u32 = 4096;
const MAX_CODED_BITPLANES: u32 = 30;
const MAX_PASSES: u32 = 3 * MAX_CODED_BITPLANES - 2;
const MAX_SEGMENT_BYTES: u32 = 64;
const LONGEST_ONE_BYTE_PACKET: usize = 9;

pub fn progressions(changes: &[PocChange], order: u8) -> Vec<Progression> {
    let order_of = |code| ProgOrder::from_u8(code).expect("an order below 5");
    if changes.is_empty() {
        return vec![Progression::whole(order_of(order))];
    }
    changes
        .iter()
        .map(|change| Progression {
            order: order_of(change.order),
            layer_end: change.layer_end.into(),
            res_start: change.res_start.into(),
            res_end: change.res_end.into(),
            comp_start: change.comp_start.into(),
            comp_end: change.comp_end.into(),
        })
        .collect()
}

pub fn packet_order(
    comps: &[TileComp],
    progressions: &[Progression],
    layers: u32,
    tile: Rect,
) -> Option<Vec<PacketIndex>> {
    let resolutions: u32 = comps
        .iter()
        .map(|comp| u32::from(comp.style.num_decomp) + 1)
        .sum();
    if resolutions > MAX_CODED_RESOLUTIONS {
        return None;
    }
    let pi_comps: Vec<PiComponent> = comps
        .iter()
        .map(|comp| PiComponent {
            dx: comp.dx,
            dy: 1,
            resolutions: (0..=comp.style.num_decomp.into())
                .map(|res| comp.resolution(res))
                .collect(),
        })
        .collect();
    let mut budget = Budget::new(crate::LIMIT);
    let order = PacketOrder::new(progressions, layers, &pi_comps, &mut budget).ok()?;
    if order.count() > MAX_CODED_PACKETS {
        return None;
    }
    order.list(tile.x0, tile.y0, &mut budget).ok()
}

pub struct TileComp<'a> {
    pub dx: u32,
    pub rect: Rect,
    pub style: &'a ComponentStyle,
    pub quantization: &'a QcdMarker,
    pub roi_shift: u8,
}

struct BandBlocks {
    across: u32,
    down: u32,
    bitplanes: u32,
}

impl TileComp<'_> {
    pub fn samples(&self) -> u64 {
        u64::from(self.rect.x1 - self.rect.x0) * u64::from(self.rect.y1 - self.rect.y0)
    }

    fn resolution(&self, res: u32) -> PiResolution {
        let rect = resolution_rect(self.rect, self.style.num_decomp.into(), res);
        let (ppx, ppy) = self.precinct_exps(res);
        let (precincts_across, precincts_down) = precinct_count(rect, ppx, ppy);
        PiResolution {
            x0: rect.x0,
            y0: rect.y0,
            ppx,
            ppy,
            precincts_across,
            precincts_down,
        }
    }

    fn precinct_exps(&self, res: u32) -> (u32, u32) {
        self.style
            .precinct_sizes
            .get(res as usize)
            .map_or((DEFAULT_PRECINCT_EXP, DEFAULT_PRECINCT_EXP), |&size| {
                (u32::from(size & 0x0F), u32::from(size >> 4))
            })
    }

    fn blocks_of(&self, packet: &PacketIndex) -> Vec<BandBlocks> {
        let levels = u32::from(self.style.num_decomp);
        let res = self.resolution(packet.res);
        let halved = u32::from(packet.res > 0);
        let px = (res.x0 >> res.ppx) + packet.precinct % res.precincts_across;
        let py = (res.y0 >> res.ppy) + packet.precinct / res.precincts_across;
        let bands = if packet.res == 0 { 0..1 } else { 1..4 };
        bands
            .map(|band| {
                let rect = if band == 0 {
                    resolution_rect(self.rect, levels, 0)
                } else {
                    let level = levels - packet.res + 1;
                    band_rect(self.rect, level, band & 1, band >> 1)
                };
                let width_exp = u32::from(self.style.cblk_width_exp) + 2;
                let height_exp = u32::from(self.style.cblk_height_exp) + 2;
                let across = blocks_along(px, res.ppx - halved, width_exp, rect.x0, rect.x1);
                let down = blocks_along(py, res.ppy - halved, height_exp, rect.y0, rect.y1);
                let empty = across == 0 || down == 0;
                BandBlocks {
                    across: if empty { 0 } else { across },
                    down: if empty { 0 } else { down },
                    bitplanes: self.bitplanes(packet.res),
                }
            })
            .collect()
    }

    fn bitplanes(&self, res: u32) -> u32 {
        const DERIVED: u8 = 1;
        const NONE: u8 = 0;
        let first = self.quantization.stepsizes[0];
        let exponent = match self.quantization.quant_style & 0x1F {
            NONE => (first >> 3) as u8,
            DERIVED => derive_step_sizes(StepSize::from_u16(first), res)
                .and_then(|steps| steps.last().map(|step| step.exponent))
                .expect("an exponent no smaller than the levels"),
            _ => StepSize::from_u16(first).exponent,
        };
        GUARD_BITS + u32::from(exponent) - 1 + u32::from(self.roi_shift)
    }
}

fn blocks_along(precinct: u32, precinct_exp: u32, block_exp: u32, from: u32, to: u32) -> u32 {
    let block_exp = block_exp.min(precinct_exp);
    let start = (precinct << precinct_exp).max(from);
    let end = ((precinct + 1) << precinct_exp).min(to);
    if start >= end {
        return 0;
    }
    end.div_ceil(1 << block_exp) - (start >> block_exp)
}

pub struct Contribution {
    layers: u32,
    bitplanes: u32,
    passes: u32,
    segment_bytes: u32,
}

impl Contribution {
    pub fn choose(choices: &mut Choices, samples: u64) -> Self {
        let layers = 1 + choices.below(3);
        let affordable = MAX_CODED_SAMPLE_PASSES / (samples.max(1) * u64::from(layers));
        Self {
            layers,
            bitplanes: 1 + choices.below(MAX_CODED_BITPLANES),
            passes: choices
                .count(MAX_PASSES)
                .min(u32::try_from(affordable).unwrap_or(u32::MAX))
                .max(1),
            segment_bytes: choices.either(0, |c| c.count(MAX_SEGMENT_BYTES)),
        }
    }

    fn codeword_segments(&self, layer: u32, style: CblkStyle) -> Vec<u32> {
        let first = layer * self.passes;
        let end = first + self.passes;
        let mut start = first;
        let mut passes = Vec::new();
        for pass in first..end {
            if pass + 1 == end || style.terminates_after(pass) {
                passes.push(pass + 1 - start);
                start = pass + 1;
            }
        }
        passes
    }

    fn header(&self, layer: u32, bands: &[BandBlocks], segments: &[u32]) -> Vec<u8> {
        const FIRST_LBLOCK: u32 = 3;
        let length_bits = u32::BITS - self.segment_bytes.leading_zeros();
        let lblock = length_bits.max(FIRST_LBLOCK);
        let mut bits = BioWriter::new();
        bits.putbit(1);
        for band in bands {
            let zero_bitplanes = band.bitplanes.saturating_sub(self.bitplanes) as i32;
            let mut inclusion = TgtTree::create(band.across, band.down);
            let mut missing = TgtTree::create(band.across, band.down);
            for node in &mut missing.nodes {
                node.value = zero_bitplanes;
            }
            for (y, x) in (0..band.down).flat_map(|y| (0..band.across).map(move |x| (y, x))) {
                if layer == 0 {
                    inclusion.encode(&mut bits, x, y, 1);
                    missing.encode(&mut bits, x, y, zero_bitplanes + 1);
                } else {
                    bits.putbit(1);
                }
                write_num_passes(&mut bits, self.passes);
                if layer == 0 {
                    for _ in FIRST_LBLOCK..lblock {
                        bits.putbit(1);
                    }
                }
                bits.putbit(0);
                for passes in segments {
                    bits.write(self.segment_bytes, lblock + passes.ilog2());
                }
            }
        }
        bits.flush().expect("a writer into memory");
        bits.into_vec()
    }
}

fn write_num_passes(bits: &mut BioWriter, passes: u32) {
    match passes {
        1 => bits.write(0, 1),
        2 => bits.write(0b10, 2),
        3..=5 => bits.write(0b1100 | (passes - 3), 4),
        6..=36 => bits.write(0b1111 << 5 | (passes - 6), 9),
        _ => bits.write(0b1_1111_1111 << 7 | (passes - 37), 16),
    }
}

pub struct Packets {
    sop: bool,
    eph: bool,
    packed: bool,
    written: u16,
    pub headers: Vec<u8>,
    pub data: Vec<u8>,
}

impl Packets {
    pub fn new(sop: bool, eph: bool, packed: bool) -> Self {
        Self {
            sop,
            eph,
            packed,
            written: 0,
            headers: vec![],
            data: vec![],
        }
    }

    fn room(&self) -> usize {
        MAX_PACKETS_LEN.saturating_sub(self.headers.len() + self.data.len())
    }

    fn push(&mut self, header: &[u8], body: impl IntoIterator<Item = u8>) {
        if self.sop {
            self.data.extend(SOP.to_be_bytes());
            self.data.extend([0, 4]);
            self.data.extend(self.written.to_be_bytes());
        }
        self.written = self.written.wrapping_add(1);
        self.push_raw(header);
        if self.eph {
            self.push_raw(&EPH.to_be_bytes());
        }
        self.data.extend(body);
    }

    pub fn push_raw(&mut self, headers: &[u8]) {
        if self.packed {
            self.headers.extend(headers);
        } else {
            self.data.extend(headers);
        }
    }

    pub fn push_run(&mut self, header: u8, count: u32) {
        for _ in 0..count.min((self.room() / LONGEST_ONE_BYTE_PACKET) as u32) {
            self.push(&[header], []);
        }
    }

    pub fn push_coded(
        &mut self,
        order: &[PacketIndex],
        comps: &[TileComp],
        contribution: &Contribution,
        coded: &[u8],
    ) {
        const LONGEST_BLOCK_START: usize = 64;
        const LONGEST_LENGTH: usize = 2;
        const EMPTY: u8 = 0;
        let coded = if coded.is_empty() { &[0][..] } else { coded };
        let mut full = false;
        for packet in order {
            let comp = &comps[packet.comp as usize];
            if packet.layer >= contribution.layers || full {
                self.push(&[EMPTY], []);
                continue;
            }
            let bands = comp.blocks_of(packet);
            let style = CblkStyle::from_bits_truncate(comp.style.cblk_style);
            let segments = contribution.codeword_segments(packet.layer, style);
            let blocks: u32 = bands.iter().map(|band| band.across * band.down).sum();
            let body = segments.len() * contribution.segment_bytes as usize;
            let longest_block = LONGEST_BLOCK_START + segments.len() * LONGEST_LENGTH + body;
            let written = self.headers.len() + self.data.len();
            if written + blocks as usize * longest_block > MAX_CODED_LEN {
                full = true;
                self.push(&[EMPTY], []);
                continue;
            }
            let header = contribution.header(packet.layer, &bands, &segments);
            let body = coded.iter().copied().cycle().take(blocks as usize * body);
            self.push(&header, body);
        }
    }
}
