mod common;

use common::fixture;
use justjp2::{ChannelType, ColorSpec, Component, Image};

const EXACT: i32 = 0;
const IRREVERSIBLE_BOUND: i32 = 1;
const IRREVERSIBLE_DIFFERING_SHARE: f64 = 0.01;

struct Pnm {
    width: u32,
    height: u32,
    channels: usize,
    samples: Vec<u8>,
}

fn read_pnm(name: &str) -> Pnm {
    let data = fixture(name);
    let mut pos = 0;
    let mut fields = Vec::new();
    while fields.len() < 4 {
        match data[pos] {
            b'#' => {
                while data[pos] != b'\n' {
                    pos += 1;
                }
            }
            c if c.is_ascii_whitespace() => pos += 1,
            _ => {
                let start = pos;
                while !data[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                fields.push(std::str::from_utf8(&data[start..pos]).unwrap().to_owned());
            }
        }
    }
    let channels = match fields[0].as_str() {
        "P5" => 1,
        "P6" => 3,
        other => panic!("{name}: unsupported PNM type {other}"),
    };
    assert_eq!(fields[3], "255", "{name}: only 8-bit PNM is read");
    let width: u32 = fields[1].parse().unwrap();
    let height: u32 = fields[2].parse().unwrap();
    let samples = data[pos + 1..].to_vec();
    assert_eq!(
        samples.len(),
        width as usize * height as usize * channels,
        "{name}: sample count does not match its header"
    );
    Pnm {
        width,
        height,
        channels,
        samples,
    }
}

fn image_from_pnm(pnm: &Pnm) -> Image {
    let components = (0..pnm.channels)
        .map(|c| Component {
            data: pnm
                .samples
                .iter()
                .skip(c)
                .step_by(pnm.channels)
                .map(|&s| i32::from(s))
                .collect(),
            x0: 0,
            y0: 0,
            width: pnm.width,
            height: pnm.height,
            precision: 8,
            signed: false,
            dx: 1,
            dy: 1,
            channel_type: ChannelType::Unspecified,
        })
        .collect();
    Image {
        x0: 0,
        y0: 0,
        width: pnm.width,
        height: pnm.height,
        components,
        color: None,
    }
}

fn assert_matches(label: &str, image: &Image, reference: &Pnm, bound: i32, differing_share: f64) {
    assert_eq!(
        (image.width, image.height, image.components.len()),
        (reference.width, reference.height, reference.channels),
        "{label}: width, height and component count"
    );
    for (c, comp) in image.components.iter().enumerate() {
        assert_eq!(
            (comp.width, comp.height, comp.precision, comp.signed),
            (reference.width, reference.height, 8, false),
            "{label}: component {c} width, height, precision and signedness"
        );
        assert_eq!(
            comp.data.len(),
            reference.width as usize * reference.height as usize,
            "{label}: component {c} sample count"
        );
        let width = reference.width as usize;
        let expected = |x: usize, y: usize| {
            i32::from(reference.samples[(y * width + x) * reference.channels + c])
        };
        assert_samples(label, c, comp, expected, bound, differing_share);
    }
}

fn assert_samples(
    label: &str,
    c: usize,
    comp: &Component,
    expected: impl Fn(usize, usize) -> i32,
    bound: i32,
    differing_share: f64,
) {
    let width = comp.width as usize;
    let mut outside = 0;
    let mut differing = 0;
    let mut worst = (0, 0, 0, 0, 0);
    for (i, &got) in comp.data.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        let want = expected(x, y);
        let diff = (got - want).abs();
        if diff > bound {
            outside += 1;
        }
        if diff > 0 {
            differing += 1;
        }
        if diff > worst.0 {
            worst = (diff, x, y, got, want);
        }
    }
    let (diff, x, y, got, want) = worst;
    assert!(
        outside == 0,
        "{label}: component {c} has {outside} samples off by more than {bound}; \
         the largest is {diff} at ({x}, {y}): decoded {got}, reference {want}"
    );
    assert!(
        differing as f64 <= differing_share * comp.data.len() as f64,
        "{label}: component {c} has {differing} of {} samples differing, \
         more than a share of {differing_share}",
        comp.data.len()
    );
}

