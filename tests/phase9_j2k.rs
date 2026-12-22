//! Phase 9: J2K codestream tests — markers, and what the decoder refuses.

mod common;

use common::fixture;
use justjp2::j2k;
use justjp2::marker::*;
use justjp2::stream::{SliceReader, VecWriter};
use justjp2::Jp2Error;

// ─── Marker parsing tests ───

#[test]
fn parse_soc() {
    let data = [0xFF, 0x4F];
    let mut reader = SliceReader::new(&data);
    let marker = read_marker(&mut reader).unwrap();
    assert_eq!(marker, SOC);
}

#[test]
fn parse_eoc() {
    let data = [0xFF, 0xD9];
    let mut reader = SliceReader::new(&data);
    let marker = read_marker(&mut reader).unwrap();
    assert_eq!(marker, EOC);
}

#[test]
fn parse_siz() {
    // Build a SIZ, write it, read it back
    let siz = SizMarker {
        profile: 0,
        width: 128,
        height: 64,
        x_offset: 0,
        y_offset: 0,
        tile_width: 128,
        tile_height: 64,
        tile_x_offset: 0,
        tile_y_offset: 0,
        num_comps: 1,
        comps: vec![SizComp {
            precision: 7, // 8-bit unsigned (precision-1 = 7)
            dx: 1,
            dy: 1,
        }],
    };
    let mut writer = VecWriter::new();
    write_siz(&mut writer, &siz);
    let bytes = writer.into_vec();

    // Skip the marker code (2 bytes)
    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_siz(&mut reader).unwrap();

    assert_eq!(parsed.width, 128);
    assert_eq!(parsed.height, 64);
    assert_eq!(parsed.num_comps, 1);
    assert_eq!(parsed.comps[0].precision, 7);
    assert_eq!(parsed.comps[0].dx, 1);
}

#[test]
fn parse_cod() {
    let cod = CodMarker {
        coding_style: 0,
        prog_order: 0,
        num_layers: 1,
        mct: 0,
        style: ComponentStyle {
            num_decomp: 5,
            cblk_width_exp: 4,
            cblk_height_exp: 4,
            cblk_style: 0,
            transform: 1,
            precinct_sizes: Vec::new(),
        },
    };
    let mut writer = VecWriter::new();
    write_cod(&mut writer, &cod);
    let bytes = writer.into_vec();

    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_cod(&mut reader).unwrap();

    assert_eq!(parsed.style.num_decomp, 5);
    assert_eq!(parsed.style.transform, 1);
    assert_eq!(parsed.num_layers, 1);
    assert_eq!(parsed.style.cblk_width_exp, 4);
}

#[test]
fn parse_qcd() {
    // No quantization style (reversible)
    let qcd = QcdMarker {
        quant_style: 0,
        stepsizes: vec![0, 0, 0, 0],
    };
    let mut writer = VecWriter::new();
    write_qcd(&mut writer, &qcd);
    let bytes = writer.into_vec();

    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_qcd(&mut reader).unwrap();

    assert_eq!(parsed.quant_style, 0);
    assert_eq!(parsed.stepsizes.len(), 4);
}

// ─── Roundtrip marker tests ───

#[test]
fn write_read_siz_roundtrip() {
    let siz = SizMarker {
        profile: 2,
        width: 256,
        height: 512,
        x_offset: 10,
        y_offset: 20,
        tile_width: 256,
        tile_height: 512,
        tile_x_offset: 0,
        tile_y_offset: 0,
        num_comps: 3,
        comps: vec![
            SizComp {
                precision: 7,
                dx: 1,
                dy: 1,
            },
            SizComp {
                precision: 7,
                dx: 1,
                dy: 1,
            },
            SizComp {
                precision: 7,
                dx: 1,
                dy: 1,
            },
        ],
    };

    let mut writer = VecWriter::new();
    write_siz(&mut writer, &siz);
    let bytes = writer.into_vec();

    let mut reader = SliceReader::new(&bytes[2..]); // skip marker code
    let parsed = read_siz(&mut reader).unwrap();

    assert_eq!(parsed.profile, 2);
    assert_eq!(parsed.width, 256);
    assert_eq!(parsed.height, 512);
    assert_eq!(parsed.x_offset, 10);
    assert_eq!(parsed.y_offset, 20);
    assert_eq!(parsed.num_comps, 3);
    for c in &parsed.comps {
        assert_eq!(c.precision, 7);
        assert_eq!(c.dx, 1);
        assert_eq!(c.dy, 1);
    }
}

#[test]
fn write_read_cod_roundtrip() {
    let cod = CodMarker {
        coding_style: 0x01,
        prog_order: 2,
        num_layers: 4,
        mct: 1,
        style: ComponentStyle {
            num_decomp: 3,
            cblk_width_exp: 3,
            cblk_height_exp: 3,
            cblk_style: 0,
            transform: 0,
            precinct_sizes: vec![0x44, 0x55, 0x66, 0x77],
        },
    };

    let mut writer = VecWriter::new();
    write_cod(&mut writer, &cod);
    let bytes = writer.into_vec();

    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_cod(&mut reader).unwrap();

    assert_eq!(parsed.coding_style, 0x01);
    assert_eq!(parsed.prog_order, 2);
    assert_eq!(parsed.num_layers, 4);
    assert_eq!(parsed.mct, 1);
    assert_eq!(parsed.style.num_decomp, 3);
    assert_eq!(parsed.style.cblk_width_exp, 3);
    assert_eq!(parsed.style.cblk_height_exp, 3);
    assert_eq!(parsed.style.transform, 0);
    assert_eq!(parsed.style.precinct_sizes, [0x44, 0x55, 0x66, 0x77]);
}

#[test]
fn write_read_qcd_roundtrip() {
    // Scalar explicit quantization
    let qcd = QcdMarker {
        quant_style: 0x42, // scalar explicit (bits 0-4 = 2) + guard bits
        stepsizes: vec![0x1234, 0x5678, 0x9ABC],
    };

    let mut writer = VecWriter::new();
    write_qcd(&mut writer, &qcd);
    let bytes = writer.into_vec();

    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_qcd(&mut reader).unwrap();

    assert_eq!(parsed.quant_style, 0x42);
    assert_eq!(parsed.stepsizes, vec![0x1234, 0x5678, 0x9ABC]);
}

// ─── SOT marker test ───

#[test]
fn write_read_sot_roundtrip() {
    let sot = SotMarker {
        tile_index: 0,
        tile_part_len: 1234,
        tile_part_no: 0,
        num_tile_parts: 1,
    };

    let mut writer = VecWriter::new();
    write_sot(&mut writer, &sot);
    let bytes = writer.into_vec();

    // Skip marker code (2 bytes)
    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_sot(&mut reader).unwrap();

    assert_eq!(parsed.tile_index, 0);
    assert_eq!(parsed.tile_part_len, 1234);
    assert_eq!(parsed.tile_part_no, 0);
    assert_eq!(parsed.num_tile_parts, 1);
}

#[test]
fn marker_segment_length() {
    // Verify SIZ marker segment has correct length field.
    let mut writer = VecWriter::new();
    let siz = SizMarker {
        profile: 0,
        width: 64,
        height: 64,
        x_offset: 0,
        y_offset: 0,
        tile_width: 64,
        tile_height: 64,
        tile_x_offset: 0,
        tile_y_offset: 0,
        num_comps: 1,
        comps: vec![SizComp {
            precision: 7,
            dx: 1,
            dy: 1,
        }], // 8-bit unsigned
    };
    write_siz(&mut writer, &siz);
    let data = writer.into_vec();

    // SIZ segment: marker(2) + Lsiz(2) + Rsiz(2) + Xsiz(4) + Ysiz(4) + XOsiz(4) + YOsiz(4)
    //   + XTsiz(4) + YTsiz(4) + XTOsiz(4) + YTOsiz(4) + Csiz(2) + per_comp(3 each)
    // Lsiz = 38 + 3 * num_comps = 38 + 3 = 41
    // But Lsiz counts from itself: total_payload = 41 - 2 = 39 bytes after marker
    // Let's just verify the length field is consistent
    let len_field = u16::from_be_bytes([data[2], data[3]]);
    // Lsiz includes itself (2 bytes) but not the marker code
    let expected_len = 38 + 3 * siz.num_comps;
    assert_eq!(len_field, expected_len, "SIZ length field mismatch");
}

