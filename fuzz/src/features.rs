use justjp2::marker::{
    write_cod, write_qcd, CodMarker, ComponentStyle, QcdMarker, SizComp, COC, PPT, QCC, RGN,
};
use justjp2::quantize::StepSize;
use justjp2::stream::VecWriter;
use justjp2::tcd::Rect;

use crate::choices::{Choices, Coding};
use crate::codestream::{
    write_component_index, write_poc, write_segment, Codestream, Order, Split, TilePart, MAX_TILES,
};
use crate::packets::{packet_order, progressions, Contribution, Packets, TileComp, GUARD_BITS};

const MAX_TILE_PARTS: u32 = 255;
const MAX_OVERRIDES_LEN: usize = 384 << 10;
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

    let mut packets = Packets::new(
        sop && sop_written,
        eph,
        !matches!(carrier, Carrier::TileData),
    );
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
            packet_headers: headers,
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