fn assert_decodes_to(name: &str, reduce: u32, reference: &str, bound: i32, differing_share: f64) {
    let image = justjp2::decode_with_reduce(&fixture(name), reduce)
        .unwrap_or_else(|e| panic!("{name} at reduce {reduce}: decode failed: {e:?}"));
    let label = format!("{name} at reduce {reduce}");
    assert_matches(&label, &image, &read_pnm(reference), bound, differing_share);
}

fn assert_decodes_exactly(name: &str, reference: &str) {
    assert_decodes_to(name, 0, reference, EXACT, 0.0);
}

fn assert_decodes_within_the_bound(name: &str, reference: &str) {
    assert_decodes_to(
        name,
        0,
        reference,
        IRREVERSIBLE_BOUND,
        IRREVERSIBLE_DIFFERING_SHARE,
    );
}

#[test]
fn reversible_references_equal_their_sources() {
    for (reference, source) in [
        ("gray_lossless.pgm", "src_gray_29x23.pgm"),
        ("rgb_lossless.ppm", "src_rgb_29x23.ppm"),
        ("multi_tile.pgm", "src_gray_61x45.pgm"),
        ("multi_res.pgm", "src_gray_61x45.pgm"),
        ("gray_layers.pgm", "src_gray_61x45.pgm"),
        ("rgb_layers.ppm", "src_rgb_29x23.ppm"),
        ("rgb_rlcp.ppm", "src_rgb_29x23.ppm"),
        ("rgb_rpcl.ppm", "src_rgb_29x23.ppm"),
        ("rgb_pcrl.ppm", "src_rgb_29x23.ppm"),
        ("rgb_cprl.ppm", "src_rgb_29x23.ppm"),
        ("sop_eph.ppm", "src_rgb_29x23.ppm"),
        ("tile_parts.pgm", "src_gray_61x45.pgm"),
        ("tile_odd.pgm", "src_gray_61x45.pgm"),
        ("style_1.pgm", "src_gray_61x45.pgm"),
        ("style_2.pgm", "src_gray_61x45.pgm"),
        ("style_4.pgm", "src_gray_61x45.pgm"),
        ("style_8.pgm", "src_gray_61x45.pgm"),
        ("style_16.pgm", "src_gray_61x45.pgm"),
        ("style_32.pgm", "src_gray_61x45.pgm"),
        ("style_63.pgm", "src_gray_61x45.pgm"),
        ("poc_tiles.ppm", "src_rgb_29x23.ppm"),
        ("poc_main.ppm", "src_rgb_29x23.ppm"),
        ("poc_overlap.ppm", "src_rgb_29x23.ppm"),
    ] {
        let source_image = image_from_pnm(&read_pnm(source));
        assert_matches(reference, &source_image, &read_pnm(reference), EXACT, 0.0);
    }
}

#[test]
fn gray_lossless() {
    assert_decodes_exactly("gray_lossless.j2k", "gray_lossless.pgm");
}

#[test]
fn gray_lossless_jp2() {
    assert_decodes_exactly("gray_lossless.jp2", "gray_lossless.pgm");
}

#[test]
fn rgb_lossless() {
    assert_decodes_exactly("rgb_lossless.j2k", "rgb_lossless.ppm");
}

#[test]
fn gray_layers() {
    assert_decodes_exactly("gray_layers.j2k", "gray_layers.pgm");
}

#[test]
fn rgb_layers() {
    assert_decodes_exactly("rgb_layers.j2k", "rgb_layers.ppm");
}

#[test]
fn gray_lossy() {
    assert_decodes_within_the_bound("gray_lossy.j2k", "gray_lossy.pgm");
}

#[test]
fn rgb_lossy() {
    assert_decodes_within_the_bound("rgb_lossy.j2k", "rgb_lossy.ppm");
}

#[test]
fn multi_tile() {
    assert_decodes_exactly("multi_tile.j2k", "multi_tile.pgm");
}

#[test]
fn multi_res() {
    assert_decodes_exactly("multi_res.j2k", "multi_res.pgm");
}

#[test]
fn progression_rlcp() {
    assert_decodes_exactly("rgb_rlcp.j2k", "rgb_rlcp.ppm");
}

#[test]
fn progression_rpcl() {
    assert_decodes_exactly("rgb_rpcl.j2k", "rgb_rpcl.ppm");
}

