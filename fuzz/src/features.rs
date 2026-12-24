use justjp2::bio::BioWriter;
use justjp2::budget::Budget;
use justjp2::marker::{
    write_cod, write_qcd, CodMarker, ComponentStyle, PocChange, QcdMarker, SizComp, COC, EPH, PPT,
    QCC, RGN, SOP,
};
use justjp2::pi::{PacketIndex, PacketOrder, PiComponent, PiResolution, Progression};
use justjp2::quantize::{derive_step_sizes, StepSize};
use justjp2::stream::VecWriter;
use justjp2::t1::CblkStyle;
use justjp2::tcd::{band_rect, precinct_count, resolution_rect, Rect, DEFAULT_PRECINCT_EXP};
use justjp2::tgt::TgtTree;
use justjp2::types::ProgOrder;

use crate::choices::{Choices, Coding};
use crate::codestream::{
    write_component_index, write_poc, write_segment, Codestream, Order, Split, TilePart, MAX_TILES,
};

const MAX_TILE_PARTS: u32 = 255;
const MAX_OVERRIDES_LEN: usize = 384 << 10;
const MAX_PACKETS_LEN: usize = 640 << 10;
const MAX_CODED_LEN: usize = 64 << 10;
const MAX_CODED_PACKETS: u64 = 4096;
const MAX_CODED_SAMPLE_PASSES: u64 = 2 << 20;
const MAX_CODED_RESOLUTIONS: u32 = 4096;
const MAX_CODED_BITPLANES: u32 = 30;
const MAX_PASSES: u32 = 3 * MAX_CODED_BITPLANES - 2;
const MAX_SEGMENT_BYTES: u32 = 64;
const LONGEST_ONE_BYTE_PACKET: usize = 9;
const GUARD_BITS: u32 = 2;
const HAS_PRECINCTS: u8 = 1;
const HAS_SOP: u8 = 2;
const HAS_EPH: u8 = 4;

/// Writes a J2K codestream that holds the features `assembled` leaves out: COC,
/// QCC, RGN, PPM, PPT, SOP, EPH, precinct sizes, code-block styles, the 9/7
/// transform and the component transform. `choices` decide which, and its
/// counts, sizes and packets. Choices that run out read as 0.
pub fn codestream(choices: &[u8]) -> Vec<u8> {
    let choices = &mut Choices::new(choices);
    let coding = choices.coding();
    let tiles = choices.either(1, |c| c.count(MAX_TILES));
    let parts = choices.either(1, |c| c.count(MAX_TILE_PARTS));
    let style = component_style(choices, coding.levels);
    let quantization = quantization(choices, &style);
    let overrides = Overrides::choose(choices, &coding, &style);
    let coding_in_tiles = choices.flag();
    let (overrides_in_main, overrides_in_tiles) =
        choices.pick([(true, false), (false, true), (true, true)]);
    let tile_width = choices.tile_side(4 << style.cblk_width_exp);
    let tile_height = choices.tile_side(4 << style.cblk_height_exp);
    let x_offset = choices.either(0, |c| c.count(tile_width) - 1);
    let comps = choices.components(coding.comps);
    let prog_order = choices.below(5) as u8;
    let main_changes = choices.progression_changes(&coding);
    let part_changes = choices.progression_changes(&coding);
    let colour_transform = choices.flag();
    let sop = choices.flag();
    let sop_written = choices.flag();
    let eph = choices.flag();
    let carrier = choices.pick([Carrier::TileData, Carrier::Ppm, Carrier::Ppt]);
    let split = Split {
        segment_len: choices.either(Split::MAX_SEGMENT_LEN as u32, |c| {
            c.count(Split::MAX_SEGMENT_LEN as u32)
        }) as usize,
        order: order(choices),
    };
    let packets_in_every_part = choices.flag();
    let contribution = choices.flag();

    let tile = Rect {
        x0: x_offset,
        y0: 0,
        x1: tile_width,
        y1: tile_height,
    };
    let coding_overridden = overrides_in_tiles || !coding_in_tiles;
    let tile_comps: Vec<TileComp> = comps
        .iter()
        .zip(0..)
        .map(|(siz, comp)| {
            let own = overrides.covers(comp).then_some(&overrides);
            let own_coding = own.filter(|_| coding_overridden);
            TileComp {
                dx: u32::from(siz.dx),
                rect: Rect {
                    x0: tile.x0.div_ceil(u32::from(siz.dx)),
                    x1: tile.x1.div_ceil(u32::from(siz.dx)),
                    ..tile
                },
                style: own_coding.and_then(|o| o.style.as_ref()).unwrap_or(&style),
                quantization: own_coding
                    .and_then(|o| o.quantization.as_ref())
                    .unwrap_or(&quantization),
                roi_shift: own.and_then(|o| o.roi_shift).unwrap_or(0),
            }
        })
        .collect();

    let samples: u64 = tile_comps.iter().map(TileComp::samples).sum();
    let contribution =
        contribution.then(|| Contribution::choose(choices, samples * u64::from(tiles)));

    let mut packets = Packets {
        sop: sop && sop_written,
        eph,
        packed: !matches!(carrier, Carrier::TileData),
        written: 0,
        headers: vec![],
        data: vec![],
    };
    let changes = if part_changes.is_empty() {
        &main_changes
    } else {
        &part_changes
    };
    let progressions = progressions(changes, prog_order);
    let coded_order = contribution
        .as_ref()
        .and_then(|_| packet_order(&tile_comps, &progressions, coding.layers, tile));
    match (contribution, coded_order) {
        (Some(contribution), Some(order)) => {
            packets.push_coded(&order, &tile_comps, &contribution, choices.rest());
        }
        _ => {
            for run in choices.packet_runs(&coding) {
                packets.push_run(run.header, run.count);
            }
            packets.push_raw(choices.rest());
        }
    }

    let cod = CodMarker {
        coding_style: precinct_flag(&style)
            | if sop { HAS_SOP } else { 0 }
            | if eph { HAS_EPH } else { 0 },
        prog_order,
        num_layers: coding.layers as u16,
        mct: u8::from(colour_transform && takes_colour_transform(&comps, &tile_comps)),
        style: style.clone(),
    };
    let write_coding = |out: &mut VecWriter| {
        write_cod(out, &cod);
        write_qcd(out, &quantization);
    };
    let mut main_segments = VecWriter::new();
    write_coding(&mut main_segments);
    if overrides_in_main {
        main_segments.write_bytes(&overrides.segments);
    }
    write_poc(&mut main_segments, &main_changes, coding.comps);

    let tile_part = |first: bool| {
        let mut segments = VecWriter::new();
        if first && coding_in_tiles {
            write_coding(&mut segments);
        }
        if first && overrides_in_tiles {
            segments.write_bytes(&overrides.segments);
        }
        write_poc(&mut segments, &part_changes, coding.comps);
        let (headers, data) = if first || packets_in_every_part {
            (packets.headers.clone(), packets.data.clone())
        } else {
            (vec![], vec![])
        };
        if matches!(carrier, Carrier::Ppt) {
            split.write(&mut segments, PPT, &headers, &[]);
        }
        TilePart {
            segments: segments.into_vec(),
            ppm_headers: headers,
            data,
        }
    };
    let (first_part, later_part) = (tile_part(true), tile_part(false));

    Codestream {
        tile_width,
        tile_height,
        x_offset,
        comps,
        main_segments: main_segments.into_vec(),
        ppm: matches!(carrier, Carrier::Ppm).then_some(split),
        first_part,
        later_part,
    }
    .write(tiles, parts)
}

