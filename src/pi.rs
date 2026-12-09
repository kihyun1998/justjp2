//! Packet order: the sequence of (layer, resolution, component, precinct) in
//! which the packets of a tile appear, for the five progression orders of
//! ITU-T T.800 B.12.1.

use crate::budget::Budget;
use crate::error::Result;
use crate::types::ProgOrder;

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
}

type PrecinctKey = ((u64, u64, u64, u64), u32, u32, u32);

/// The packets of a tile with `num_layers` layers, in the progression order
/// volumes `progressions` one after another (T.800 B.12.1, B.12.2), counted
/// when it is made and listed by [`PacketOrder::list`]. Within a volume a
/// resolution and component start at the first layer no earlier volume
/// included, so no packet appears twice; a packet outside every volume does
/// not appear. A resolution with no precincts has no packets.
pub struct PacketOrder<'a> {
    progressions: &'a [Progression],
    comps: &'a [PiComponent],
    num_layers: u32,
    max_res: u32,
    next: NextLayers,
    count: u64,
}

impl<'a> PacketOrder<'a> {
    /// Count the packets of `progressions` over `comps`, without listing
    /// them. The next layer it keeps per resolution of each component, for
    /// the count and again for the list, is charged to `budget` once.
    ///
    /// # Errors
    /// `LimitExceeded` when `budget` cannot take that state.
    pub fn new(
        progressions: &'a [Progression],
        num_layers: u32,
        comps: &'a [PiComponent],
        budget: &mut Budget,
    ) -> Result<Self> {
        let max_res = comps
            .iter()
            .map(|c| c.resolutions.len() as u32)
            .max()
            .unwrap_or(0);
        let mut order = Self {
            progressions,
            comps,
            num_layers,
            max_res,
            next: NextLayers::charged(comps, budget)?,
            count: 0,
        };
        order.count = order.count_packets();
        Ok(order)
    }

    /// The number of packets [`PacketOrder::list`] gives.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The packets of a tile whose top-left corner on the reference grid is
    /// (`tile_x0`, `tile_y0`), in order. The list, and for a position-led
    /// order a key for each precinct, are charged to `budget` before they
    /// are allocated.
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
        if self.progressions.iter().any(|p| is_position_led(p.order)) {
            let total = precinct_total(self.comps);
            budget.charge::<PrecinctKey>(total)?;
            keyed.reserve_exact(total as usize);
        }
        for volume in self.progressions {
            let bounds = self.bounds(volume);
            match volume.order {
                ProgOrder::Lrcp | ProgOrder::Rlcp => {
                    self.list_layer_led(volume.order == ProgOrder::Lrcp, &bounds, &mut packets)
                }
                order => self.list_position_led(
                    order,
                    &bounds,
                    (tile_x0, tile_y0),
                    &mut keyed,
                    &mut packets,
                ),
            }
            self.next.advance(&bounds);
        }
        Ok(packets)
    }

    fn bounds(&self, volume: &Progression) -> Bounds {
        let res_end = volume.res_end.min(self.max_res);
        let comp_end = volume.comp_end.min(self.comps.len() as u32);
        Bounds {
            layer_end: volume.layer_end.min(self.num_layers),
            res: volume.res_start.min(res_end)..res_end,
            comp: volume.comp_start.min(comp_end)..comp_end,
        }
    }

    fn count_packets(&mut self) -> u64 {
        let mut count = 0u64;
        for volume in self.progressions {
            let bounds = self.bounds(volume);
            for comp in bounds.comp.clone() {
                for res in bounds.res.clone() {
                    if let Some(n) = self.next.get(comp, res) {
                        let layers = bounds.layer_end.saturating_sub(n);
                        count = count.saturating_add(
                            u64::from(layers).saturating_mul(precincts(self.comps, comp, res)),
                        );
                    }
                }
            }
            self.next.advance(&bounds);
        }
        self.next.reset();
        count
    }

    fn list_layer_led(&self, lrcp: bool, bounds: &Bounds, packets: &mut Vec<PacketIndex>) {
        let (outer, inner) = if lrcp {
            (0..bounds.layer_end, bounds.res.clone())
        } else {
            (bounds.res.clone(), 0..bounds.layer_end)
        };
        for o in outer {
            for i in inner.clone() {
                let (layer, res) = if lrcp { (o, i) } else { (i, o) };
                for comp in bounds.comp.clone() {
                    if self.next.get(comp, res).is_some_and(|n| layer >= n) {
                        for precinct in 0..precincts(self.comps, comp, res) {
                            packets.push(PacketIndex {
                                layer,
                                res,
                                comp,
                                precinct: precinct as u32,
                            });
                        }
                    }
                }
            }
        }
    }

    fn list_position_led(
        &self,
        order: ProgOrder,
        bounds: &Bounds,
        (tile_x0, tile_y0): (u32, u32),
        keyed: &mut Vec<PrecinctKey>,
        packets: &mut Vec<PacketIndex>,
    ) {
        keyed.clear();
        for comp in bounds.comp.clone() {
            let c = &self.comps[comp as usize];
            let levels = (c.resolutions.len() as u32).saturating_sub(1);
            for res in bounds.res.clone() {
                let Some(r) = c.resolutions.get(res as usize) else {
                    break;
                };
                if self
                    .next
                    .get(comp, res)
                    .is_some_and(|n| n >= bounds.layer_end)
                {
                    continue;
                }
                let level = levels - res;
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
                        keyed.push((key, res, comp, px + py * r.precincts_across));
                    }
                }
            }
        }
        keyed.sort_unstable_by_key(|&(key, ..)| key);
        for &(_, res, comp, precinct) in keyed.iter() {
            let first = self.next.get(comp, res).unwrap_or(0);
            for layer in first..bounds.layer_end {
                packets.push(PacketIndex {
                    layer,
                    res,
                    comp,
                    precinct,
                });
            }
        }
    }
}

