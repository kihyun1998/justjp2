//! Phase 11: Public API integration tests.
mod common;

use common::fixture;
use justjp2::types::CodecFormat;
use justjp2::{
    decode, decode_with_reduce, encode, ChannelType, Component, EncodeParams, Image, Jp2Error,
};

fn gray_image(width: u32, height: u32) -> Image {
    let data = (0..width * height).map(|i| (i % 256) as i32).collect();
    Image {
        x0: 0,
        y0: 0,
        width,
        height,
        components: vec![Component {
            data,
            x0: 0,
            y0: 0,
            width,
            height,
            precision: 8,
            signed: false,
            dx: 1,
            dy: 1,
            channel_type: ChannelType::Unspecified,
        }],
        color: None,
    }
}

#[test]
fn encode_is_unsupported_in_every_format() {
    let image = gray_image(16, 16);
    for format in [CodecFormat::J2k, CodecFormat::Jp2] {
        for lossless in [true, false] {
            let params = EncodeParams {
                lossless,
                format,
                ..Default::default()
            };
            match encode(&image, &params) {
                Err(Jp2Error::UnsupportedFeature(_)) => {}
                other => panic!("{format:?}, lossless {lossless}: got {other:?}"),
            }
        }
    }
}

#[test]
fn decode_detects_j2k() {
    let image = decode(&fixture("rgb_lossless.j2k")).expect("decode J2K");
    assert_eq!((image.width, image.height), (29, 23));
    assert_eq!(image.components.len(), 3);
    for c in &image.components {
        assert_eq!(
            (c.width, c.height, c.precision, c.signed),
            (29, 23, 8, false)
        );
        assert_eq!((c.dx, c.dy), (1, 1));
        assert_eq!(c.data.len(), 29 * 23);
    }
}

#[test]
fn decode_detects_jp2() {
    let image = decode(&fixture("gray_lossless.jp2")).expect("decode JP2");
    assert_eq!((image.width, image.height), (29, 23));
    assert_eq!(image.components.len(), 1);
}

#[test]
fn decode_rejects_unknown_data() {
    assert!(matches!(decode(&[0, 1]), Err(Jp2Error::InvalidData(_))));
    assert!(matches!(
        decode(&[0, 1, 2, 3, 4, 5]),
        Err(Jp2Error::InvalidData(_))
    ));
}

#[test]
fn reduced_resolution_sizes_round_up() {
    for name in ["gray_lossless.j2k", "gray_lossless.jp2"] {
        let image = decode_with_reduce(&fixture(name), 1).unwrap();
        assert_eq!((image.width, image.height), (15, 12), "{name}");
        assert!(matches!(
            decode_with_reduce(&fixture(name), 3),
            Err(Jp2Error::InvalidData(_))
        ));
    }
    let full = decode(&fixture("gray_lossless.j2k")).unwrap();
    let zero = decode_with_reduce(&fixture("gray_lossless.j2k"), 0).unwrap();
    assert_eq!(full.components[0].data, zero.components[0].data);
}
