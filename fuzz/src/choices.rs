use justjp2::marker::{PocChange, SizComp};

use crate::codestream::max_poc_changes;

const MAX_COMPONENTS: u32 = 16_384;
const MAX_LAYERS: u32 = 65_535;
const MAX_LEVELS: u32 = 32;
const MAX_BLOCKS_ACROSS: u32 = 256;
const MAX_TILE_SIDE: u32 = 1024;
const MAX_RUN: u32 = 65_536;
const SUBSAMPLING: [u8; 5] = [1, 2, 4, 64, 128];

pub struct Coding {
    pub comps: u32,
    pub layers: u32,
    pub levels: u32,
}

impl Coding {
    fn packets_of_one_precinct_each(&self) -> u32 {
        self.comps
            .saturating_mul(self.layers)
            .saturating_mul(self.levels + 1)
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

pub struct PacketRun {
    pub header: u8,
    pub count: u32,
}

/// Bytes read as choices. Those that run out read as 0.
pub struct Choices<'a>(&'a [u8]);

impl<'a> Choices<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub fn rest(&self) -> &'a [u8] {
        self.0
    }

    pub fn byte(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }

    pub fn below(&mut self, end: u32) -> u32 {
        u32::from(self.byte()) % end
    }

    pub fn flag(&mut self) -> bool {
        self.below(2) == 1
    }

    pub fn either(&mut self, usual: u32, other: impl FnOnce(&mut Self) -> u32) -> u32 {
        if self.flag() {
            other(self)
        } else {
            usual
        }
    }

    pub fn pick<T: Copy, const N: usize>(&mut self, from: [T; N]) -> T {
        from[self.below(N as u32) as usize]
    }

    pub fn count(&mut self, max: u32) -> u32 {
        let bits = max.ilog2() + 1;
        let shift = self.below(bits + 1);
        let fraction = u32::from(self.byte());
        if shift == bits {
            return max;
        }
        ((1 << shift) + ((fraction << shift) >> 8)).min(max)
    }

    pub fn coding(&mut self) -> Coding {
        let comps = self.either(1, |c| c.count(MAX_COMPONENTS));
        let layers = self.count(MAX_LAYERS);
        let levels = self.levels();
        Coding {
            comps,
            layers,
            levels,
        }
    }

    pub fn levels(&mut self) -> u32 {
        self.either(0, |c| c.below(MAX_LEVELS + 1))
    }

    pub fn tile_side(&mut self, block_side: u32) -> u32 {
        (self.count(MAX_BLOCKS_ACROSS) * block_side).min(MAX_TILE_SIDE)
    }

    pub fn components(&mut self, comps: u32) -> Vec<SizComp> {
        let dx = self.pick(SUBSAMPLING);
        let other_dx = self.pick(SUBSAMPLING);
        let other_comp = self.count(comps) - 1;
        (0..comps)
            .map(|comp| SizComp {
                precision: 7,
                dx: if comp == other_comp { other_dx } else { dx },
                dy: 1,
            })
            .collect()
    }

    pub fn progression_changes(&mut self, coding: &Coding) -> Vec<PocChange> {
        if self.below(3) == 0 {
            return vec![];
        }
        let changes = self.count(max_poc_changes(coding.comps));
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

    pub fn packet_runs(&mut self, coding: &Coding) -> Vec<PacketRun> {
        let runs = self.below(4);
        (0..runs)
            .map(|_| {
                let any = self.byte();
                let header = self.pick([0x00, 0x80, 0xC0, any]);
                let every_packet = coding.packets_of_one_precinct_each().min(MAX_RUN);
                let count = self.either(every_packet, |c| c.count(MAX_RUN));
                PacketRun { header, count }
            })
            .collect()
    }
}
