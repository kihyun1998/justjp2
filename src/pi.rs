//! Packet order: the sequence of (layer, resolution, component, precinct) in
//! which the packets of a tile appear, for the five progression orders of
//! ITU-T T.800 B.12.1.

use crate::budget::{grow, Budget};
use crate::error::Result;
use crate::types::ProgOrder;
use std::ops::Range;

/// One resolution level of a tile-component, as the packet order needs it.
#[derive(Debug, Clone)]
pub struct PiResolution {
    /// The resolution's left edge on its own grid, `trx0` (T.800 B-14).
    pub x0: u32,
    /// The resolution's top edge on its own grid, `try0`.
    pub y0: u32,
    /// The precinct width exponent, PPx.
    pub ppx: u32,
    /// The precinct height exponent, PPy.
    pub ppy: u32,
    /// Precincts across (B-16).
    pub precincts_across: u32,
    /// Precincts down.
    pub precincts_down: u32,
}

/// One component of a tile: its sub-sampling factors and its resolution
/// levels, from the NL·LL band (r = 0) up.
#[derive(Debug, Clone)]
pub struct PiComponent {
    /// XRsiz.
    pub dx: u32,
    /// YRsiz.
    pub dy: u32,
    pub resolutions: Vec<PiResolution>,
}

/// Identifies a single packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketIndex {
    pub layer: u32,
    pub res: u32,
    pub comp: u32,
    /// The precinct's index in raster order within its resolution (B.6).
    pub precinct: u32,
}

/// A progression order volume (T.800 B.12.2): the packets of layers below
/// `layer_end`, resolutions from `res_start` up to `res_end` and components
/// from `comp_start` up to `comp_end` (each end exclusive), in progression
/// order `order`. A bound past what the tile has is cut to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progression {
    pub order: ProgOrder,
    /// LYEpoc.
    pub layer_end: u32,
    /// RSpoc.
    pub res_start: u32,
    /// REpoc.
    pub res_end: u32,
    /// CSpoc.
    pub comp_start: u32,
    /// CEpoc.
    pub comp_end: u32,
}

impl Progression {
    /// The one volume of a tile without POC: every packet, in `order`.
    pub fn whole(order: ProgOrder) -> Self {
        Self {
            order,
            layer_end: u32::MAX,
            res_start: 0,
            res_end: u32::MAX,
            comp_start: 0,
            comp_end: u32::MAX,
        }
    }

    fn miss(&self, first: Pair, last: Pair) -> bool {
        last.res < self.res_start
            || first.res >= self.res_end
            || (first.res == last.res
                && (last.comp < self.comp_start || first.comp >= self.comp_end))
    }
}

type PrecinctKey = ((u64, u64, u64, u64), u32, u32, u32, u32);

/// The packets of a tile with `num_layers` layers, in the progression order
/// volumes `progressions` one after another (T.800 B.12.1, B.12.2), counted
/// when it is made and listed by [`PacketOrder::list`]. Within a volume a
/// resolution and component start at the first layer no earlier volume
/// included, so no packet appears twice; a packet outside every volume does
/// not appear. A resolution with no precincts has no packets.
pub struct PacketOrder<'a> {
    progressions: &'a [Progression],
    comps: &'a [PiComponent],
    extent: Extent,
    raises: Vec<Raise>,
    count: u64,
}

impl<'a> PacketOrder<'a> {
    /// Count the packets of `progressions` over `comps`, without listing
    /// them. What it keeps to list them, the resolutions with precincts and
    /// the volumes that give packets of each, is charged to `budget`.
    ///
    /// # Errors
    /// `LimitExceeded` when `budget` cannot take that state.
    pub fn new(
        progressions: &'a [Progression],
        num_layers: u32,
        comps: &'a [PiComponent],
        budget: &mut Budget,
    ) -> Result<Self> {
        Self::sharing(None, progressions, num_layers, comps, budget)
    }

    pub(crate) fn sharing(
        shared: Option<&mut SharedRaises>,
        progressions: &'a [Progression],
        num_layers: u32,
        comps: &'a [PiComponent],
        budget: &mut Budget,
    ) -> Result<Self> {
        let extent = Extent::of(num_layers, comps);
        let pairs = pairs_with_precincts(comps, &extent, budget)?;
        let raises = match shared {
            Some(shared) => shared.raises_of(&pairs, progressions, &extent, budget)?,
            None => {
                let mut raises = Vec::new();
                find_raises(&pairs, progressions, &extent, &mut raises, budget)?;
                raises
            }
        };
        budget.count_work(raises.len() as u64);
        let count = raises.iter().fold(0u64, |count, raise| {
            let layer_end = extent.layer_end(&progressions[raise.volume as usize]);
            let layers = u64::from(layer_end - raise.from);
            count.saturating_add(layers.saturating_mul(precincts(comps, raise.pair)))
        });
        Ok(Self {
            progressions,
            comps,
            extent,
            raises,
            count,
        })
    }

