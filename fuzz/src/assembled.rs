use justjp2::marker::{
    write_cod, write_qcd, write_siz, write_sot, CodMarker, ComponentStyle, PocChange, QcdMarker,
    SizComp, SizMarker, SotMarker, EOC, POC, SOC, SOD,
};
use justjp2::stream::VecWriter;

const MAX_LEN: usize = 2 << 20;
const MARKER_LEN: usize = 2;
const SOT_LEN: usize = 12;
const MAX_COMPONENTS: u32 = 16_384;
const MAX_LAYERS: u32 = 65_535;
const MAX_LEVELS: u32 = 32;
const MAX_TILES: u32 = 65_534;
const MAX_TILE_PARTS: u32 = 32;
const MAX_BLOCKS_ACROSS: u32 = 256;
const MAX_TILE_SIDE: u32 = 1024;
const MAX_RUN: u32 = 65_536;
const SUBSAMPLING: [u8; 5] = [1, 2, 4, 64, 128];

/// Writes a J2K codestream whose counts, sizes and packets `choices` decide.
/// Choices that run out read as 0.
pub fn codestream(choices: &[u8]) -> Vec<u8> {
    let choices = &mut Choices(choices);
    let comps = choices.either(1, |c| c.count(MAX_COMPONENTS));
    let layers = choices.count(MAX_LAYERS);
    let levels = choices.either(0, |c| c.below(MAX_LEVELS + 1));
    let coding = Coding {
        comps,
        layers,
        levels,
    };
    let tiles = choices.either(1, |c| c.count(MAX_TILES));
    let cblk_exp = choices.below(5);
    let tile_width = choices.tile_side(cblk_exp);
    let tile_height = choices.tile_side(cblk_exp);
    let x_offset = choices.either(0, |c| c.count(tile_width) - 1);
    let order = choices.below(5) as u8;
    let dx = choices.pick(SUBSAMPLING);
    let other_dx = choices.pick(SUBSAMPLING);
    let other_comp = choices.count(comps) - 1;
    let cod_in_tiles = choices.flag();
    let main_changes = choices.progression_changes(&coding);
    let parts = choices.either(1, |c| c.count(MAX_TILE_PARTS));
    let part_changes = choices.progression_changes(&coding);
    let packets_in_every_part = choices.flag();
    let packets = choices.packets(&coding);

    let cod = CodMarker {
        coding_style: 0,
        prog_order: order,
        num_layers: layers as u16,
        mct: 0,
        style: ComponentStyle {
            num_decomp: levels as u8,
            cblk_width_exp: cblk_exp as u8,
            cblk_height_exp: cblk_exp as u8,
            cblk_style: 0,
            transform: 1,
            precinct_sizes: vec![],
        },
    };
    let mut main_coding = VecWriter::new();
    write_cod(&mut main_coding, &cod);
    write_qcd(
        &mut main_coding,
        &QcdMarker {
            quant_style: 2 << 5,
            stepsizes: vec![8 << 3; 1 + 3 * levels as usize],
        },
    );
    write_poc(&mut main_coding, &main_changes, comps);

    let after_sot = |first: bool| {
        let mut out = VecWriter::new();
        if first && cod_in_tiles {
            write_cod(&mut out, &cod);
        }
        write_poc(&mut out, &part_changes, comps);
        out.write_u16_be(SOD);
        if first || packets_in_every_part {
            out.write_bytes(&packets);
        }
        out.into_vec()
    };
    let (first_part, later_part) = (after_sot(true), after_sot(false));

    let siz_len = 40 + 3 * comps as usize;
    let room = MAX_LEN - siz_len - main_coding.tell() - 2 * MARKER_LEN;
    let (first_len, later_len) = (SOT_LEN + first_part.len(), SOT_LEN + later_part.len());
    let parts = parts.min(1 + ((room - first_len) / later_len) as u32);
    let tile_len = first_len + (parts as usize - 1) * later_len;
    let tiles = tiles.min((room / tile_len) as u32);

    let mut out = VecWriter::with_capacity(MAX_LEN);
    out.write_u16_be(SOC);
    write_siz(
        &mut out,
        &SizMarker {
            profile: 0,
            width: tile_width * tiles,
            height: tile_height,
            x_offset,
            y_offset: 0,
            tile_width,
            tile_height,
            tile_x_offset: 0,
            tile_y_offset: 0,
            num_comps: comps as u16,
            comps: (0..comps)
                .map(|comp| SizComp {
                    precision: 7,
                    dx: if comp == other_comp { other_dx } else { dx },
                    dy: 1,
                })
                .collect(),
        },
    );
    out.write_bytes(main_coding.as_slice());
    for tile in 0..tiles {
        for part in 0..parts {
            let rest = if part == 0 { &first_part } else { &later_part };
            write_sot(
                &mut out,
                &SotMarker {
                    tile_index: tile as u16,
                    tile_part_len: (SOT_LEN + rest.len()) as u32,
                    tile_part_no: part as u8,
                    num_tile_parts: parts as u8,
                },
            );
            out.write_bytes(rest);
        }
    }
    out.write_u16_be(EOC);
    out.into_vec()
}

