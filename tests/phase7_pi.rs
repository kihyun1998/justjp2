use justjp2::budget::Budget;
use justjp2::pi::{PacketIndex, PacketOrder, PiComponent, PiResolution, Progression};
use justjp2::tcd::{precinct_count, resolution_rect, Rect};
use justjp2::types::ProgOrder;
use std::collections::HashSet;

fn res(x0: u32, y0: u32, pp: u32, across: u32, down: u32) -> PiResolution {
    PiResolution {
        x0,
        y0,
        ppx: pp,
        ppy: pp,
        precincts_across: across,
        precincts_down: down,
    }
}

fn two_components() -> Vec<PiComponent> {
    vec![
        PiComponent {
            dx: 1,
            dy: 1,
            resolutions: vec![res(0, 0, 1, 2, 2), res(0, 0, 3, 1, 1)],
        },
        PiComponent {
            dx: 1,
            dy: 1,
            resolutions: vec![res(0, 0, 2, 1, 1), res(0, 0, 2, 2, 2)],
        },
    ]
}

fn order(
    order: ProgOrder,
    layers: u32,
    comps: &[PiComponent],
    x0: u32,
) -> Vec<(u32, u32, u32, u32)> {
    volumes(&[Progression::whole(order)], layers, comps, x0)
}

fn volumes(
    progressions: &[Progression],
    layers: u32,
    comps: &[PiComponent],
    x0: u32,
) -> Vec<(u32, u32, u32, u32)> {
    let mut budget = Budget::new(u64::MAX);
    let order = PacketOrder::new(progressions, layers, comps, &mut budget).unwrap();
    let count = order.count();
    let packets: Vec<_> = order
        .list(x0, 0, &mut budget)
        .unwrap()
        .into_iter()
        .map(|p: PacketIndex| (p.layer, p.res, p.comp, p.precinct))
        .collect();
    assert_eq!(count, packets.len() as u64);
    packets
}

fn volume(
    order: ProgOrder,
    layer_end: u32,
    res: std::ops::Range<u32>,
    comp: std::ops::Range<u32>,
) -> Progression {
    Progression {
        order,
        layer_end,
        res_start: res.start,
        res_end: res.end,
        comp_start: comp.start,
        comp_end: comp.end,
    }
}

