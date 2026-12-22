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

#[test]
fn the_codestream_of_t800_j10_decodes_to_its_printed_samples() {
    const CODESTREAM: [u16; 50] = [
        0xFF4F, 0xFF51, 0x0029, 0x0000, 0x0000, 0x0001, 0x0000, 0x0009, 0x0000, 0x0000, 0x0000,
        0x0000, 0x0000, 0x0001, 0x0000, 0x0009, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0701,
        0x01FF, 0x5C00, 0x0740, 0x4048, 0x4850, 0xFF52, 0x000C, 0x0000, 0x0001, 0x0001, 0x0404,
        0x0001, 0xFF90, 0x000A, 0x0000, 0x0000, 0x001E, 0x0001, 0xFF93, 0xC7D4, 0x0C01, 0x8F0D,
        0xC875, 0x5DC0, 0x7C21, 0x800F, 0xB176, 0xFFD9,
    ];
    let data: Vec<u8> = CODESTREAM.iter().flat_map(|w| w.to_be_bytes()).collect();

    let image = decode(&data).unwrap();

    assert_eq!((image.width, image.height), (1, 9));
    assert_eq!(image.components.len(), 1);
    let component = &image.components[0];
    assert_eq!((component.width, component.height), (1, 9));
    assert_eq!((component.precision, component.signed), (8, false));
    assert_eq!(component.data, [101, 103, 104, 105, 96, 97, 96, 102, 109]);
}