#[test]
fn progression_pcrl() {
    assert_decodes_exactly("rgb_pcrl.j2k", "rgb_pcrl.ppm");
}

#[test]
fn progression_cprl() {
    assert_decodes_exactly("rgb_cprl.j2k", "rgb_cprl.ppm");
}

#[test]
fn sop_and_eph_markers() {
    assert_decodes_exactly("sop_eph.j2k", "sop_eph.ppm");
}

#[test]
fn several_tile_parts_per_tile() {
    assert_decodes_exactly("tile_parts.j2k", "tile_parts.pgm");
}

#[test]
fn tiles_of_odd_size() {
    assert_decodes_exactly("tile_odd.j2k", "tile_odd.pgm");
}

#[test]
fn code_block_style_bypass() {
    assert_decodes_exactly("style_1.j2k", "style_1.pgm");
}

#[test]
fn code_block_style_reset() {
    assert_decodes_exactly("style_2.j2k", "style_2.pgm");
}

#[test]
fn code_block_style_termination_on_each_pass() {
    assert_decodes_exactly("style_4.j2k", "style_4.pgm");
}

#[test]
fn code_block_style_vertically_causal_context() {
    assert_decodes_exactly("style_8.j2k", "style_8.pgm");
}

#[test]
fn code_block_style_predictable_termination() {
    assert_decodes_exactly("style_16.j2k", "style_16.pgm");
}

#[test]
fn code_block_style_segmentation_symbols() {
    assert_decodes_exactly("style_32.j2k", "style_32.pgm");
}

#[test]
fn code_block_style_every_style_flag() {
    assert_decodes_exactly("style_63.j2k", "style_63.pgm");
}

#[test]
fn bypass_and_termination_on_each_pass_in_8_by_8_code_blocks() {
    assert_decodes_exactly("termall.j2k", "style_4.pgm");
}

#[test]
fn a_tile_part_poc_orders_its_tile() {
    assert_decodes_exactly("poc_tiles.j2k", "poc_tiles.ppm");
}

#[test]
fn a_main_header_poc_orders_every_tile() {
    assert_decodes_exactly("poc_main.j2k", "poc_main.ppm");
}

#[test]
fn overlapping_volumes_skip_the_packets_already_included() {
    assert_decodes_exactly("poc_overlap.j2k", "poc_overlap.ppm");
}

#[test]
fn a_poc_tile_whose_last_volume_is_incomplete_decodes_the_packets_there_are() {
    assert_decodes_exactly("poc_incomplete.j2k", "poc_incomplete.ppm");
}

#[test]
fn packet_headers_in_ppm_segments() {
    assert_decodes_exactly("ppm.j2k", "tile_parts.pgm");
}

#[test]
fn ppm_entries_follow_the_tile_parts_in_codestream_order() {
    assert_decodes_exactly("ppm_interleaved.j2k", "tile_parts.pgm");
}

#[test]
fn packet_headers_in_ppt_segments() {
    assert_decodes_exactly("ppt.j2k", "sop_eph.ppm");
}

#[test]
fn ppt_segments_carry_the_headers_of_their_own_tile_only() {
    assert_decodes_within_the_bound("ppt_tiles.j2k", "tile_override.pgm");
}

#[test]
fn a_poc_tile_whose_packed_headers_end_early_decodes_the_packets_there_are() {
    assert_decodes_exactly("ppt_poc.j2k", "ppt_poc.ppm");
}

#[test]
fn tile_part_headers_override_cod_and_qcd() {
    assert_decodes_within_the_bound("tile_override.j2k", "tile_override.pgm");
}

#[test]
fn irreversible_tiles() {
    assert_decodes_within_the_bound("tile_lossy.j2k", "tile_lossy.pgm");
}

#[test]
fn irreversible_tiles_of_odd_size() {
    assert_decodes_within_the_bound("tile_odd_lossy.j2k", "tile_odd_lossy.pgm");
}

#[test]
fn reduced_resolution_equals_the_reference() {
    for (name, reduce, reference) in [
        ("multi_res.j2k", 1, "multi_res_r1.pgm"),
        ("multi_res.j2k", 3, "multi_res_r3.pgm"),
        ("tile_odd.j2k", 1, "tile_odd_r1.pgm"),
        ("tile_odd.j2k", 2, "tile_odd_r2.pgm"),
        ("rgb_lossless.j2k", 1, "rgb_lossless_r1.ppm"),
        ("gray_lossless.j2k", 1, "gray_lossless_r1.pgm"),
        ("gray_lossless.jp2", 1, "gray_lossless_r1.pgm"),
    ] {
        assert_decodes_to(name, reduce, reference, EXACT, 0.0);
    }
}