fn segment_len(data: &[u8], at: usize) -> usize {
    2 + u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize
}

fn code_at(data: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([data[at], data[at + 1]])
}

fn segments_from(data: &[u8], start: usize, stop: u16) -> impl Iterator<Item = usize> + '_ {
    std::iter::successors(Some(start), move |&at| {
        (code_at(data, at) != stop).then(|| at + segment_len(data, at))
    })
}

fn segment(data: &[u8], code: u16) -> usize {
    segments_from(data, 2, SOT)
        .find(|&at| code_at(data, at) == code)
        .unwrap_or_else(|| panic!("marker 0x{code:04X} not in the main header"))
}

fn segment_bytes(data: &[u8], code: u16) -> &[u8] {
    let at = segment(data, code);
    &data[at..at + segment_len(data, at)]
}

fn with_segment(data: &[u8], code: u16, bytes: &[u8]) -> Vec<u8> {
    let at = segment(data, code);
    let old = segment_bytes(data, code).len();
    [&data[..at], bytes, &data[at + old..]].concat()
}

fn insert_before(data: &[u8], code: u16, bytes: &[u8]) -> Vec<u8> {
    let at = segment(data, code);
    [&data[..at], bytes, &data[at..]].concat()
}

fn first_sot(data: &[u8]) -> usize {
    data.windows(2).position(|w| w == [0xFF, 0x90]).unwrap()
}

fn samples(data: &[u8]) -> Vec<Vec<i32>> {
    j2k::j2k_decode(data)
        .unwrap()
        .components
        .into_iter()
        .map(|c| c.data)
        .collect()
}

fn assert_unsupported(data: &[u8], expected: &str) {
    match j2k::j2k_decode(data) {
        Err(Jp2Error::UnsupportedFeature(msg)) if msg.contains(expected) => {}
        other => panic!("expected UnsupportedFeature naming {expected:?}, got {other:?}"),
    }
}

fn assert_invalid(data: &[u8], expected: &str) {
    match j2k::j2k_decode(data) {
        Err(Jp2Error::InvalidData(msg)) if msg.contains(expected) => {}
        other => panic!("expected InvalidData naming {expected:?}, got {other:?}"),
    }
}

#[test]
fn fixture_decodes_before_patching() {
    let image = j2k::j2k_decode(&fixture("gray_lossless.j2k")).unwrap();
    let comp = &image.components[0];
    assert_eq!(
        (comp.width, comp.height, comp.data.len()),
        (29, 23, 29 * 23)
    );
}

#[test]
fn informational_markers_are_skipped() {
    let original = samples(&fixture("gray_lossless.j2k"));
    for code in [COM, TLM, PLM, CRG] {
        let mut bytes = code.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0x00, 0x04, 0xAB, 0xCD]);
        let data = insert_before(&fixture("gray_lossless.j2k"), QCD, &bytes);
        let decoded = samples(&data);
        assert_eq!(decoded, original, "marker 0x{code:04X}");
    }
}

#[test]
fn markers_that_change_decoding_are_refused() {
    let mut bytes = 0xFF50u16.to_be_bytes().to_vec();
    bytes.extend_from_slice(&[0x00, 0x04, 0x00, 0x00]);
    let data = insert_before(&fixture("gray_lossless.j2k"), QCD, &bytes);
    assert_unsupported(&data, "0xFF50");
}

#[test]
fn coding_styles_outside_part_1_are_refused() {
    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, COD) + 4;
    data[at] = 0x08;
    assert_unsupported(&data, "coding style 0x08");
    for style in [0x40, 0x80] {
        let mut data = fixture("gray_lossless.j2k");
        let at = segment(&data, COD) + 12;
        data[at] = style;
        assert_unsupported(
            &data,
            &format!("code-block style 0x{style:02X}, outside ITU-T T.800"),
        );
    }
}

fn with_precinct_sizes(data: &[u8], sizes: &[u8]) -> Vec<u8> {
    let cod = segment(data, COD);
    let len = segment_bytes(data, COD).len() - 2;
    let mut patched = data[..cod + 2 + len].to_vec();
    patched[cod + 4] |= 0x01;
    patched[cod + 2..cod + 4].copy_from_slice(&((len + sizes.len()) as u16).to_be_bytes());
    patched.extend_from_slice(sizes);
    patched.extend_from_slice(&data[cod + 2 + len..]);
    patched
}

#[test]
fn precincts_of_the_default_size_decode_as_the_default() {
    let data = fixture("gray_lossless.j2k");
    let resolutions = data[segment(&data, COD) + 9] as usize + 1;
    let patched = with_precinct_sizes(&data, &vec![0xFF; resolutions]);
    assert_eq!(samples(&patched), samples(&data));
}

#[test]
fn a_precinct_exponent_of_zero_above_resolution_0_is_invalid() {
    let data = fixture("gray_lossless.j2k");
    assert_invalid(
        &with_precinct_sizes(&data, &[0x00, 0xFF, 0xF0]),
        "precinct exponent of 0 at resolution 2",
    );
    assert_invalid(
        &with_precinct_sizes(&data, &[0xFF, 0xFF]),
        "cannot hold 3 precinct sizes",
    );
}

#[test]
fn a_precision_not_decoded_is_refused() {
    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, SIZ) + 40;
    data[at] = 30;
    assert_unsupported(&data, "precision 31");
}

fn with_siz_field(data: &[u8], offset: usize, value: u32) -> Vec<u8> {
    let mut data = data.to_vec();
    let at = segment(&data, SIZ) + offset;
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
    data
}

#[test]
fn a_first_tile_that_ends_before_the_image_offset_is_invalid() {
    let data = with_siz_field(&fixture("gray_lossless.j2k"), 6, 100);
    let data = with_siz_field(&data, 14, 40);
    assert_invalid(&data, "the first tile ends before the image offset");
    let data = with_siz_field(&data, 30, 12);
    match j2k::j2k_decode(&data) {
        Err(Jp2Error::InvalidData(msg)) if !msg.contains("first tile") => {}
        other => panic!("a tile 0 reaching the image area passes B-4, got {other:?}"),
    }
}

#[test]
fn an_image_above_the_default_limit_is_refused() {
    let data = fixture("gray_lossless.j2k");
    let mut data = with_siz_field(&data, 6, 60_000);
    for offset in [10, 22, 26] {
        data = with_siz_field(&data, offset, 60_000);
    }
    let header = j2k::j2k_read_header(&data).unwrap();
    let header_bytes = 3 * header.siz.comps.len()
        + header.cod.style.precinct_sizes.len()
        + 2 * header.qcd.stepsizes.len();
    match j2k::j2k_decode(&data) {
        Err(Jp2Error::LimitExceeded { limit, needed }) => {
            assert_eq!(limit, justjp2::DEFAULT_LIMIT);
            assert_eq!(needed, header_bytes as u64 + 60_000 * 60_000 * 4);
        }
        other => panic!("expected LimitExceeded, got {other:?}"),
    }
    let data = with_siz_field(&data, 10, 10);
    assert!(!matches!(
        j2k::j2k_decode(&data),
        Err(Jp2Error::LimitExceeded { .. })
    ));
}

#[test]
fn more_components_than_t800_allows_are_invalid() {
    let data = fixture("gray_lossless.j2k");
    let mut header = j2k::j2k_read_header(&data).unwrap().siz;
    header.num_comps = 16_385;
    header.comps = vec![header.comps[0].clone(); 16_385];
    assert_invalid(&with_siz(&data, &header), "SIZ: 16385 components");
}

fn with_siz(data: &[u8], siz: &SizMarker) -> Vec<u8> {
    let mut writer = VecWriter::new();
    write_siz(&mut writer, siz);
    with_segment(data, SIZ, writer.as_slice())
}

#[test]
fn a_byte_count_past_the_range_of_u64_is_refused() {
    let data = fixture("gray_lossless.j2k");
    let mut header = j2k::j2k_read_header(&data).unwrap().siz;
    let side = 1 << 31;
    (header.width, header.height) = (side, side);
    (header.tile_width, header.tile_height) = (side, side);
    header.num_comps = 4;
    header.comps = vec![header.comps[0].clone(); 4];
    let patched = with_siz(&data, &header);
    let decoded = std::panic::catch_unwind(|| j2k::j2k_decode(&patched));
    assert!(
        matches!(
            decoded,
            Ok(Err(Jp2Error::LimitExceeded {
                needed: u64::MAX,
                ..
            }))
        ),
        "{decoded:?}"
    );
}

