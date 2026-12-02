mod common;

use common::fixture;
use justjp2::{Component, Image};

const EXACT: i32 = 0;
const IRREVERSIBLE_BOUND: i32 = 1;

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
            width: pnm.width,
            height: pnm.height,
            precision: 8,
            signed: false,
            dx: 1,
            dy: 1,
        })
        .collect();
    Image {
        width: pnm.width,
        height: pnm.height,
        components,
    }
}

fn assert_matches(label: &str, image: &Image, reference: &Pnm, bound: i32) {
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
        let mut outside = 0;
        let mut worst = (0, 0, 0, 0);
        for (i, &got) in comp.data.iter().enumerate() {
            let expected = i32::from(reference.samples[i * reference.channels + c]);
            let diff = (got - expected).abs();
            if diff > bound {
                outside += 1;
            }
            if diff > worst.0 {
                worst = (diff, i, got, expected);
            }
        }
        let (diff, i, got, expected) = worst;
        let (x, y) = (i % reference.width as usize, i / reference.width as usize);
        assert!(
            outside == 0,
            "{label}: component {c} has {outside} samples off by more than {bound}; \
             the largest is {diff} at ({x}, {y}): decoded {got}, reference {expected}"
        );
    }
}

fn assert_decodes_to(name: &str, reference: &str, bound: i32) {
    let image =
        justjp2::decode(&fixture(name)).unwrap_or_else(|e| panic!("{name}: decode failed: {e:?}"));
    assert_matches(name, &image, &read_pnm(reference), bound);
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
    ] {
        let source_image = image_from_pnm(&read_pnm(source));
        assert_matches(reference, &source_image, &read_pnm(reference), EXACT);
    }
}

#[test]
fn gray_lossless() {
    assert_decodes_to("gray_lossless.j2k", "gray_lossless.pgm", EXACT);
}

#[test]
fn gray_lossless_jp2() {
    assert_decodes_to("gray_lossless.jp2", "gray_lossless.pgm", EXACT);
}

#[test]
fn rgb_lossless() {
    assert_decodes_to("rgb_lossless.j2k", "rgb_lossless.ppm", EXACT);
}

#[test]
fn gray_layers() {
    assert_decodes_to("gray_layers.j2k", "gray_layers.pgm", EXACT);
}

#[test]
fn rgb_layers() {
    assert_decodes_to("rgb_layers.j2k", "rgb_layers.ppm", EXACT);
}

#[test]
fn unsupported_fixtures_are_refused() {
    for name in ["gray_lossy.j2k", "rgb_lossy.j2k", "multi_tile.j2k"] {
        match justjp2::decode(&fixture(name)) {
            Err(justjp2::Jp2Error::UnsupportedFeature(_)) => {}
            other => panic!("{name}: expected UnsupportedFeature, got {other:?}"),
        }
    }
}

#[test]
#[ignore = "enabled by #4"]
fn gray_lossy() {
    assert_decodes_to("gray_lossy.j2k", "gray_lossy.pgm", IRREVERSIBLE_BOUND);
}

#[test]
#[ignore = "enabled by #4"]
fn rgb_lossy() {
    assert_decodes_to("rgb_lossy.j2k", "rgb_lossy.ppm", IRREVERSIBLE_BOUND);
}

#[test]
#[ignore = "enabled by #5"]
fn multi_tile() {
    assert_decodes_to("multi_tile.j2k", "multi_tile.pgm", EXACT);
}

#[test]
fn multi_res() {
    assert_decodes_to("multi_res.j2k", "multi_res.pgm", EXACT);
}