#[test]
fn jp2_module_decodes_equal_the_reference() {
    let data = fixture("gray_lossless.jp2");
    for (decoded, reference) in [
        (justjp2::jp2::jp2_decode(&data), "gray_lossless.pgm"),
        (
            justjp2::jp2::jp2_decode_with_reduce(&data, 1),
            "gray_lossless_r1.pgm",
        ),
    ] {
        assert_matches(
            reference,
            &decoded.unwrap(),
            &read_pnm(reference),
            EXACT,
            0.0,
        );
    }
}

#[test]
fn irreversible_reduced_resolution_is_within_the_bound() {
    for (name, reduce, reference) in [
        ("rgb_lossy.j2k", 1, "rgb_lossy_r1.ppm"),
        ("tile_lossy.j2k", 1, "tile_lossy_r1.pgm"),
    ] {
        assert_decodes_to(
            name,
            reduce,
            reference,
            IRREVERSIBLE_BOUND,
            IRREVERSIBLE_DIFFERING_SHARE,
        );
    }
}

struct Pgx {
    width: u32,
    height: u32,
    precision: u32,
    signed: bool,
    samples: Vec<i32>,
}

fn read_pgx(name: &str) -> Pgx {
    let data = fixture(name);
    let end = data.iter().position(|&b| b == b'\n').unwrap();
    let header = std::str::from_utf8(&data[..end]).unwrap();
    let fields: Vec<&str> = header.split_whitespace().collect();
    assert_eq!(
        &fields[..2],
        ["PG", "ML"],
        "{name}: only big-endian PGX is read"
    );
    let signed = fields[2] == "-";
    let precision: u32 = fields[3].parse().unwrap();
    let width: u32 = fields[4].parse().unwrap();
    let height: u32 = fields[5].parse().unwrap();
    let bytes = match precision {
        1..=8 => 1,
        9..=16 => 2,
        _ => 4,
    };
    let body = &data[end + 1..];
    assert_eq!(
        body.len(),
        width as usize * height as usize * bytes,
        "{name}: sample count does not match its header"
    );
    let samples = body
        .chunks(bytes)
        .map(|chunk| {
            let raw = chunk.iter().fold(0u32, |v, &b| (v << 8) | u32::from(b));
            let unused = 32 - 8 * bytes as u32;
            if signed {
                ((raw << unused) as i32) >> unused
            } else {
                raw as i32
            }
        })
        .collect();
    Pgx {
        width,
        height,
        precision,
        signed,
        samples,
    }
}

type Placement = (u32, u32, u32, u32, u32, u32);
type Tolerance = (i32, f64);

const EXACTLY: Tolerance = (EXACT, 0.0);
const WITHIN_THE_BOUND: Tolerance = (IRREVERSIBLE_BOUND, IRREVERSIBLE_DIFFERING_SHARE);

fn assert_matches_pgx(
    name: &str,
    reduce: u32,
    area: (u32, u32, u32, u32),
    placements: &[Placement],
    bound: i32,
    differing_share: f64,
) {
    let tolerances = vec![(bound, differing_share); placements.len()];
    assert_each_matches_pgx(name, reduce, area, placements, &tolerances);
}