#[test]
fn the_colour_transform_over_unlike_components_is_invalid() {
    let data = fixture("rgb_lossless.j2k");
    let siz = segment(&data, SIZ);
    let mut sub_sampled = data.clone();
    sub_sampled[siz + 44] = 2;
    let mut deeper = data.clone();
    deeper[siz + 46] += 1;
    for patched in [sub_sampled, deeper] {
        assert_invalid(
            &patched,
            "the colour transform over components of differing",
        );
    }
    let mut signed = data;
    signed[siz + 46] |= 0x80;
    assert!(j2k::j2k_decode(&signed).is_ok());
}

#[test]
fn quantization_with_the_reversible_transform_is_invalid() {
    for style in [1, 2] {
        let data = with_qcd_style(&fixture("gray_lossless.j2k"), style);
        assert_invalid(
            &data,
            &format!("QCD: quantization style {style} with the reversible transform"),
        );
    }
}

fn with_qcd_style(data: &[u8], style: u8) -> Vec<u8> {
    let mut data = data.to_vec();
    let qcd = segment(&data, QCD);
    data[qcd + 4] = (data[qcd + 4] & 0xE0) | style;
    data
}

#[test]
fn no_quantization_with_the_irreversible_transform_is_invalid() {
    let data = with_qcd_style(&fixture("gray_lossy.j2k"), 0);
    assert_invalid(
        &data,
        "QCD: quantization style 0 with the irreversible 9/7 transform",
    );

    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, COD) + 13;
    data[at] = 0;
    assert_invalid(
        &data,
        "QCD: quantization style 0 with the irreversible 9/7 transform",
    );
}

#[test]
fn derived_quantization_decodes_as_its_expounded_equivalent() {
    let original = fixture("gray_lossy.j2k");
    let num_decomp = original[segment(&original, COD) + 9] as usize;
    let qcd = segment(&original, QCD);
    let ll = u16::from_be_bytes([original[qcd + 5], original[qcd + 6]]);
    let (ll_exponent, mantissa) = (ll >> 11, ll & 0x7FF);

    let mut expounded = original.clone();
    for band in 0..1 + 3 * num_decomp {
        let nb = if band == 0 {
            num_decomp
        } else {
            num_decomp - (band - 1) / 3
        };
        let exponent = ll_exponent as usize - num_decomp + nb;
        let value = ((exponent as u16) << 11) | mantissa;
        expounded[qcd + 5 + 2 * band..qcd + 7 + 2 * band].copy_from_slice(&value.to_be_bytes());
    }
    let len = u16::from_be_bytes([original[qcd + 2], original[qcd + 3]]) as usize;
    let derived = [
        &original[..qcd + 2],
        &5u16.to_be_bytes()[..],
        &[(original[qcd + 4] & 0xE0) | 1],
        &ll.to_be_bytes()[..],
        &original[qcd + 2 + len..],
    ]
    .concat();

    let from_original = samples(&original);
    let from_expounded = samples(&expounded);
    let from_derived = samples(&derived);
    assert_ne!(from_expounded, from_original);
    assert_eq!(from_derived, from_expounded);
}

#[test]
fn too_few_step_sizes_are_invalid() {
    let original = fixture("gray_lossy.j2k");
    let qcd = segment(&original, QCD);
    let len = u16::from_be_bytes([original[qcd + 2], original[qcd + 3]]) as usize;
    let all_bands = 1 + 3 * original[segment(&original, COD) + 9] as usize;
    for (style, values) in [(2u8, all_bands - 1), (1, 0)] {
        let segment_len = 3 + 2 * values;
        let data = [
            &original[..qcd + 2],
            &(segment_len as u16).to_be_bytes()[..],
            &[(original[qcd + 4] & 0xE0) | style],
            &original[qcd + 5..qcd + 5 + 2 * values],
            &original[qcd + 2 + len..],
        ]
        .concat();
        let bands = if style == 1 { 1 } else { all_bands };
        assert_invalid(
            &data,
            &format!("QCD: {values} exponents for {bands} sub-bands"),
        );
    }
}

#[test]
fn derived_exponent_below_zero_is_invalid() {
    let mut data = with_qcd_style(&fixture("gray_lossy.j2k"), 1);
    let qcd = segment(&data, QCD);
    data[qcd + 5] &= 0x07;
    assert_invalid(&data, "derived step size exponent");
}

#[test]
fn a_tile_without_a_tile_part_is_invalid() {
    let mut data = fixture("gray_lossless.j2k");
    let siz = segment(&data, SIZ);
    data[siz + 22..siz + 26].copy_from_slice(&16u32.to_be_bytes());
    assert_invalid(&data, "tile 1 has no tile-part");

    let mut data = fixture("gray_lossless.j2k");
    let sot = first_sot(&data);
    data[sot + 4..sot + 6].copy_from_slice(&1u16.to_be_bytes());
    assert_invalid(&data, "SOT: tile 1 of a grid of 1");
}

#[test]
fn more_tiles_than_a_tile_index_names_are_invalid() {
    let mut data = fixture("gray_lossless.j2k");
    let siz = segment(&data, SIZ);
    data[siz + 6..siz + 10].copy_from_slice(&300_000u32.to_be_bytes());
    data[siz + 22..siz + 26].copy_from_slice(&1u32.to_be_bytes());
    assert_invalid(&data, "300000x1 tiles");
}

#[test]
fn tile_parts_out_of_order_are_invalid() {
    let mut data = fixture("gray_lossless.j2k");
    let sot = first_sot(&data);
    data[sot + 10] = 1;
    assert_invalid(&data, "tile-part 1 of tile 0 where tile-part 0 is next");

    let mut data = fixture("tile_parts.j2k");
    let second = first_sot(&data)
        + 2
        + data[first_sot(&data) + 2..]
            .windows(2)
            .position(|w| w == [0xFF, 0x90])
            .unwrap();
    assert_eq!(data[second + 10..second + 12], [1, 3]);
    data[second + 11] = 1;
    assert_invalid(&data, "tile-part 1 of a tile in 1");
}

fn in_tile_part_header(data: &[u8], tile_part: usize, bytes: &[u8]) -> Vec<u8> {
    let sot = data
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == [0xFF, 0x90])
        .map(|(i, _)| i)
        .nth(tile_part)
        .unwrap();
    let mut patched = [&data[..sot + 12], bytes, &data[sot + 12..]].concat();
    let psot = u32::from_be_bytes(patched[sot + 6..sot + 10].try_into().unwrap());
    patched[sot + 6..sot + 10].copy_from_slice(&(psot + bytes.len() as u32).to_be_bytes());
    patched
}

#[test]
fn a_tile_part_cod_or_qcd_equal_to_the_main_one_changes_nothing() {
    let data = fixture("gray_lossless.j2k");
    let markers = [segment_bytes(&data, COD), segment_bytes(&data, QCD)].concat();
    assert_eq!(
        samples(&in_tile_part_header(&data, 0, &markers)),
        samples(&data)
    );
}

#[test]
fn the_main_and_the_tile_part_cod_are_each_checked() {
    let data = fixture("gray_lossless.j2k");
    let overridden = in_tile_part_header(&data, 0, segment_bytes(&data, COD));
    assert_eq!(samples(&overridden), samples(&data));
    let at = segment(&data, COD);
    let mut bad_order = overridden.clone();
    bad_order[at + 5] = 9;
    assert_invalid(&bad_order, "COD: progression order 9");
    let mut high_throughput = overridden;
    high_throughput[at + 12] |= 0x40;
    assert_unsupported(&high_throughput, "code-block style 0x40");

    let mut tile_cod = segment_bytes(&data, COD).to_vec();
    tile_cod[12] |= 0x40;
    assert_unsupported(
        &in_tile_part_header(&data, 0, &tile_cod),
        "code-block style 0x40",
    );
}