fn is_position_led(order: ProgOrder) -> bool {
    matches!(order, ProgOrder::Rpcl | ProgOrder::Pcrl | ProgOrder::Cprl)
}

fn precinct_total(comps: &[PiComponent]) -> u64 {
    comps
        .iter()
        .flat_map(|c| &c.resolutions)
        .map(|r| u64::from(r.precincts_across) * u64::from(r.precincts_down))
        .fold(0, u64::saturating_add)
}

fn precincts(comps: &[PiComponent], comp: u32, res: u32) -> u64 {
    comps[comp as usize]
        .resolutions
        .get(res as usize)
        .map_or(0, |r| {
            u64::from(r.precincts_across) * u64::from(r.precincts_down)
        })
}

struct Bounds {
    layer_end: u32,
    res: std::ops::Range<u32>,
    comp: std::ops::Range<u32>,
}

struct NextLayers(Vec<Vec<u32>>);

impl NextLayers {
    fn charged(comps: &[PiComponent], budget: &mut Budget) -> Result<Self> {
        budget.charge::<Vec<u32>>(comps.len() as u64)?;
        budget.charge::<u32>(comps.iter().map(|c| c.resolutions.len() as u64).sum())?;
        Ok(Self(
            comps.iter().map(|c| vec![0; c.resolutions.len()]).collect(),
        ))
    }

    fn reset(&mut self) {
        for levels in &mut self.0 {
            levels.fill(0);
        }
    }

    fn get(&self, comp: u32, res: u32) -> Option<u32> {
        self.0[comp as usize].get(res as usize).copied()
    }

    fn advance(&mut self, bounds: &Bounds) {
        for comp in bounds.comp.clone() {
            let levels = &mut self.0[comp as usize];
            for res in bounds.res.clone() {
                if let Some(n) = levels.get_mut(res as usize) {
                    *n = (*n).max(bounds.layer_end);
                }
            }
        }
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
