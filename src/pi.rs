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

type PrecinctKey = ((u64, u64, u64, u64), u32, u32, u32);

/// The packets of a tile whose top-left corner on the reference grid is
/// (`tile_x0`, `tile_y0`), in progression order `order` with `num_layers`
/// layers (T.800 B.12.1). A resolution with no precincts has no packets.
/// The list, and for a position-led order a key for each precinct, are
/// charged to `budget` before they are allocated.
///
/// # Errors
/// `LimitExceeded` when `budget` cannot take them.
pub fn packet_order(
    order: ProgOrder,
    num_layers: u32,
    tile_x0: u32,
    tile_y0: u32,
    comps: &[PiComponent],
    budget: &mut Budget,
) -> Result<Vec<PacketIndex>> {
    let max_res = comps
        .iter()
        .map(|c| c.resolutions.len() as u32)
        .max()
        .unwrap_or(0);
    let precincts = |comp: u32, res: u32| -> u32 {
        comps[comp as usize]
            .resolutions
            .get(res as usize)
            .map_or(0, |r| r.precincts_across * r.precincts_down)
    };
    let total: u64 = comps
        .iter()
        .flat_map(|c| &c.resolutions)
        .map(|r| u64::from(r.precincts_across) * u64::from(r.precincts_down))
        .fold(0, u64::saturating_add);
    budget.charge::<PacketIndex>(total.saturating_mul(u64::from(num_layers)))?;
    let mut packets = Vec::with_capacity(total as usize * num_layers as usize);
    match order {
        ProgOrder::Lrcp | ProgOrder::Rlcp => {
            let lrcp = order == ProgOrder::Lrcp;
            let (outer_count, inner_count) = if lrcp {
                (num_layers, max_res)
            } else {
                (max_res, num_layers)
            };
            for outer in 0..outer_count {
                for inner in 0..inner_count {
                    let (layer, res) = if lrcp { (outer, inner) } else { (inner, outer) };
                    for comp in 0..comps.len() as u32 {
                        for precinct in 0..precincts(comp, res) {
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
        }
        ProgOrder::Rpcl | ProgOrder::Pcrl | ProgOrder::Cprl => {
            budget.charge::<PrecinctKey>(total)?;
            let mut keyed: Vec<PrecinctKey> = Vec::with_capacity(total as usize);
            for (comp, c) in comps.iter().enumerate() {
                let levels = (c.resolutions.len() as u32).saturating_sub(1);
                for (res, r) in c.resolutions.iter().enumerate() {
                    let level = levels - res as u32;
                    for py in 0..r.precincts_down {
                        let y = start_on_grid(r.y0, r.ppy, c.dy, level, tile_y0, py);
                        for px in 0..r.precincts_across {
                            let x = start_on_grid(r.x0, r.ppx, c.dx, level, tile_x0, px);
                            let (comp, res) = (comp as u64, res as u64);
                            let key = match order {
                                ProgOrder::Rpcl => (res, y, x, comp),
                                ProgOrder::Pcrl => (y, x, comp, res),
                                _ => (comp, y, x, res),
                            };
                            keyed.push((
                                key,
                                res as u32,
                                comp as u32,
                                px + py * r.precincts_across,
                            ));
                        }
                    }
                }
            }
            keyed.sort_unstable_by_key(|&(key, ..)| key);
            for (_, res, comp, precinct) in keyed {
                for layer in 0..num_layers {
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
    Ok(packets)
}

fn start_on_grid(origin: u32, pp: u32, d: u32, level: u32, tile_origin: u32, index: u32) -> u64 {
    let first = origin >> pp;
    if index == 0 && u64::from(origin) % (1u64 << pp) != 0 {
        return u64::from(tile_origin);
    }
    let start = (((u128::from(first) + u128::from(index)) << pp) * u128::from(d)) << level;
    start.min(u128::from(u64::MAX)) as u64
}