#[derive(Clone, Copy)]
enum Carrier {
    TileData,
    Ppm,
    Ppt,
}

fn order(choices: &mut Choices) -> Order {
    choices.pick([Order::Ascending, Order::Descending, Order::SecondHalfFirst])
}

fn component_style(choices: &mut Choices, levels: u32) -> ComponentStyle {
    let width_exp = choices.below(9);
    let height_exp = choices.below(9 - width_exp);
    let cblk_style = choices.either(0, |c| c.below(64));
    let transform = choices.below(2);
    let precinct_sizes = if choices.flag() {
        let (ppx, ppy) = (choices.below(16) as u8, choices.below(16) as u8);
        let mut sizes = vec![ppx.max(1) | ppy.max(1) << 4; levels as usize + 1];
        sizes[0] = ppx | ppy << 4;
        sizes
    } else {
        vec![]
    };
    ComponentStyle {
        num_decomp: levels as u8,
        cblk_width_exp: width_exp as u8,
        cblk_height_exp: height_exp as u8,
        cblk_style: cblk_style as u8,
        transform: transform as u8,
        precinct_sizes,
    }
}

fn precinct_flag(style: &ComponentStyle) -> u8 {
    if style.precinct_sizes.is_empty() {
        0
    } else {
        HAS_PRECINCTS
    }
}

fn quantization(choices: &mut Choices, style: &ComponentStyle) -> QcdMarker {
    let exponent = 8 + choices.below(4) as u8;
    let derived = choices.flag();
    let bands = 1 + 3 * usize::from(style.num_decomp);
    let step = |exponent| {
        StepSize {
            exponent,
            mantissa: 0,
        }
        .to_u16()
    };
    let (quant_style, stepsizes) = match (style.transform, derived) {
        (1, _) => (0, vec![u16::from(exponent) << 3; bands]),
        (_, true) => (1, vec![step(exponent.max(style.num_decomp).min(31))]),
        (_, false) => (2, vec![step(exponent); bands]),
    };
    QcdMarker {
        quant_style: quant_style | (GUARD_BITS as u8) << 5,
        stepsizes,
    }
}