#[test]
fn lrcp_nests_layer_resolution_component_precinct() {
    assert_eq!(
        order(ProgOrder::Lrcp, 2, &two_components(), 0),
        [
            (0, 0, 0, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (0, 0, 1, 0),
            (0, 1, 0, 0),
            (0, 1, 1, 0),
            (0, 1, 1, 1),
            (0, 1, 1, 2),
            (0, 1, 1, 3),
            (1, 0, 0, 0),
            (1, 0, 0, 1),
            (1, 0, 0, 2),
            (1, 0, 0, 3),
            (1, 0, 1, 0),
            (1, 1, 0, 0),
            (1, 1, 1, 0),
            (1, 1, 1, 1),
            (1, 1, 1, 2),
            (1, 1, 1, 3),
        ]
    );
}

#[test]
fn rlcp_nests_resolution_layer_component_precinct() {
    assert_eq!(
        order(ProgOrder::Rlcp, 2, &two_components(), 0),
        [
            (0, 0, 0, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (0, 0, 1, 0),
            (1, 0, 0, 0),
            (1, 0, 0, 1),
            (1, 0, 0, 2),
            (1, 0, 0, 3),
            (1, 0, 1, 0),
            (0, 1, 0, 0),
            (0, 1, 1, 0),
            (0, 1, 1, 1),
            (0, 1, 1, 2),
            (0, 1, 1, 3),
            (1, 1, 0, 0),
            (1, 1, 1, 0),
            (1, 1, 1, 1),
            (1, 1, 1, 2),
            (1, 1, 1, 3),
        ]
    );
}

#[test]
fn rpcl_visits_positions_within_each_resolution() {
    assert_eq!(
        order(ProgOrder::Rpcl, 1, &two_components(), 0),
        [
            (0, 0, 0, 0),
            (0, 0, 1, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (0, 1, 0, 0),
            (0, 1, 1, 0),
            (0, 1, 1, 1),
            (0, 1, 1, 2),
            (0, 1, 1, 3),
        ]
    );
}

#[test]
fn pcrl_visits_resolutions_at_each_position() {
    assert_eq!(
        order(ProgOrder::Pcrl, 1, &two_components(), 0),
        [
            (0, 0, 0, 0),
            (0, 1, 0, 0),
            (0, 0, 1, 0),
            (0, 1, 1, 0),
            (0, 0, 0, 1),
            (0, 1, 1, 1),
            (0, 0, 0, 2),
            (0, 1, 1, 2),
            (0, 0, 0, 3),
            (0, 1, 1, 3),
        ]
    );
}

#[test]
fn cprl_visits_positions_within_each_component() {
    assert_eq!(
        order(ProgOrder::Cprl, 1, &two_components(), 0),
        [
            (0, 0, 0, 0),
            (0, 1, 0, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (0, 0, 1, 0),
            (0, 1, 1, 0),
            (0, 1, 1, 1),
            (0, 1, 1, 2),
            (0, 1, 1, 3),
        ]
    );
}

#[test]
fn position_orders_put_layers_innermost() {
    let packets = order(ProgOrder::Pcrl, 3, &two_components(), 0);
    assert_eq!(
        &packets[..4],
        [(0, 0, 0, 0), (1, 0, 0, 0), (2, 0, 0, 0), (0, 1, 0, 0)]
    );
    assert_eq!(packets.len(), 30);
}

#[test]
fn a_precinct_cut_by_the_tile_edge_starts_at_the_edge() {
    let comps = vec![
        PiComponent {
            dx: 1,
            dy: 1,
            resolutions: vec![res(3, 0, 0, 5, 1)],
        },
        PiComponent {
            dx: 1,
            dy: 1,
            resolutions: vec![res(3, 0, 2, 2, 1)],
        },
    ];
    assert_eq!(
        order(ProgOrder::Pcrl, 1, &comps, 3),
        [
            (0, 0, 0, 0),
            (0, 0, 1, 0),
            (0, 0, 0, 1),
            (0, 0, 1, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (0, 0, 0, 4),
        ]
    );
}

#[test]
fn a_resolution_without_precincts_has_no_packets() {
    let comps = vec![PiComponent {
        dx: 1,
        dy: 1,
        resolutions: vec![res(0, 0, 15, 0, 0), res(0, 0, 15, 1, 1)],
    }];
    for o in [
        ProgOrder::Lrcp,
        ProgOrder::Rlcp,
        ProgOrder::Rpcl,
        ProgOrder::Pcrl,
        ProgOrder::Cprl,
    ] {
        assert_eq!(
            order(o, 2, &comps, 0),
            [(0, 1, 0, 0), (1, 1, 0, 0)],
            "{o:?}"
        );
    }
}

#[test]
fn a_second_volume_skips_the_packets_the_first_included() {
    assert_eq!(
        volumes(
            &[
                volume(ProgOrder::Rlcp, 2, 0..1, 0..2),
                volume(ProgOrder::Lrcp, 2, 0..2, 0..2),
            ],
            2,
            &two_components(),
            0,
        ),
        [
            (0, 0, 0, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (0, 0, 1, 0),
            (1, 0, 0, 0),
            (1, 0, 0, 1),
            (1, 0, 0, 2),
            (1, 0, 0, 3),
            (1, 0, 1, 0),
            (0, 1, 0, 0),
            (0, 1, 1, 0),
            (0, 1, 1, 1),
            (0, 1, 1, 2),
            (0, 1, 1, 3),
            (1, 1, 0, 0),
            (1, 1, 1, 0),
            (1, 1, 1, 1),
            (1, 1, 1, 2),
            (1, 1, 1, 3),
        ]
    );
}

#[test]
fn a_position_led_volume_is_bounded_by_its_components() {
    assert_eq!(
        volumes(
            &[
                volume(ProgOrder::Cprl, 1, 0..2, 1..2),
                volume(ProgOrder::Pcrl, 1, 0..2, 0..2),
            ],
            1,
            &two_components(),
            0,
        ),
        [
            (0, 0, 1, 0),
            (0, 1, 1, 0),
            (0, 1, 1, 1),
            (0, 1, 1, 2),
            (0, 1, 1, 3),
            (0, 0, 0, 0),
            (0, 1, 0, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
        ]
    );
}

#[test]
fn a_position_led_volume_starts_each_precinct_at_its_next_layer() {
    assert_eq!(
        volumes(
            &[
                volume(ProgOrder::Lrcp, 1, 0..1, 0..1),
                volume(ProgOrder::Rpcl, 3, 0..1, 0..2),
            ],
            3,
            &two_components(),
            0,
        ),
        [
            (0, 0, 0, 0),
            (0, 0, 0, 1),
            (0, 0, 0, 2),
            (0, 0, 0, 3),
            (1, 0, 0, 0),
            (2, 0, 0, 0),
            (0, 0, 1, 0),
            (1, 0, 1, 0),
            (2, 0, 1, 0),
            (1, 0, 0, 1),
            (2, 0, 0, 1),
            (1, 0, 0, 2),
            (2, 0, 0, 2),
            (1, 0, 0, 3),
            (2, 0, 0, 3),
        ]
    );
}

#[test]
fn volume_bounds_past_the_tile_are_cut_to_it_and_packets_outside_every_volume_are_absent() {
    let comps = two_components();
    assert_eq!(
        volumes(
            &[volume(ProgOrder::Lrcp, 65_535, 0..33, 0..256)],
            2,
            &comps,
            0
        ),
        order(ProgOrder::Lrcp, 2, &comps, 0)
    );
    assert_eq!(
        volumes(&[volume(ProgOrder::Lrcp, 1, 1..33, 1..256)], 2, &comps, 0),
        [(0, 1, 1, 0), (0, 1, 1, 1), (0, 1, 1, 2), (0, 1, 1, 3)]
    );
}

#[test]
fn a_volume_of_packets_already_included_adds_none() {
    let comps = two_components();
    assert_eq!(
        volumes(
            &[
                volume(ProgOrder::Lrcp, 2, 0..2, 0..2),
                volume(ProgOrder::Cprl, 2, 0..2, 0..2),
                volume(ProgOrder::Rlcp, 1, 0..1, 0..1),
                volume(ProgOrder::Lrcp, 2, 0..2, 0..2),
            ],
            2,
            &comps,
            0,
        ),
        order(ProgOrder::Lrcp, 2, &comps, 0)
    );
}

struct Random(u64);

impl Random {
    fn below(&mut self, end: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % u64::from(end)) as u32
    }

    fn component(&mut self, tile: Rect) -> PiComponent {
        let (dx, dy) = (1 << self.below(3), 1 << self.below(3));
        let on_grid = Rect {
            x0: tile.x0.div_ceil(dx),
            y0: tile.y0.div_ceil(dy),
            x1: tile.x1.div_ceil(dx),
            y1: tile.y1.div_ceil(dy),
        };
        let num_decomp = self.below(4);
        let resolutions = (0..=num_decomp)
            .map(|r| {
                let rect = resolution_rect(on_grid, num_decomp, r);
                let (ppx, ppy) = (self.below(4), self.below(4));
                let (precincts_across, precincts_down) = precinct_count(rect, ppx, ppy);
                PiResolution {
                    x0: rect.x0,
                    y0: rect.y0,
                    ppx,
                    ppy,
                    precincts_across,
                    precincts_down,
                }
            })
            .collect();
        PiComponent {
            dx,
            dy,
            resolutions,
        }
    }

    fn volume(&mut self, layers: u32) -> Progression {
        let order = [
            ProgOrder::Lrcp,
            ProgOrder::Rlcp,
            ProgOrder::Rpcl,
            ProgOrder::Pcrl,
            ProgOrder::Cprl,
        ][self.below(5) as usize];
        let (res_start, comp_start) = (self.below(3), self.below(3));
        Progression {
            order,
            layer_end: self.below(layers + 4),
            res_start,
            res_end: res_start + self.below(5),
            comp_start,
            comp_end: comp_start + self.below(5),
        }
    }
}

fn precinct_at_by_b_20(comp: &PiComponent, res: u32, tile: Rect, x: u32, y: u32) -> Option<u32> {
    let r = comp.resolutions.get(res as usize)?;
    if r.precincts_across * r.precincts_down == 0 {
        return None;
    }
    let level = comp.resolutions.len() as u32 - 1 - res;
    let starts = |at: u32, d: u32, pp: u32, edge: u32, origin: u32| {
        at % (d << (pp + level)) == 0
            || (at == edge && (origin << level) % (1 << (pp + level)) != 0)
    };
    if !starts(y, comp.dy, r.ppy, tile.y0, r.y0) || !starts(x, comp.dx, r.ppx, tile.x0, r.x0) {
        return None;
    }
    let across = (x.div_ceil(comp.dx << level) >> r.ppx) - (r.x0 >> r.ppx);
    let down = (y.div_ceil(comp.dy << level) >> r.ppy) - (r.y0 >> r.ppy);
    Some(across + r.precincts_across * down)
}

fn walked_by_b_12_1(
    volumes: &[Progression],
    layers: u32,
    comps: &[PiComponent],
    tile: Rect,
) -> Vec<(u32, u32, u32, u32)> {
    let mut given = HashSet::new();
    let mut packets = Vec::new();
    let mut give = |packet| {
        if given.insert(packet) {
            packets.push(packet);
        }
    };
    let points: Vec<(u32, u32)> = (tile.y0..tile.y1)
        .flat_map(|y| (tile.x0..tile.x1).map(move |x| (x, y)))
        .collect();
    let precincts = |c: u32, r: u32| {
        comps[c as usize]
            .resolutions
            .get(r as usize)
            .map_or(0, |r| r.precincts_across * r.precincts_down)
    };
    for v in volumes {
        let layer_range = || 0..v.layer_end.min(layers);
        let res_range = || v.res_start..v.res_end.min(33);
        let comp_range = || v.comp_start..v.comp_end.min(comps.len() as u32);
        let at = |c: u32, r: u32, (x, y)| precinct_at_by_b_20(&comps[c as usize], r, tile, x, y);
        match v.order {
            ProgOrder::Lrcp => {
                for l in layer_range() {
                    for r in res_range() {
                        for c in comp_range() {
                            (0..precincts(c, r)).for_each(|k| give((l, r, c, k)));
                        }
                    }
                }
            }
            ProgOrder::Rlcp => {
                for r in res_range() {
                    for l in layer_range() {
                        for c in comp_range() {
                            (0..precincts(c, r)).for_each(|k| give((l, r, c, k)));
                        }
                    }
                }
            }
            ProgOrder::Rpcl => {
                for r in res_range() {
                    for &point in &points {
                        for c in comp_range() {
                            if let Some(k) = at(c, r, point) {
                                layer_range().for_each(|l| give((l, r, c, k)));
                            }
                        }
                    }
                }
            }
            ProgOrder::Pcrl => {
                for &point in &points {
                    for c in comp_range() {
                        for r in res_range() {
                            if let Some(k) = at(c, r, point) {
                                layer_range().for_each(|l| give((l, r, c, k)));
                            }
                        }
                    }
                }
            }
            ProgOrder::Cprl => {
                for c in comp_range() {
                    for &point in &points {
                        for r in res_range() {
                            if let Some(k) = at(c, r, point) {
                                layer_range().for_each(|l| give((l, r, c, k)));
                            }
                        }
                    }
                }
            }
        }
    }
    packets
}

#[test]
fn random_volumes_give_the_packets_the_loops_of_b_12_1_give() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut packets_given = [0usize; 5];
    for case in 0..5000 {
        let (x0, y0) = (random.below(20), random.below(20));
        let tile = Rect {
            x0,
            y0,
            x1: x0 + 1 + random.below(12),
            y1: y0 + 1 + random.below(12),
        };
        let comps: Vec<_> = (0..1 + random.below(4))
            .map(|_| random.component(tile))
            .collect();
        let layers = 1 + random.below(4);
        let progressions: Vec<_> = (0..1 + random.below(6))
            .map(|_| random.volume(layers))
            .collect();
        let mut budget = Budget::new(u64::MAX);
        let order = PacketOrder::new(&progressions, layers, &comps, &mut budget).unwrap();
        let count = order.count();
        let found: Vec<_> = order
            .list(tile.x0, tile.y0, &mut budget)
            .unwrap()
            .into_iter()
            .map(|p| (p.layer, p.res, p.comp, p.precinct))
            .collect();
        let expected = walked_by_b_12_1(&progressions, layers, &comps, tile);
        assert_eq!(
            found, expected,
            "case {case}: {progressions:?} over {layers} layers of {comps:?} in {tile:?}"
        );
        assert_eq!(count, expected.len() as u64, "case {case}");
        packets_given[progressions[0].order as usize] +=
            walked_by_b_12_1(&progressions[..1], layers, &comps, tile).len();
    }
    assert!(
        packets_given.iter().all(|&n| n > 1000),
        "packets the first volumes gave, by order: {packets_given:?}"
    );
}