    /// The number of packets [`PacketOrder::list`] gives.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The packets of a tile whose top-left corner on the reference grid is
    /// (`tile_x0`, `tile_y0`), in order. The list, and for a position-led
    /// volume a key for each precinct it gives packets of, are charged to
    /// `budget` before they are allocated.
    ///
    /// # Errors
    /// `LimitExceeded` when `budget` cannot take them.
    pub fn list(
        mut self,
        tile_x0: u32,
        tile_y0: u32,
        budget: &mut Budget,
    ) -> Result<Vec<PacketIndex>> {
        budget.charge::<PacketIndex>(self.count)?;
        let mut packets = Vec::with_capacity(self.count as usize);
        let mut keyed: Vec<PrecinctKey> = Vec::new();
        for raises in self.raises.chunk_by_mut(|a, b| a.volume == b.volume) {
            let volume = &self.progressions[raises[0].volume as usize];
            let layer_end = self.extent.layer_end(volume);
            match volume.order {
                ProgOrder::Lrcp => {
                    list_layer_led(self.comps, raises, layer_end, &mut packets, budget)
                }
                ProgOrder::Rlcp => {
                    for level in raises.chunk_by_mut(|a, b| a.pair.res == b.pair.res) {
                        list_layer_led(self.comps, level, layer_end, &mut packets, budget);
                    }
                }
                order => {
                    let tile = (tile_x0, tile_y0);
                    key_precincts(order, self.comps, raises, tile, &mut keyed, budget)?;
                    sort_counted(&mut keyed, |&(key, ..)| key, budget);
                    for &(_, res, comp, precinct, from) in &keyed {
                        packets.extend((from..layer_end).map(|layer| PacketIndex {
                            layer,
                            res,
                            comp,
                            precinct,
                        }));
                    }
                }
            }
        }
        budget.count_work(packets.len() as u64);
        Ok(packets)
    }
}

fn list_layer_led(
    comps: &[PiComponent],
    raises: &mut [Raise],
    layer_end: u32,
    packets: &mut Vec<PacketIndex>,
    budget: &mut Budget,
) {
    sort_counted(raises, |raise| (raise.from, raise.pair), budget);
    let mut begun = 0;
    for layer in raises[0].from..layer_end {
        let beginning = raises[begun..]
            .iter()
            .take_while(|raise| raise.from == layer)
            .count();
        if beginning > 0 {
            begun += beginning;
            sort_counted(&mut raises[..begun], |raise| raise.pair, budget);
        }
        budget.count_work(begun as u64);
        for &Raise { pair, .. } in &raises[..begun] {
            let Pair { res, comp } = pair;
            packets.extend((0..precincts(comps, pair)).map(|precinct| PacketIndex {
                layer,
                res,
                comp,
                precinct: precinct as u32,
            }));
        }
    }
}

fn key_precincts(
    order: ProgOrder,
    comps: &[PiComponent],
    raises: &[Raise],
    (tile_x0, tile_y0): (u32, u32),
    keyed: &mut Vec<PrecinctKey>,
    budget: &mut Budget,
) -> Result<()> {
    keyed.clear();
    let count = raises
        .iter()
        .map(|raise| precincts(comps, raise.pair))
        .fold(0, u64::saturating_add);
    budget.count_work(raises.len() as u64);
    grow(keyed, count as usize, budget)?;
    for &Raise { pair, from, .. } in raises {
        let Pair { res, comp } = pair;
        let c = &comps[comp as usize];
        let r = &c.resolutions[res as usize];
        let level = c.resolutions.len() as u32 - 1 - res;
        for py in 0..r.precincts_down {
            let y = start_on_grid(r.y0, r.ppy, c.dy, level, tile_y0, py);
            for px in 0..r.precincts_across {
                let x = start_on_grid(r.x0, r.ppx, c.dx, level, tile_x0, px);
                let (c64, r64) = (u64::from(comp), u64::from(res));
                let key = match order {
                    ProgOrder::Rpcl => (r64, y, x, c64),
                    ProgOrder::Pcrl => (y, x, c64, r64),
                    _ => (c64, y, x, r64),
                };
                keyed.push((key, res, comp, px + py * r.precincts_across, from));
            }
        }
    }
    Ok(())
}

