mod common;

use common::fixture;
use justjp2::{Component, Image};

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
        let mut outside = 0;
        let mut differing = 0;
        let mut worst = (0, 0, 0, 0);
        for (i, &got) in comp.data.iter().enumerate() {
            let expected = i32::from(reference.samples[i * reference.channels + c]);
            let diff = (got - expected).abs();
            if diff > bound {
                outside += 1;
            }
            if diff > 0 {
                differing += 1;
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
        assert!(
            differing as f64 <= differing_share * comp.data.len() as f64,
            "{label}: component {c} has {differing} of {} samples differing, \
             more than a share of {differing_share}",
            comp.data.len()
        );
    }
}

fn assert_decodes_to(name: &str, reference: &str, bound: i32, differing_share: f64) {
    let image =
        justjp2::decode(&fixture(name)).unwrap_or_else(|e| panic!("{name}: decode failed: {e:?}"));
    assert_matches(name, &image, &read_pnm(reference), bound, differing_share);
}

fn assert_decodes_exactly(name: &str, reference: &str) {
    assert_decodes_to(name, reference, EXACT, 0.0);
}

fn assert_decodes_within_the_bound(name: &str, reference: &str) {
    assert_decodes_to(
        name,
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
fn unsupported_fixtures_are_refused() {
    for name in ["multi_tile.j2k"] {
        match justjp2::decode(&fixture(name)) {
            Err(justjp2::Jp2Error::UnsupportedFeature(_)) => {}
            other => panic!("{name}: expected UnsupportedFeature, got {other:?}"),
        }
    }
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
#[ignore = "enabled by #5"]
fn multi_tile() {
    assert_decodes_exactly("multi_tile.j2k", "multi_tile.pgm");
}

#[test]
fn multi_res() {
    assert_decodes_exactly("multi_res.j2k", "multi_res.pgm");
}
