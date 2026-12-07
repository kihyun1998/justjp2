use justjp2::budget::Budget;
use justjp2::pi::{packet_order, PacketIndex, PiComponent, PiResolution};
use justjp2::types::ProgOrder;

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
    packet_order(order, layers, x0, 0, comps, &mut Budget::new(u64::MAX))
        .unwrap()
        .into_iter()
        .map(|p: PacketIndex| (p.layer, p.res, p.comp, p.precinct))
        .collect()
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