fn sort_counted<T, K: Ord>(items: &mut [T], key: impl FnMut(&T) -> K, budget: &mut Budget) {
    let rounds = items.len().checked_ilog2().map_or(0, |log| log + 1);
    budget.count_work(items.len() as u64 * u64::from(rounds));
    items.sort_unstable_by_key(key);
}

fn precincts(comps: &[PiComponent], Pair { res, comp }: Pair) -> u64 {
    comps[comp as usize]
        .resolutions
        .get(res as usize)
        .map_or(0, |r| {
            u64::from(r.precincts_across) * u64::from(r.precincts_down)
        })
}

struct Extent {
    num_layers: u32,
    num_res: u32,
    num_comps: u32,
}

impl Extent {
    fn of(num_layers: u32, comps: &[PiComponent]) -> Self {
        Self {
            num_layers,
            num_res: comps
                .iter()
                .map(|c| c.resolutions.len() as u32)
                .max()
                .unwrap_or(0),
            num_comps: comps.len() as u32,
        }
    }

    fn layer_end(&self, volume: &Progression) -> u32 {
        volume.layer_end.min(self.num_layers)
    }

    fn pairs(&self) -> impl Iterator<Item = Pair> + '_ {
        (0..self.num_res).flat_map(|res| (0..self.num_comps).map(move |comp| Pair { res, comp }))
    }

    fn num_pairs(&self) -> usize {
        self.num_res as usize * self.num_comps as usize
    }

    fn index(&self, pair: Pair) -> usize {
        pair.res as usize * self.num_comps as usize + pair.comp as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pair {
    res: u32,
    comp: u32,
}

#[derive(Clone, Copy)]
struct Raise {
    volume: u32,
    pair: Pair,
    from: u32,
}

fn pairs_with_precincts(
    comps: &[PiComponent],
    extent: &Extent,
    budget: &mut Budget,
) -> Result<Vec<Pair>> {
    let with_precincts = || extent.pairs().filter(|pair| precincts(comps, *pair) > 0);
    budget.count_work(2 * extent.num_pairs() as u64);
    collect_charged(with_precincts, budget)
}

fn collect_charged<T, I: Iterator<Item = T>>(
    items: impl Fn() -> I,
    budget: &mut Budget,
) -> Result<Vec<T>> {
    let count = items().count();
    budget.charge::<T>(count as u64)?;
    let mut collected = Vec::with_capacity(count);
    collected.extend(items());
    Ok(collected)
}

fn find_raises(
    pairs: &[Pair],
    progressions: &[Progression],
    extent: &Extent,
    raises: &mut Vec<Raise>,
    budget: &mut Budget,
) -> Result<()> {
    if pairs.is_empty() {
        return Ok(());
    }
    let nodes = 2 * pairs.len() - 1;
    budget.charge::<u32>(nodes as u64)?;
    budget.count_work(nodes as u64);
    grow(raises, pairs.len(), budget)?;
    let mut tree = NextLayers {
        pairs,
        least: vec![0; nodes],
        raises,
        budget,
    };
    for (volume, index) in progressions.iter().zip(0..) {
        let layer_end = extent.layer_end(volume);
        let bounds = Progression {
            layer_end,
            ..*volume
        };
        tree.raise(0, 0..pairs.len(), index, &bounds)?;
    }
    Ok(())
}

struct NextLayers<'t> {
    pairs: &'t [Pair],
    least: Vec<u32>,
    raises: &'t mut Vec<Raise>,
    budget: &'t mut Budget,
}