fn assert_each_matches_pgx(
    name: &str,
    reduce: u32,
    area: (u32, u32, u32, u32),
    placements: &[Placement],
    tolerances: &[Tolerance],
) {
    let file = ["j2k", "jp2"]
        .map(|extension| format!("{name}.{extension}"))
        .into_iter()
        .find(|file| common::fixtures_dir().join(file).exists())
        .unwrap_or_else(|| panic!("{name}: no .j2k or .jp2 fixture"));
    let image = justjp2::decode_with_reduce(&fixture(&file), reduce)
        .unwrap_or_else(|e| panic!("{name} at reduce {reduce}: decode failed: {e:?}"));
    let label = format!("{name} at reduce {reduce}");
    assert_eq!(
        (image.x0, image.y0, image.width, image.height),
        area,
        "{label}: image area"
    );
    assert_eq!(
        image.components.len(),
        placements.len(),
        "{label}: components"
    );
    for (c, ((comp, &placement), &(bound, differing_share))) in image
        .components
        .iter()
        .zip(placements)
        .zip(tolerances)
        .enumerate()
    {
        let file = if reduce == 0 {
            format!("{name}_{c}.pgx")
        } else {
            format!("{name}_r{reduce}_{c}.pgx")
        };
        let reference = read_pgx(&file);
        assert_eq!(
            (comp.x0, comp.y0, comp.width, comp.height, comp.dx, comp.dy),
            placement,
            "{label}: component {c} placement"
        );
        assert_eq!(
            (comp.precision, comp.signed),
            (reference.precision, reference.signed),
            "{label}: component {c} precision and signedness"
        );
        assert_eq!(
            comp.data.len(),
            comp.width as usize * comp.height as usize,
            "{label}: component {c} sample count"
        );
        let surplus = (reference.width - comp.width, reference.height - comp.height);
        assert!(
            surplus == (0, 0) || (reduce > 0 && surplus.0 <= 1 && surplus.1 <= 1),
            "{label}: component {c} is {}x{}, the reference {}x{}",
            comp.width,
            comp.height,
            reference.width,
            reference.height
        );
        let width = reference.width as usize;
        for (i, &sample) in reference.samples.iter().enumerate() {
            let (x, y) = ((i % width) as u32, (i / width) as u32);
            if x >= comp.width || y >= comp.height {
                assert_eq!(sample, 0, "{label}: component {c} surplus at ({x}, {y})");
            }
        }
        let expected = |x: usize, y: usize| reference.samples[y * width + x];
        assert_samples(&label, c, comp, expected, bound, differing_share);
    }
}

const SUB_420: [Placement; 3] = [
    (0, 0, 29, 23, 1, 1),
    (0, 0, 15, 12, 2, 2),
    (0, 0, 15, 12, 2, 2),
];
const SUB_OFFSET: [Placement; 2] = [(5, 3, 61, 45, 1, 1), (3, 2, 30, 22, 2, 2)];

#[test]
fn sub_sampled_components() {
    assert_matches_pgx("sub_420", 0, (0, 0, 29, 23), &SUB_420, EXACT, 0.0);
}

#[test]
fn irreversible_sub_sampled_components() {
    assert_matches_pgx(
        "sub_420_lossy",
        0,
        (0, 0, 29, 23),
        &SUB_420,
        IRREVERSIBLE_BOUND,
        IRREVERSIBLE_DIFFERING_SHARE,
    );
}

#[test]
fn sub_sampled_components_with_offsets_in_every_position_order() {
    for (name, third) in [
        ("sub_offset_rpcl", (2, 2, 15, 22, 4, 2)),
        ("sub_offset_pcrl", (2, 2, 15, 22, 4, 2)),
        ("sub_offset_cprl", (2, 2, 20, 22, 3, 2)),
    ] {
        let placements = [SUB_OFFSET[0], SUB_OFFSET[1], third];
        assert_matches_pgx(name, 0, (5, 3, 61, 45), &placements, EXACT, 0.0);
    }
}

#[test]
fn image_and_tile_offsets() {
    assert_matches_pgx(
        "offset_gray",
        0,
        (7, 5, 61, 45),
        &[(7, 5, 61, 45, 1, 1)],
        EXACT,
        0.0,
    );
}

#[test]
fn components_of_differing_depth_and_signedness() {
    assert_matches_pgx(
        "depths",
        0,
        (0, 0, 29, 23),
        &[
            (0, 0, 29, 23, 1, 1),
            (0, 0, 29, 23, 1, 1),
            (0, 0, 15, 23, 2, 1),
            (0, 0, 29, 12, 1, 2),
        ],
        EXACT,
        0.0,
    );
}