#[test]
fn tile_part_headers_follow_figures_a4_and_a5() {
    let data = fixture("tile_parts.j2k");
    let cod_marker = segment_bytes(&data, COD).to_vec();
    assert_invalid(
        &in_tile_part_header(&data, 1, &cod_marker),
        "marker 0xFF52 in a tile-part header other than the first",
    );
    assert_invalid(
        &in_tile_part_header(&data, 0, &[cod_marker.clone(), cod_marker.clone()].concat()),
        "a second marker 0xFF52",
    );
    assert_invalid(
        &in_tile_part_header(&data, 1, &as_qcc(segment_bytes(&data, QCD), 0)),
        "marker 0xFF5D in a tile-part header other than the first",
    );
    assert_invalid(
        &in_tile_part_header(&data, 1, &as_coc(&cod_marker, 0)),
        "marker 0xFF53 in a tile-part header other than the first",
    );
    assert_invalid(
        &in_tile_part_header(&data, 1, &rgn(0, 0, 3)),
        "marker 0xFF5E in a tile-part header other than the first",
    );
}

#[test]
fn reduce_beyond_the_decomposition_levels_is_invalid() {
    let data = fixture("gray_lossless.j2k");
    let image = j2k::j2k_decode_with_reduce(&data, 2).unwrap();
    let comp = &image.components[0];
    assert_eq!((comp.width, comp.height), (8, 6));
    match j2k::j2k_decode_with_reduce(&data, 3) {
        Err(Jp2Error::InvalidData(msg)) if msg.contains("reduce 3") => {}
        other => panic!("expected InvalidData, got {other:?}"),
    }
}

#[test]
fn invalid_header_values_are_invalid_data() {
    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, COD) + 5;
    data[at] = 5;
    assert_invalid(&data, "progression order 5");

    let mut data = fixture("gray_lossless.j2k");
    let cod = segment(&data, COD);
    data[cod + 6..cod + 8].copy_from_slice(&0u16.to_be_bytes());
    assert_invalid(&data, "zero layers");

    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, COD) + 13;
    data[at] = 2;
    assert_invalid(&data, "wavelet transform 2");

    let mut data = fixture("gray_lossless.j2k");
    let cod = segment(&data, COD);
    data[cod + 10] = 5;
    data[cod + 11] = 5;
    assert_invalid(&data, "code-block size exponents 5 and 5");

    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, SIZ) + 42;
    data[at] = 0;
    assert_invalid(&data, "sub-sampling factor of 0");
}

#[test]
fn truncated_tile_data_is_an_error_at_every_length() {
    let data = fixture("gray_lossless.j2k");
    let sot = first_sot(&data);
    let sod = data.windows(2).rposition(|w| w == [0xFF, 0x93]).unwrap();
    for end in sod + 2..data.len() - 2 {
        let mut cut = data[..end].to_vec();
        cut[sot + 6..sot + 10].copy_from_slice(&((end - sot) as u32).to_be_bytes());
        assert!(
            j2k::j2k_decode(&cut).is_err(),
            "cut at {end} of {}",
            data.len()
        );
    }
}

#[test]
fn psot_past_the_data_is_invalid() {
    let mut data = fixture("gray_lossless.j2k");
    let sot = first_sot(&data);
    let len = data.len() as u32;
    data[sot + 6..sot + 10].copy_from_slice(&len.to_be_bytes());
    assert_invalid(&data, "tile-part length");
}

fn as_qcc(qcd: &[u8], comp: u8) -> Vec<u8> {
    let len = u16::from_be_bytes([qcd[2], qcd[3]]) + 1;
    [
        &QCC.to_be_bytes()[..],
        &len.to_be_bytes(),
        &[comp],
        &qcd[4..],
    ]
    .concat()
}

const NO_EXPONENTS: [u8; 5] = [0xFF, 0x5C, 0x00, 0x03, 0x40];
const NO_EXPONENTS_ERROR: &str = "QCD: 0 exponents for 7 sub-bands";

#[test]
fn qcc_reads_a_component_index_of_two_bytes_from_257_components() {
    let bytes = [0x00, 0x06, 0x01, 0x2C, 0x40, 0x48];
    let mut reader = SliceReader::new(&bytes);
    let (comp, qcc) = read_qcc(&mut reader, 300).unwrap();
    assert_eq!(
        (comp, qcc.quant_style, qcc.stepsizes),
        (300, 0x40, vec![0x48])
    );
    let bytes = [0x00, 0x05, 0x02, 0x40, 0x48];
    let mut reader = SliceReader::new(&bytes);
    let (comp, qcc) = read_qcc(&mut reader, 256).unwrap();
    assert_eq!((comp, qcc.stepsizes), (2, vec![0x48]));
}

#[test]
fn a_main_qcc_overrides_the_main_qcd() {
    let data = fixture("gray_lossless.j2k");
    let good = segment_bytes(&data, QCD);
    let broken = with_segment(&data, QCD, &NO_EXPONENTS);
    assert_invalid(&broken, NO_EXPONENTS_ERROR);
    assert_eq!(
        samples(&insert_before(&broken, QCD, &as_qcc(good, 0))),
        samples(&data)
    );
}

#[test]
fn a_tile_part_qcd_overrides_a_main_qcc() {
    let data = fixture("gray_lossless.j2k");
    let good = segment_bytes(&data, QCD);
    let broken = insert_before(&data, QCD, &as_qcc(&NO_EXPONENTS, 0));
    assert_invalid(&broken, NO_EXPONENTS_ERROR);
    assert_eq!(
        samples(&in_tile_part_header(&broken, 0, good)),
        samples(&data)
    );
}

#[test]
fn a_tile_part_qcc_overrides_the_tile_part_qcd() {
    let data = fixture("gray_lossless.j2k");
    let good = segment_bytes(&data, QCD);
    assert_invalid(
        &in_tile_part_header(&data, 0, &NO_EXPONENTS),
        NO_EXPONENTS_ERROR,
    );
    let markers = [&NO_EXPONENTS[..], &as_qcc(good, 0)].concat();
    assert_eq!(
        samples(&in_tile_part_header(&data, 0, &markers)),
        samples(&data)
    );
}

#[test]
fn a_qcc_coc_or_rgn_outside_the_components_or_repeated_is_invalid() {
    let data = fixture("gray_lossless.j2k");
    let qcd = segment_bytes(&data, QCD);
    let cod = segment_bytes(&data, COD);
    assert_outside_or_repeated_is_invalid(&data, "QCC", |comp| as_qcc(qcd, comp));
    assert_outside_or_repeated_is_invalid(&data, "COC", |comp| as_coc(cod, comp));
    assert_outside_or_repeated_is_invalid(&data, "RGN", |comp| rgn(comp, 0, 3));
}

fn assert_outside_or_repeated_is_invalid(data: &[u8], name: &str, segment: impl Fn(u8) -> Vec<u8>) {
    assert_invalid(
        &insert_before(data, QCD, &segment(1)),
        &format!("{name} for component 1 of 1"),
    );
    let twice = [segment(0), segment(0)].concat();
    let second = format!("a second {name} for component 0");
    assert_invalid(&insert_before(data, QCD, &twice), &second);
    assert_invalid(&in_tile_part_header(data, 0, &twice), &second);
}

#[test]
fn rpcl_and_pcrl_over_a_factor_not_a_power_of_two_are_invalid() {
    let data = fixture("sub_offset_cprl.j2k");
    let at = segment(&data, COD) + 5;
    for order in [2, 3] {
        let mut patched = data.clone();
        patched[at] = order;
        let expected =
            format!("COD: progression order {order} with component 2 sub-sampled by a factor");
        assert_invalid(&patched, &expected);
        let cod = segment_bytes(&patched, COD);
        assert_invalid(&in_tile_part_header(&data, 0, cod), &expected);
    }
    assert!(j2k::j2k_decode(&data).is_ok());
}

fn as_coc(cod: &[u8], comp: u8) -> Vec<u8> {
    let len = u16::from_be_bytes([cod[2], cod[3]]) - 3;
    [
        &COC.to_be_bytes()[..],
        &len.to_be_bytes(),
        &[comp, cod[4] & 0x01],
        &cod[9..],
    ]
    .concat()
}

fn with_byte(segment: &[u8], at: usize, value: u8) -> Vec<u8> {
    let mut patched = segment.to_vec();
    patched[at] = value;
    patched
}

const COD_LEVELS: usize = 9;
const COC_LEVELS: usize = 6;
const THREE_LEVELS_ERROR: &str = "QCD: 7 exponents for 10 sub-bands";