struct Coding {
    comps: u32,
    layers: u32,
    levels: u32,
}

impl Coding {
    fn packets_of_one_precinct_each(&self) -> u32 {
        self.comps
            .saturating_mul(self.layers)
            .saturating_mul(self.levels + 1)
    }
}

fn write_poc(out: &mut VecWriter, changes: &[PocChange], comps: u32) {
    if changes.is_empty() {
        return;
    }
    let wide = has_wide_indices(comps);
    let write_index = |out: &mut VecWriter, index: u16| {
        if wide {
            out.write_u16_be(index);
        } else {
            out.write_u8(index as u8);
        }
    };
    out.write_u16_be(POC);
    out.write_u16_be(2 + change_len(comps) * changes.len() as u16);
    for change in changes {
        out.write_u8(change.res_start);
        write_index(out, change.comp_start);
        out.write_u16_be(change.layer_end);
        out.write_u8(change.res_end);
        write_index(out, change.comp_end);
        out.write_u8(change.order);
    }
}

fn has_wide_indices(comps: u32) -> bool {
    comps > 256
}

fn change_len(comps: u32) -> u16 {
    if has_wide_indices(comps) {
        9
    } else {
        7
    }
}

struct ChangePattern {
    first: PocChange,
    layer_step: u32,
    comp_step: u32,
}

impl ChangePattern {
    fn nth(&self, n: u32, coding: &Coding) -> PocChange {
        let mut change = self.first;
        if self.layer_step > 0 {
            change.layer_end = self.layer_step.saturating_mul(n + 1).min(coding.layers) as u16;
        }
        if self.comp_step > 0 {
            let comp_end = u32::from(change.comp_start) + 1 + self.comp_step * n;
            change.comp_end = comp_end.min(coding.comps) as u16;
        }
        change
    }
}

struct Choices<'a>(&'a [u8]);

impl Choices<'_> {
    fn byte(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }

    fn below(&mut self, end: u32) -> u32 {
        u32::from(self.byte()) % end
    }

    fn flag(&mut self) -> bool {
        self.below(2) == 1
    }

    fn either(&mut self, usual: u32, other: impl FnOnce(&mut Self) -> u32) -> u32 {
        if self.flag() {
            other(self)
        } else {
            usual
        }
    }

    fn pick<const N: usize>(&mut self, from: [u8; N]) -> u8 {
        from[self.below(N as u32) as usize]
    }

    fn count(&mut self, max: u32) -> u32 {
        let bits = max.ilog2() + 1;
        let shift = self.below(bits + 1);
        let fraction = u32::from(self.byte());
        if shift == bits {
            return max;
        }
        ((1 << shift) + ((fraction << shift) >> 8)).min(max)
    }

    fn tile_side(&mut self, cblk_exp: u32) -> u32 {
        (self.count(MAX_BLOCKS_ACROSS) * (4 << cblk_exp)).min(MAX_TILE_SIDE)
    }

    fn progression_changes(&mut self, coding: &Coding) -> Vec<PocChange> {
        if self.below(3) == 0 {
            return vec![];
        }
        let max = (u32::from(u16::MAX) - 2) / u32::from(change_len(coding.comps));
        let changes = self.count(max);
        let num_patterns = 1 + self.below(3);
        let patterns: Vec<_> = (0..num_patterns)
            .map(|_| self.change_pattern(coding))
            .collect();
        (0..changes)
            .map(|n| patterns[(n % num_patterns) as usize].nth(n / num_patterns, coding))
            .collect()
    }

    fn change_pattern(&mut self, coding: &Coding) -> ChangePattern {
        let resolutions = coding.levels + 1;
        let res_start = self.either(0, |c| c.below(resolutions));
        let res_end = self.either(resolutions, |c| {
            (res_start + 1 + c.below(resolutions)).min(resolutions)
        });
        let comp_start = self.either(0, |c| c.count(coding.comps) - 1);
        let comp_end = self.either(coding.comps, |c| {
            (comp_start + c.count(coding.comps)).min(coding.comps)
        });
        let layer_end = self.either(coding.layers, |c| c.count(coding.layers));
        let order = self.below(5) as u8;
        ChangePattern {
            first: PocChange {
                res_start: res_start as u8,
                comp_start: comp_start as u16,
                layer_end: layer_end as u16,
                res_end: res_end as u8,
                comp_end: comp_end as u16,
                order,
            },
            layer_step: self.either(0, |c| c.count(coding.layers)),
            comp_step: self.below(3),
        }
    }

    fn packets(&mut self, coding: &Coding) -> Vec<u8> {
        let mut packets = Vec::new();
        for _ in 0..self.below(4) {
            let any = self.byte();
            let value = self.pick([0x00, 0x80, 0xC0, any]);
            let every_packet = coding.packets_of_one_precinct_each().min(MAX_RUN);
            let run = self.either(every_packet, |c| c.count(MAX_RUN));
            packets.resize(packets.len() + run as usize, value);
        }
        packets.extend(self.0);
        packets
    }
}