struct Overrides {
    first: u32,
    count: u32,
    style: Option<ComponentStyle>,
    quantization: Option<QcdMarker>,
    roi_shift: Option<u8>,
    segments: Vec<u8>,
}

impl Overrides {
    fn choose(choices: &mut Choices, coding: &Coding, base: &ComponentStyle) -> Self {
        let first = choices.either(0, |c| c.count(coding.comps) - 1);
        let rest = coding.comps - first;
        let count = choices.either(rest, |c| c.count(rest));
        let order = order(choices);
        let style = choices.flag().then(|| {
            let levels = choices.either(coding.levels, Choices::levels);
            component_style(choices, levels)
        });
        let needs_quantization = style.as_ref().is_some_and(|style| {
            style.transform != base.transform || style.num_decomp > base.num_decomp
        });
        let quantization = (choices.flag() || needs_quantization)
            .then(|| quantization(choices, style.as_ref().unwrap_or(base)));
        let roi_shift = choices.flag().then(|| choices.count(255) as u8);

        let mut fields_by_marker = vec![];
        if let Some(style) = &style {
            fields_by_marker.push((COC, coc_fields(style)));
        }
        if let Some(quantization) = &quantization {
            fields_by_marker.push((QCC, payload_of(|out| write_qcd(out, quantization))));
        }
        if let Some(shift) = roi_shift {
            fields_by_marker.push((RGN, vec![0, shift]));
        }
        let write_for = |out: &mut VecWriter, comp: u32| {
            for (marker, fields) in &fields_by_marker {
                let mut payload = VecWriter::new();
                write_component_index(&mut payload, coding.comps, comp as u16);
                payload.write_bytes(fields);
                write_segment(out, *marker, payload.as_slice());
            }
        };
        let mut one = VecWriter::new();
        write_for(&mut one, first);
        let count = count.min((MAX_OVERRIDES_LEN / one.tell().max(1)) as u32);
        let mut indices: Vec<u32> = (first..first + count).collect();
        order.arrange(&mut indices);
        let mut segments = VecWriter::new();
        for comp in indices {
            write_for(&mut segments, comp);
        }
        Self {
            first,
            count,
            style,
            quantization,
            roi_shift,
            segments: segments.into_vec(),
        }
    }

    fn covers(&self, comp: u32) -> bool {
        (self.first..self.first + self.count).contains(&comp)
    }
}

fn coc_fields(style: &ComponentStyle) -> Vec<u8> {
    const SCOD_AND_SGCOD_LEN: usize = 5;
    let cod = CodMarker {
        coding_style: 0,
        prog_order: 0,
        num_layers: 1,
        mct: 0,
        style: style.clone(),
    };
    let mut fields = vec![precinct_flag(style)];
    fields.extend(&payload_of(|out| write_cod(out, &cod))[SCOD_AND_SGCOD_LEN..]);
    fields
}

fn payload_of(write: impl FnOnce(&mut VecWriter)) -> Vec<u8> {
    const MARKER_AND_LENGTH: usize = 4;
    let mut segment = VecWriter::new();
    write(&mut segment);
    segment.as_slice()[MARKER_AND_LENGTH..].to_vec()
}

fn takes_colour_transform(siz: &[SizComp], comps: &[TileComp]) -> bool {
    match (siz, comps) {
        ([a, b, c, ..], [x, y, z, ..]) => {
            a == b
                && a == c
                && x.style.transform == y.style.transform
                && x.style.transform == z.style.transform
        }
        _ => false,
    }
}

fn progressions(changes: &[PocChange], order: u8) -> Vec<Progression> {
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

fn packet_order(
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

struct TileComp<'a> {
    dx: u32,
    rect: Rect,
    style: &'a ComponentStyle,
    quantization: &'a QcdMarker,
    roi_shift: u8,
}

struct BandBlocks {
    across: u32,
    down: u32,
    bitplanes: u32,
}

impl TileComp<'_> {
    fn samples(&self) -> u64 {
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

struct Contribution {
    layers: u32,
    bitplanes: u32,
    passes: u32,
    segment_bytes: u32,
}

impl Contribution {
    fn choose(choices: &mut Choices, samples: u64) -> Self {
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
        let mut header = bits.into_vec();
        if header.last() == Some(&0xFF) {
            header.push(0);
        }
        header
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

struct Packets {
    sop: bool,
    eph: bool,
    packed: bool,
    written: u16,
    headers: Vec<u8>,
    data: Vec<u8>,
}

impl Packets {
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

    fn push_raw(&mut self, headers: &[u8]) {
        if self.packed {
            self.headers.extend(headers);
        } else {
            self.data.extend(headers);
        }
    }

    fn push_run(&mut self, header: u8, count: u32) {
        for _ in 0..count.min((self.room() / LONGEST_ONE_BYTE_PACKET) as u32) {
            self.push(&[header], []);
        }
    }

    fn push_coded(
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