#[test]
fn coc_reads_a_component_index_of_two_bytes_from_257_components() {
    let bytes = [0x00, 0x0A, 0x01, 0x2C, 0x00, 0x03, 0x02, 0x01, 0x05, 0x00];
    let mut reader = SliceReader::new(&bytes);
    let (comp, coc) = read_coc(&mut reader, 300).unwrap();
    assert_eq!(
        (
            comp,
            coc.coding_style,
            coc.style.num_decomp,
            coc.style.cblk_width_exp,
            coc.style.cblk_height_exp,
            coc.style.cblk_style,
            coc.style.transform
        ),
        (300, 0, 3, 2, 1, 5, 0)
    );
    assert_eq!(reader.remaining(), 0);
    let bytes = [
        0x00, 0x0B, 0x02, 0x01, 0x01, 0x04, 0x04, 0x00, 0x01, 0x77, 0x88,
    ];
    let mut reader = SliceReader::new(&bytes);
    let (comp, coc) = read_coc(&mut reader, 256).unwrap();
    assert_eq!((comp, coc.style.precinct_sizes), (2, vec![0x77, 0x88]));
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn a_main_coc_overrides_the_main_cod() {
    let data = fixture("gray_lossless.j2k");
    let good = segment_bytes(&data, COD).to_vec();
    let broken = with_segment(&data, COD, &with_byte(&good, COD_LEVELS, 3));
    assert_invalid(&broken, THREE_LEVELS_ERROR);
    assert_eq!(
        samples(&insert_before(&broken, QCD, &as_coc(&good, 0))),
        samples(&data)
    );
    assert_eq!(
        samples(&in_tile_part_header(&broken, 0, &as_coc(&good, 0))),
        samples(&data)
    );
}

#[test]
fn reduce_beyond_the_levels_of_any_component_is_invalid() {
    let data = fixture("coc.j2k");
    assert!(j2k::j2k_decode_with_reduce(&data, 1).is_ok());
    match j2k::j2k_decode_with_reduce(&data, 2) {
        Err(Jp2Error::InvalidData(msg))
            if msg.contains("reduce 2 is more than the 1 decomposition levels of component 2") => {}
        other => panic!("expected InvalidData, got {other:?}"),
    }
}

#[test]
fn a_tile_part_cod_overrides_a_main_coc() {
    let data = fixture("gray_lossless.j2k");
    let good = segment_bytes(&data, COD).to_vec();
    let broken = insert_before(&data, QCD, &with_byte(&as_coc(&good, 0), COC_LEVELS, 3));
    assert_invalid(&broken, THREE_LEVELS_ERROR);
    assert_eq!(
        samples(&in_tile_part_header(&broken, 0, &good)),
        samples(&data)
    );
}

#[test]
fn a_tile_part_coc_overrides_the_tile_part_cod_in_either_order() {
    let data = fixture("gray_lossless.j2k");
    let good = segment_bytes(&data, COD).to_vec();
    let broken = with_byte(&good, COD_LEVELS, 3);
    assert_invalid(&in_tile_part_header(&data, 0, &broken), THREE_LEVELS_ERROR);
    let coc = as_coc(&good, 0);
    for markers in [[&broken[..], &coc].concat(), [&coc[..], &broken].concat()] {
        assert_eq!(
            samples(&in_tile_part_header(&data, 0, &markers)),
            samples(&data)
        );
    }
}

#[test]
fn a_coc_overrides_only_the_component_it_names() {
    let data = fixture("rgb_lossless.j2k");
    let good = segment_bytes(&data, COD).to_vec();
    let broken = with_byte(&as_coc(&good, 1), COC_LEVELS, 3);
    assert_invalid(&insert_before(&data, QCD, &broken), THREE_LEVELS_ERROR);
    let with_good_first = [as_coc(&good, 0), broken].concat();
    assert_invalid(
        &insert_before(&data, QCD, &with_good_first),
        THREE_LEVELS_ERROR,
    );
    let others = [as_coc(&good, 0), as_coc(&good, 2)].concat();
    assert_eq!(samples(&insert_before(&data, QCD, &others)), samples(&data));
}

#[test]
fn a_tile_part_coc_overrides_only_the_component_it_names() {
    let data = fixture("rgb_lossless.j2k");
    let good = segment_bytes(&data, COD).to_vec();
    let broken = with_byte(&as_coc(&good, 1), COC_LEVELS, 3);
    let with_good_first = [as_coc(&good, 0), broken].concat();
    assert_invalid(
        &in_tile_part_header(&data, 0, &with_good_first),
        THREE_LEVELS_ERROR,
    );
    let others = [as_coc(&good, 0), as_coc(&good, 2)].concat();
    assert_eq!(
        samples(&in_tile_part_header(&data, 0, &others)),
        samples(&data)
    );
}

#[test]
fn an_rgn_shifts_only_the_component_it_names() {
    let data = fixture("rgb_lossless.j2k");
    let past_the_ceiling = [rgn(0, 0, 0), rgn(1, 0, 30)].concat();
    assert_unsupported(
        &insert_before(&data, QCD, &past_the_ceiling),
        "bit-planes; at most 30",
    );
    assert_unsupported(
        &in_tile_part_header(&data, 0, &past_the_ceiling),
        "bit-planes; at most 30",
    );
}

#[test]
fn the_header_alone_keeps_a_coc_or_rgn_that_decoding_refuses_as_it_keeps_such_a_cod() {
    let data = fixture("gray_lossless.j2k");
    let cod = segment_bytes(&data, COD);
    let ht_cod = with_segment(&data, COD, &with_byte(cod, 12, 0x40));
    assert_eq!(
        j2k::j2k_read_header(&ht_cod).unwrap().cod.style.cblk_style,
        0x40
    );
    assert_unsupported(&ht_cod, "COD: code-block style 0x40");

    let ht_coc = insert_before(&data, QCD, &with_byte(&as_coc(cod, 0), 9, 0x40));
    assert_eq!(
        j2k::j2k_read_header(&ht_coc).unwrap().coc[&0]
            .style
            .cblk_style,
        0x40
    );
    assert_unsupported(&ht_coc, "COC: code-block style 0x40");

    let style_1 = insert_before(&data, QCD, &rgn(0, 1, 3));
    assert_eq!(j2k::j2k_read_header(&style_1).unwrap().rgn[&0].style, 1);
    assert_unsupported(&style_1, "RGN: ROI style 1");
}

#[test]
fn each_coc_is_checked_as_cod_is_used_or_not() {
    let data = fixture("gray_lossless.j2k");
    let good = as_coc(segment_bytes(&data, COD), 0);
    let unsupported = [
        (with_byte(&good, 5, 0x02), "COC: coding style 0x02"),
        (with_byte(&good, 9, 0x40), "COC: code-block style 0x40"),
    ];
    let invalid = [
        (
            with_byte(&good, COC_LEVELS, 33),
            "COC: 33 decomposition levels",
        ),
        (
            with_byte(&with_byte(&good, 7, 5), 8, 5),
            "COC: code-block size exponents 5 and 5",
        ),
        (with_byte(&good, 10, 2), "COC: wavelet transform 2"),
    ];
    for (bad, named) in &unsupported {
        let in_main = insert_before(&data, QCD, bad);
        assert_unsupported(&in_main, named);
        assert_unsupported(&in_tile_part_header(&in_main, 0, &good), named);
        assert_unsupported(&in_tile_part_header(&data, 0, bad), named);
    }
    for (bad, named) in &invalid {
        let in_main = insert_before(&data, QCD, bad);
        assert_invalid(&in_main, named);
        assert_invalid(&in_tile_part_header(&in_main, 0, &good), named);
        assert_invalid(&in_tile_part_header(&data, 0, bad), named);
    }
}

#[test]
fn coc_precinct_sizes_are_checked_as_cod_s_are() {
    let data = fixture("gray_lossless.j2k");
    let good = as_coc(segment_bytes(&data, COD), 0);
    let with_precincts = |sizes: &[u8]| {
        let len = u16::from_be_bytes([good[2], good[3]]) + sizes.len() as u16;
        let mut coc = [&good[..2], &len.to_be_bytes(), &good[4..], sizes].concat();
        coc[5] = 0x01;
        coc
    };
    assert_eq!(
        samples(&insert_before(&data, QCD, &with_precincts(&[0xFF; 3]))),
        samples(&data)
    );
    assert_invalid(
        &insert_before(&data, QCD, &with_precincts(&[0x00, 0xFF, 0xF0])),
        "COC: a precinct exponent of 0 at resolution 2",
    );
    assert_invalid(
        &insert_before(&data, QCD, &with_precincts(&[0xFF, 0xFF])),
        "COC of 11 bytes cannot hold 3 precinct sizes",
    );
}

#[test]
fn the_colour_transform_over_components_of_differing_transforms_is_invalid() {
    let data = fixture("rgb_lossless.j2k");
    let irreversible = with_byte(&as_coc(segment_bytes(&data, COD), 1), 10, 0);
    let steps: Vec<u8> = [0x48u8, 0x00].repeat(7);
    let qcc = [&QCC.to_be_bytes()[..], &[0x00, 0x12, 0x01, 0x42], &steps].concat();
    assert_invalid(
        &insert_before(&data, QCD, &[irreversible, qcc].concat()),
        "the colour transform over components of differing wavelet transforms",
    );
}

#[test]
fn the_main_header_keeps_its_coc_and_rgn_markers() {
    let data = fixture("gray_lossless.j2k");
    let coc = with_byte(&as_coc(segment_bytes(&data, COD), 0), 9, 0x05);
    let header =
        j2k::j2k_read_header(&insert_before(&data, QCD, &[coc, rgn(0, 0, 4)].concat())).unwrap();
    assert_eq!(header.coc.keys().copied().collect::<Vec<_>>(), [0]);
    assert_eq!(header.coc[&0].style.cblk_style, 0x05);
    assert_eq!(header.rgn.get(&0).map(|rgn| rgn.shift), Some(4));
}

fn rgn(comp: u8, style: u8, shift: u8) -> Vec<u8> {
    [&RGN.to_be_bytes()[..], &[0x00, 0x05, comp, style, shift]].concat()
}

#[test]
fn rgn_reads_a_component_index_of_two_bytes_from_257_components() {
    let bytes = [0x00, 0x06, 0x01, 0x2C, 0x00, 0x09];
    let mut reader = SliceReader::new(&bytes);
    assert_eq!(
        read_rgn(&mut reader, 300).unwrap(),
        (300, RgnMarker { style: 0, shift: 9 })
    );
    let bytes = [0x00, 0x05, 0x02, 0x00, 0x07];
    let mut reader = SliceReader::new(&bytes);
    assert_eq!(
        read_rgn(&mut reader, 256).unwrap(),
        (2, RgnMarker { style: 0, shift: 7 })
    );
}

#[test]
fn an_rgn_of_another_length_or_style_is_refused() {
    let bytes = [0x00, 0x06, 0x02, 0x00, 0x07, 0x00];
    match read_rgn(&mut SliceReader::new(&bytes), 256) {
        Err(Jp2Error::InvalidData(msg)) if msg.contains("RGN of 6 bytes") => {}
        other => panic!("expected InvalidData, got {other:?}"),
    }
    let data = fixture("gray_lossless.j2k");
    assert_unsupported(&insert_before(&data, QCD, &rgn(0, 1, 3)), "ROI style 1");
    assert_unsupported(&in_tile_part_header(&data, 0, &rgn(0, 2, 3)), "ROI style 2");
}

#[test]
fn a_tile_part_rgn_overrides_the_main_one() {
    let data = fixture("roi_maxshift.j2k");
    let expected = samples(&data);
    let without = with_segment(&data, RGN, &[]);
    assert_invalid(&without, "zero bit-planes in a sub-band of 8");
    assert_eq!(
        samples(&in_tile_part_header(&without, 0, &rgn(0, 0, 7))),
        expected
    );
    let wrong = with_segment(&data, RGN, &rgn(0, 0, 3));
    assert_eq!(
        samples(&in_tile_part_header(&wrong, 0, &rgn(0, 0, 7))),
        expected
    );
    assert_invalid(
        &in_tile_part_header(&data, 0, &rgn(0, 0, 0)),
        "zero bit-planes in a sub-band of 8",
    );
}

#[test]
fn a_shift_past_the_bit_plane_ceiling_is_refused() {
    let data = fixture("gray_lossless.j2k");
    assert_unsupported(
        &insert_before(&data, QCD, &rgn(0, 0, 30)),
        "bit-planes; at most 30",
    );
}

fn poc(changes: &[(u8, u8, u16, u8, u8, u8)]) -> Vec<u8> {
    let mut bytes = POC.to_be_bytes().to_vec();
    bytes.extend_from_slice(&(2 + 7 * changes.len() as u16).to_be_bytes());
    for &(rs, cs, lye, re, ce, order) in changes {
        bytes.extend_from_slice(&[rs, cs]);
        bytes.extend_from_slice(&lye.to_be_bytes());
        bytes.extend_from_slice(&[re, ce, order]);
    }
    bytes
}

#[test]
fn a_tile_part_poc_overrides_the_main_poc() {
    let data = fixture("poc_tiles.j2k");
    let main = insert_before(&data, SOT, &poc(&[(0, 0, 3, 3, 3, 0)]));
    assert_eq!(samples(&main), samples(&data));
}

#[test]
fn the_main_poc_overrides_a_tile_part_cod() {
    let data = fixture("poc_main.j2k");
    let cod = with_byte(segment_bytes(&data, COD), 5, 4);
    assert_eq!(
        samples(&in_tile_part_header(&data, 0, &cod)),
        samples(&data)
    );
}

#[test]
fn a_poc_in_a_later_tile_part_needs_one_in_the_first() {
    let data = fixture("tile_parts.j2k");
    assert_invalid(
        &in_tile_part_header(&data, 1, &poc(&[(0, 0, 1, 3, 1, 0)])),
        "POC in tile-part 1 of tile 0 whose first tile-part has none",
    );
}

#[test]
fn one_poc_per_header() {
    let data = fixture("tile_parts.j2k");
    let segment = poc(&[(0, 0, 1, 3, 1, 0)]);
    let twice = [segment.clone(), segment.clone()].concat();
    assert_invalid(
        &insert_before(&data, SOT, &twice),
        "a second POC in the main header",
    );
    assert_invalid(
        &in_tile_part_header(&data, 0, &twice),
        "a second POC in a tile-part header",
    );
    let first_and_second =
        in_tile_part_header(&in_tile_part_header(&data, 0, &segment), 1, &segment);
    assert_eq!(samples(&first_and_second), samples(&data));
}

#[test]
fn poc_values_outside_table_a32_are_invalid() {
    let data = fixture("rgb_lossless.j2k");
    let unused = fixture("poc_overlap.j2k");
    for (change, expected) in [
        ((0, 0, 1, 3, 3, 5), "POC: progression order 5"),
        ((1, 0, 1, 1, 3, 0), "POC: resolution levels 1 to 1"),
        ((33, 0, 1, 34, 3, 0), "POC: resolution levels 33 to 34"),
        ((0, 0, 1, 34, 3, 0), "POC: resolution levels 0 to 34"),
        ((0, 0, 0, 3, 3, 0), "POC: a change ending before layer 0"),
        ((0, 2, 1, 3, 2, 0), "POC: components 2 to 2"),
    ] {
        assert_invalid(&insert_before(&data, SOT, &poc(&[change])), expected);
        assert_invalid(
            &in_tile_part_header(&data, 0, &poc(&[(0, 0, 1, 3, 3, 0), change])),
            expected,
        );
        assert_invalid(&insert_before(&unused, SOT, &poc(&[change])), expected);
    }
    let mut short = poc(&[(0, 0, 1, 3, 3, 0)]);
    short[3] -= 1;
    short.pop();
    assert_invalid(
        &insert_before(&data, SOT, &short),
        "POC of 8 bytes with changes of 7",
    );
    assert_invalid(
        &insert_before(&data, SIZ, &poc(&[(0, 0, 1, 3, 3, 0)])),
        "POC before SIZ",
    );
}

#[test]
fn a_poc_in_rpcl_or_pcrl_over_a_factor_not_a_power_of_two_is_invalid() {
    let data = fixture("sub_offset_cprl.j2k");
    for order in [2, 3] {
        assert_invalid(
            &insert_before(&data, SOT, &poc(&[(0, 0, 1, 3, 3, order)])),
            &format!("POC: progression order {order} with component 2 sub-sampled by a factor"),
        );
    }
    assert!(j2k::j2k_decode(&insert_before(&data, SOT, &poc(&[(0, 0, 1, 3, 3, 4)]))).is_ok());
}

#[test]
fn a_poc_component_end_of_0_is_256() {
    let data = fixture("rgb_lossless.j2k");
    assert_eq!(
        samples(&insert_before(&data, SOT, &poc(&[(0, 0, 1, 3, 0, 1)]))),
        samples(&data)
    );
}

#[test]
fn poc_reads_component_indices_of_two_bytes_from_257_components() {
    let bytes = [
        0x00, 0x0B, 0x01, 0x01, 0x2C, 0x00, 0x02, 0x03, 0x01, 0x2D, 0x04,
    ];
    let mut reader = SliceReader::new(&bytes);
    assert_eq!(
        read_poc(&mut reader, 300).unwrap(),
        PocMarker {
            changes: vec![PocChange {
                res_start: 1,
                comp_start: 300,
                layer_end: 2,
                res_end: 3,
                comp_end: 301,
                order: 4,
            }]
        }
    );
    let bytes = [0x00, 0x09, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x02];
    let mut reader = SliceReader::new(&bytes);
    assert_eq!(read_poc(&mut reader, 3).unwrap().changes[0].comp_end, 256);
}

#[test]
fn packets_outside_every_volume_are_absent() {
    let data = fixture("gray_lossless.j2k");
    let at = segment(&data, COD);
    assert_eq!(data[at + 6..at + 8], [0, 1]);
    let mut layers = data.clone();
    layers[at + 6..at + 8].copy_from_slice(&u16::MAX.to_be_bytes());
    assert_invalid(&layers, "196605 packets cannot fit in a tile body");
    let covered = insert_before(&layers, SOT, &poc(&[(0, 0, 1, 33, 1, 0)]));
    assert_eq!(samples(&covered), samples(&data));
}

fn poc_wide(changes: &[(u8, u16, u16, u8, u16, u8)]) -> Vec<u8> {
    let mut bytes = POC.to_be_bytes().to_vec();
    bytes.extend_from_slice(&(2 + 9 * changes.len() as u16).to_be_bytes());
    for &(rs, cs, lye, re, ce, order) in changes {
        bytes.push(rs);
        bytes.extend_from_slice(&cs.to_be_bytes());
        bytes.extend_from_slice(&lye.to_be_bytes());
        bytes.push(re);
        bytes.extend_from_slice(&ce.to_be_bytes());
        bytes.push(order);
    }
    bytes
}

fn with_components(data: &[u8], count: u16) -> Vec<u8> {
    let mut siz = j2k::j2k_read_header(data).unwrap().siz;
    siz.num_comps = count;
    siz.comps = vec![siz.comps[0].clone(); count as usize];
    with_siz(data, &siz)
}

fn poc_error(data: &[u8]) -> Option<String> {
    match j2k::j2k_decode(data) {
        Err(Jp2Error::InvalidData(msg)) if msg.starts_with("POC") => Some(msg),
        _ => None,
    }
}

#[test]
fn a_poc_component_end_past_16384_is_invalid() {
    let wide = with_components(&fixture("gray_lossless.j2k"), 300);
    assert_eq!(
        poc_error(&insert_before(
            &wide,
            SOT,
            &poc_wide(&[(0, 0, 1, 1, 16_385, 0)])
        )),
        Some("POC: components 0 to 16385".to_string())
    );
    assert_eq!(
        poc_error(&insert_before(
            &wide,
            SOT,
            &poc_wide(&[(0, 0, 1, 1, 16_384, 0)])
        )),
        None
    );
}

#[test]
fn a_two_byte_poc_component_end_of_0_is_256() {
    let wide = with_components(&fixture("gray_lossless.j2k"), 300);
    assert_eq!(
        poc_error(&insert_before(&wide, SOT, &poc_wide(&[(0, 0, 1, 1, 0, 0)]))),
        None
    );
    let bytes = [
        0x00, 0x0B, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00,
    ];
    let mut reader = SliceReader::new(&bytes);
    assert_eq!(read_poc(&mut reader, 300).unwrap().changes[0].comp_end, 256);
}

#[test]
fn a_poc_of_no_changes_is_invalid() {
    let data = fixture("rgb_lossless.j2k");
    assert_invalid(
        &insert_before(&data, SOT, &[0xFF, 0x5F, 0x00, 0x02]),
        "POC of 2 bytes with changes of 7",
    );
}

fn tile_parts(data: &[u8]) -> Vec<usize> {
    let mut parts = Vec::new();
    let mut at = first_sot(data);
    while data[at..at + 2] == [0xFF, 0x90] {
        parts.push(at);
        at += u32::from_be_bytes(data[at + 6..at + 10].try_into().unwrap()) as usize;
    }
    parts
}

fn ending_at(data: &[u8], end: usize) -> Vec<u8> {
    let parts = tile_parts(data);
    let last = *parts.iter().rfind(|&&p| p < end).unwrap();
    let mut cut = [&data[..end], &[0xFF, 0xD9][..]].concat();
    cut[last + 6..last + 10].copy_from_slice(&((end - last) as u32).to_be_bytes());
    cut
}

fn without_last_tile_part(data: &[u8]) -> Vec<u8> {
    let parts = tile_parts(data);
    let last = *parts.last().unwrap();
    let tile = &data[last + 4..last + 6];
    let mut cut = [&data[..last], &[0xFF, 0xD9][..]].concat();
    for &part in &parts[..parts.len() - 1] {
        if &data[part + 4..part + 6] == tile {
            cut[part + 11] -= 1;
        }
    }
    cut
}

#[test]
fn a_poc_tile_whose_body_ends_between_packets_reads_the_rest_as_empty() {
    let data = fixture("poc_main.j2k");
    let changes = j2k::j2k_read_header(&data).unwrap().poc.unwrap().changes;
    assert_eq!(changes.len(), 2);
    let first = &changes[0];
    let first_alone = with_segment(
        &data,
        POC,
        &poc(&[(
            first.res_start,
            first.comp_start as u8,
            first.layer_end,
            first.res_end,
            first.comp_end as u8,
            first.order,
        )]),
    );
    let incomplete = without_last_tile_part(&data);
    assert_eq!(
        samples(&incomplete),
        samples(&without_last_tile_part(&first_alone))
    );
    assert_ne!(samples(&incomplete), samples(&data));
}

#[test]
fn a_poc_tile_whose_body_ends_inside_a_packet_is_refused() {
    let data = fixture("poc_main.j2k");
    let last = *tile_parts(&data).last().unwrap();
    let middle = last + (data.len() - 2 - last) / 2;
    assert_invalid(&ending_at(&data, middle), "runs past the tile data");
}

#[test]
fn a_tile_without_poc_whose_body_ends_early_is_refused() {
    let data = fixture("tile_parts.j2k");
    assert!(matches!(
        j2k::j2k_decode(&without_last_tile_part(&data)),
        Err(Jp2Error::OutOfBounds { .. })
    ));
}

#[test]
fn a_poc_may_describe_more_packets_than_the_tile_body_holds() {
    let data = fixture("gray_lossless.j2k");
    let at = segment(&data, COD);
    let mut layers = data.clone();
    layers[at + 6..at + 8].copy_from_slice(&u16::MAX.to_be_bytes());
    let described = insert_before(&layers, SOT, &poc(&[(0, 0, u16::MAX, 33, 1, 0)]));
    assert_eq!(samples(&described), samples(&data));
}

fn packed(code: u16, index: u8, headers: &[u8]) -> Vec<u8> {
    let mut bytes = code.to_be_bytes().to_vec();
    bytes.extend_from_slice(&(3 + headers.len() as u16).to_be_bytes());
    bytes.push(index);
    bytes.extend_from_slice(headers);
    bytes
}

fn main_header_segments(data: &[u8], code: u16) -> Vec<usize> {
    segments_from(data, 2, SOT)
        .filter(|&at| code_at(data, at) == code)
        .collect()
}

fn tile_part_segments(data: &[u8], tile_part: usize, code: u16) -> Vec<usize> {
    segments_from(data, tile_parts(data)[tile_part] + 12, SOD)
        .filter(|&at| code_at(data, at) == code)
        .collect()
}

fn without_tile_part_segments(data: &[u8], tile_part: usize, code: u16) -> Vec<u8> {
    let sot = tile_parts(data)[tile_part];
    let mut kept = data.to_vec();
    let mut removed = 0;
    for at in tile_part_segments(data, tile_part, code).into_iter().rev() {
        let len = segment_len(data, at);
        kept.drain(at..at + len);
        removed += len;
    }
    let psot = u32::from_be_bytes(kept[sot + 6..sot + 10].try_into().unwrap());
    kept[sot + 6..sot + 10].copy_from_slice(&(psot - removed as u32).to_be_bytes());
    kept
}

#[test]
fn a_codestream_with_ppm_and_ppt_is_invalid() {
    let data = fixture("ppm.j2k");
    let both = in_tile_part_header(&data, 0, &packed(PPT, 0, &[0x00]));
    assert_invalid(&both, "PPT in a codestream whose main header has PPM");
}

#[test]
fn a_second_ppm_of_one_index_is_invalid() {
    let mut data = fixture("ppm.j2k");
    let at = main_header_segments(&data, PPM)[1];
    assert_eq!(data[at + 4], 2);
    data[at + 4] = 0;
    assert_invalid(&data, "a second PPM with Zppm 0");
}

#[test]
fn a_second_ppt_of_one_index_in_one_header_is_invalid() {
    let mut data = fixture("ppt.j2k");
    let at = tile_part_segments(&data, 0, PPT);
    assert_eq!((data[at[0] + 4], data[at[1] + 4]), (1, 0));
    data[at[1] + 4] = 1;
    assert_invalid(&data, "a second PPT with Zppt 1 in a tile-part header");
}

#[test]
fn ppt_indices_count_within_their_own_header() {
    let data = fixture("ppt.j2k");
    let mut renumbered = data.clone();
    let at = tile_part_segments(&data, 1, PPT);
    assert_eq!((data[at[0] + 4], data[at[1] + 4]), (3, 2));
    renumbered[at[0] + 4] = 1;
    renumbered[at[1] + 4] = 0;
    assert_eq!(samples(&renumbered), samples(&data));
}

#[test]
fn ppm_and_ppt_without_a_byte_after_their_index_are_invalid() {
    let data = fixture("gray_lossless.j2k");
    let empty = [PPM.to_be_bytes(), [0x00, 0x03]].concat();
    assert_invalid(
        &insert_before(&data, SOT, &[empty.as_slice(), &[0]].concat()),
        "PPM of 3 bytes",
    );
    let empty = [PPT.to_be_bytes(), [0x00, 0x03]].concat();
    assert_invalid(
        &in_tile_part_header(&data, 0, &[empty.as_slice(), &[0]].concat()),
        "PPT of 3 bytes",
    );
}

fn ppm_series(data: &[u8]) -> Vec<u8> {
    let mut segments: Vec<(u8, &[u8])> = main_header_segments(data, PPM)
        .into_iter()
        .map(|at| (data[at + 4], &data[at + 5..at + segment_len(data, at)]))
        .collect();
    segments.sort();
    segments
        .into_iter()
        .flat_map(|(_, bytes)| bytes.to_vec())
        .collect()
}

fn ppm_entry_ends(series: &[u8]) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut at = 0;
    while at < series.len() {
        at += 4 + u32::from_be_bytes(series[at..at + 4].try_into().unwrap()) as usize;
        ends.push(at);
    }
    ends
}