#[test]
fn reduced_sub_sampled_and_offset_components() {
    assert_matches_pgx(
        "sub_420",
        1,
        (0, 0, 15, 12),
        &[(0, 0, 15, 12, 1, 1), (0, 0, 8, 6, 2, 2), (0, 0, 8, 6, 2, 2)],
        EXACT,
        0.0,
    );
    assert_matches_pgx(
        "sub_offset_rpcl",
        1,
        (3, 2, 30, 22),
        &[
            (3, 2, 30, 22, 1, 1),
            (2, 1, 15, 11, 2, 2),
            (1, 1, 8, 11, 4, 2),
        ],
        EXACT,
        0.0,
    );
    assert_matches_pgx(
        "offset_gray",
        1,
        (4, 3, 30, 22),
        &[(4, 3, 30, 22, 1, 1)],
        EXACT,
        0.0,
    );
}

#[test]
fn components_coded_differently() {
    let whole = (0, 0, 29, 23, 1, 1);
    let tolerances = [EXACTLY, EXACTLY, WITHIN_THE_BOUND];
    assert_each_matches_pgx("coc", 0, (0, 0, 29, 23), &[whole; 3], &tolerances);
    let reduced = (0, 0, 15, 12, 1, 1);
    assert_each_matches_pgx("coc", 1, (0, 0, 15, 12), &[reduced; 3], &tolerances);
}

#[test]
fn region_of_interest() {
    assert_decodes_within_the_bound("roi.j2k", "roi.pgm");
}

#[test]
fn region_of_interest_over_a_scaled_down_background() {
    assert_matches_pgx(
        "roi_maxshift",
        0,
        (0, 0, 29, 23),
        &[(0, 0, 29, 23, 1, 1)],
        EXACT,
        0.0,
    );
}

const WHOLE: Placement = (0, 0, 29, 23, 1, 1);

#[test]
fn a_palette_maps_its_index_component_into_its_columns() {
    assert_matches_pgx("palette", 0, (0, 0, 29, 23), &[WHOLE; 3], EXACT, 0.0);
}

#[test]
fn a_channel_definition_marks_the_opacity_channel() {
    assert_matches_pgx("cdef_alpha", 0, (0, 0, 29, 23), &[WHOLE; 4], EXACT, 0.0);
}

#[test]
fn a_channel_definition_orders_the_colour_channels() {
    assert_matches_pgx("cdef_order", 0, (0, 0, 29, 23), &[WHOLE; 4], EXACT, 0.0);
}

#[test]
fn each_jp2_fixture_returns_its_colour_space_and_channel_types() {
    use ChannelType::{Color, Opacity};
    for (name, color, channels) in [
        ("gray_lossless.jp2", 17, vec![Color]),
        ("palette.jp2", 16, vec![Color; 3]),
        ("cdef_alpha.jp2", 16, vec![Color, Color, Color, Opacity]),
        ("cdef_order.jp2", 16, vec![Color, Color, Color, Opacity]),
    ] {
        let image = justjp2::decode(&fixture(name)).unwrap();
        assert_eq!(image.color, Some(ColorSpec::Enumerated(color)), "{name}");
        let got: Vec<ChannelType> = image.components.iter().map(|c| c.channel_type).collect();
        assert_eq!(got, channels, "{name}");
    }
}

#[test]
fn a_codestream_has_no_colour_space_and_unspecified_channels() {
    let image = justjp2::decode(&fixture("rgb_lossless.j2k")).unwrap();
    assert_eq!(image.color, None);
    assert!(image
        .components
        .iter()
        .all(|c| c.channel_type == ChannelType::Unspecified));
}

#[test]
fn the_jp2_module_applies_the_palette_at_every_resolution() {
    let data = fixture("palette.jp2");
    let full = justjp2::jp2::jp2_decode(&data).unwrap();
    let reduced = justjp2::jp2::jp2_decode_with_reduce(&data, 1).unwrap();
    let index_full = justjp2::decode(&fixture("gray_lossless.jp2")).unwrap();
    let index_reduced = justjp2::decode_with_reduce(&fixture("gray_lossless.jp2"), 1).unwrap();
    for (image, index) in [(full, index_full), (reduced, index_reduced)] {
        assert_eq!(image.components.len(), 3);
        let column = |v: i32| (37 * v + 11) % 256;
        let expected: Vec<i32> = index.components[0]
            .data
            .iter()
            .map(|&v| column(v))
            .collect();
        assert_eq!(image.components[1].data, expected);
        assert_eq!(
            (image.components[1].width, image.components[1].height),
            (index.components[0].width, index.components[0].height)
        );
    }
}