impl NextLayers<'_> {
    fn raise(
        &mut self,
        node: usize,
        span: Range<usize>,
        volume: u32,
        bounds: &Progression,
    ) -> Result<()> {
        self.budget.count_work(1);
        let from = self.least[node];
        let first = self.pairs[span.start];
        if from >= bounds.layer_end || bounds.miss(first, self.pairs[span.end - 1]) {
            return Ok(());
        }
        if span.len() == 1 {
            grow(self.raises, 1, self.budget)?;
            self.raises.push(Raise {
                volume,
                pair: first,
                from,
            });
            self.least[node] = bounds.layer_end;
            return Ok(());
        }
        let middle = span.start + span.len() / 2;
        let left = node + 1;
        let right = node + 2 * (middle - span.start);
        self.raise(left, span.start..middle, volume, bounds)?;
        self.raise(right, middle..span.end, volume, bounds)?;
        self.least[node] = self.least[left].min(self.least[right]);
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct SharedRaises {
    raises: Vec<Raise>,
    found: Vec<Option<Range<usize>>>,
}

impl SharedRaises {
    fn raises_of(
        &mut self,
        pairs: &[Pair],
        progressions: &[Progression],
        extent: &Extent,
        budget: &mut Budget,
    ) -> Result<Vec<Raise>> {
        if self.found.is_empty() {
            budget.charge::<Option<Range<usize>>>(extent.num_pairs() as u64)?;
            budget.count_work(extent.num_pairs() as u64);
            self.found = vec![None; extent.num_pairs()];
        }
        self.find_missing(pairs, progressions, extent, budget)?;

        let found = || {
            pairs
                .iter()
                .filter_map(|&pair| self.found[extent.index(pair)].clone())
                .flat_map(|range| &self.raises[range])
                .copied()
        };
        let mut raises = collect_charged(found, budget)?;
        budget.count_work(2 * pairs.len() as u64);
        sort_counted(&mut raises, |raise| (raise.volume, raise.pair), budget);
        Ok(raises)
    }

    fn find_missing(
        &mut self,
        pairs: &[Pair],
        progressions: &[Progression],
        extent: &Extent,
        budget: &mut Budget,
    ) -> Result<()> {
        budget.count_work(2 * pairs.len() as u64);
        let missing = || {
            pairs
                .iter()
                .copied()
                .filter(|&pair| self.found[extent.index(pair)].is_none())
        };
        let missing = collect_charged(missing, budget)?;
        let mut start = self.raises.len();
        find_raises(&missing, progressions, extent, &mut self.raises, budget)?;
        let raises = &mut self.raises[start..];
        budget.count_work(raises.len() as u64);
        sort_counted(raises, |raise| (raise.pair, raise.volume), budget);
        for pair in missing {
            let raised = self.raises[start..]
                .iter()
                .take_while(|raise| raise.pair == pair)
                .count();
            self.found[extent.index(pair)] = Some(start..start + raised);
            start += raised;
        }
        Ok(())
    }
}

fn start_on_grid(origin: u32, pp: u32, d: u32, level: u32, tile_origin: u32, index: u32) -> u64 {
    let first = origin >> pp;
    if index == 0 && u64::from(origin) % (1u64 << pp) != 0 {
        return u64::from(tile_origin);
    }
    let start = (((u128::from(first) + u128::from(index)) << pp) * u128::from(d)) << level;
    start.min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDERS: [ProgOrder; 5] = [
        ProgOrder::Lrcp,
        ProgOrder::Rlcp,
        ProgOrder::Rpcl,
        ProgOrder::Pcrl,
        ProgOrder::Cprl,
    ];

    fn random(seed: &mut u64, end: u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        ((*seed >> 32) % u64::from(end)) as u32
    }

    #[test]
    fn tiles_that_share_their_raises_give_the_packets_each_gives_alone() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        let mut found_later = 0;
        for case in 0..2000 {
            let levels: Vec<u32> = (0..1 + random(&mut seed, 4))
                .map(|_| 1 + random(&mut seed, 3))
                .collect();
            let layers = 1 + random(&mut seed, 5);
            let progressions: Vec<Progression> = (0..1 + random(&mut seed, 6))
                .map(|_| Progression {
                    order: ORDERS[random(&mut seed, 5) as usize],
                    layer_end: random(&mut seed, layers + 4),
                    res_start: random(&mut seed, 2),
                    res_end: random(&mut seed, 4),
                    comp_start: random(&mut seed, 3),
                    comp_end: random(&mut seed, 6),
                })
                .collect();
            let mut shared = SharedRaises::default();
            for tile in 0..4 {
                let comps: Vec<PiComponent> = levels
                    .iter()
                    .map(|&levels| PiComponent {
                        dx: 1,
                        dy: 1,
                        resolutions: (0..levels)
                            .map(|_| PiResolution {
                                x0: 0,
                                y0: 0,
                                ppx: 1,
                                ppy: 1,
                                precincts_across: random(&mut seed, 3),
                                precincts_down: random(&mut seed, 2),
                            })
                            .collect(),
                    })
                    .collect();
                let mut budget = Budget::new(u64::MAX);
                let kept = shared.raises.len();
                let sharing = PacketOrder::sharing(
                    Some(&mut shared),
                    &progressions,
                    layers,
                    &comps,
                    &mut budget,
                )
                .unwrap();
                found_later += usize::from(tile > 0 && shared.raises.len() > kept);
                let alone = PacketOrder::new(&progressions, layers, &comps, &mut budget).unwrap();
                assert_eq!(sharing.count(), alone.count(), "case {case}, tile {tile}");
                assert_eq!(
                    sharing.list(0, 0, &mut budget).unwrap(),
                    alone.list(0, 0, &mut budget).unwrap(),
                    "case {case}, tile {tile}: {progressions:?} over {comps:?}"
                );
            }
        }
        assert!(found_later > 100, "{found_later} tiles added raises");
    }
}