fn with_ppm(data: &[u8], pieces: &[&[u8]]) -> Vec<u8> {
    let mut kept = data.to_vec();
    for at in main_header_segments(data, PPM).into_iter().rev() {
        kept.drain(at..at + segment_len(data, at));
    }
    let segments: Vec<u8> = pieces
        .iter()
        .enumerate()
        .flat_map(|(index, piece)| packed(PPM, index as u8, piece))
        .collect();
    insert_before(&kept, SOT, &segments)
}

#[test]
fn ppm_without_the_headers_of_a_tile_part_is_invalid() {
    let data = fixture("ppm.j2k");
    let series = ppm_series(&data);
    let ends = ppm_entry_ends(&series);
    assert_eq!((ends.len(), ends[11]), (12, series.len()));
    assert_eq!(samples(&with_ppm(&data, &[&series])), samples(&data));
    assert_invalid(
        &with_ppm(&data, &[&series[..ends[10]]]),
        "PPM: no Nppm for tile-part 11 of the codestream",
    );
}

#[test]
fn a_ppm_segment_that_ends_inside_an_nppm_is_invalid() {
    let data = fixture("ppm.j2k");
    let series = ppm_series(&data);
    let entry = ppm_entry_ends(&series)[0];
    for after in [entry, entry + 4] {
        let cut = with_ppm(&data, &[&series[..after], &series[after..]]);
        assert_eq!(samples(&cut), samples(&data));
    }
    let inside = entry + 2;
    assert_invalid(
        &with_ppm(&data, &[&series[..inside], &series[inside..]]),
        "PPM: the segment with Zppm 0 ends inside an Nppm",
    );
}

#[test]
fn ppm_bytes_after_the_last_entry_that_make_no_entry_are_invalid() {
    let data = fixture("ppm.j2k");
    let series = ppm_series(&data);
    assert_invalid(
        &with_ppm(&data, &[&series, &[0, 0]]),
        "PPM: the segment with Zppm 1 ends inside an Nppm",
    );
    assert_invalid(
        &with_ppm(&data, &[&series, &[0, 0, 0, 10, 0x80, 0x80]]),
        "PPM: Nppm of 10 bytes in entry 12 runs past the PPM data",
    );
    let data = fixture("gray_lossless.j2k");
    assert_invalid(
        &insert_before(&data, SOT, &packed(PPM, 0, &[0, 0, 0, 9, 0x80])),
        "PPM: Nppm of 9 bytes in entry 0 runs past the PPM data",
    );
}

#[test]
fn ppm_entries_after_the_last_tile_part_are_ignored() {
    let data = fixture("ppm.j2k");
    let extra = insert_before(&data, SOT, &packed(PPM, 9, &[0, 0, 0, 1, 0x00]));
    assert_eq!(samples(&extra), samples(&data));
}

#[test]
fn packet_headers_that_end_before_the_last_packet_are_invalid() {
    let data = fixture("ppt.j2k");
    let short = without_tile_part_segments(&data, 2, PPT);
    assert_invalid(
        &short,
        "the packet headers end before packet 18 of the tile",
    );
}

#[test]
fn the_packet_count_is_bounded_by_the_bytes_of_the_packed_headers() {
    let data = fixture("ppt.j2k");
    let mut few = data.clone();
    for part in 0..3 {
        few = without_tile_part_segments(&few, part, PPT);
    }
    let few = in_tile_part_header(&few, 0, &packed(PPT, 0, &[0x00, 0x00]));
    assert_invalid(&few, "27 packets cannot fit in packet headers of 2 bytes");
}

#[test]
fn ppt_after_tile_parts_whose_data_holds_their_headers_is_invalid() {
    let data = fixture("ppt.j2k");
    let late = without_tile_part_segments(&data, 0, PPT);
    assert_invalid(
        &late,
        "PPT in tile-part 1 of tile 0 whose earlier tile-parts carry their packet headers in \
         their data",
    );
}

#[test]
fn a_poc_tile_whose_data_ends_before_its_packed_headers_do_is_invalid() {
    let data = fixture("ppt_poc.j2k");
    let parts = tile_parts(&data);
    let body = parts[1] - 4;
    assert_eq!(data[body - 2..body], [0xFF, 0x93]);
    let mut cut = [&data[..body], &data[parts[1]..]].concat();
    let psot = u32::from_be_bytes(cut[parts[0] + 6..parts[0] + 10].try_into().unwrap());
    cut[parts[0] + 6..parts[0] + 10].copy_from_slice(&(psot - 4).to_be_bytes());
    assert_invalid(
        &cut,
        "code-block contribution of 4 bytes runs past the tile data",
    );
}

#[test]
fn a_poc_tile_whose_packed_headers_end_inside_a_packet_is_refused() {
    let data = fixture("ppt_poc.j2k");
    let at = tile_part_segments(&data, 0, PPT)[1];
    assert_eq!(data[at + 4], 0);
    let headers = &data[at + 5..at + 5 + 6];
    assert_eq!(headers, [0x80, 0x80, 0x80, 0x80, 0xD2, 0x00]);
    let mut bare = without_tile_part_segments(&data, 1, PPT);
    bare = without_tile_part_segments(&bare, 0, PPT);
    let whole = in_tile_part_header(&bare, 0, &packed(PPT, 0, headers));
    assert!(j2k::j2k_decode(&whole).is_ok());
    let cut = in_tile_part_header(&bare, 0, &packed(PPT, 0, &headers[..5]));
    assert!(matches!(
        j2k::j2k_decode(&cut),
        Err(Jp2Error::OutOfBounds { .. })
    ));
}
