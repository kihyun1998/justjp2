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
        num_decomp: 5,
        cblk_width_exp: 4,
        cblk_height_exp: 4,
        cblk_style: 0,
        transform: 1,
        precinct_sizes: Vec::new(),
    };
    let mut writer = VecWriter::new();
    write_cod(&mut writer, &cod);
    let bytes = writer.into_vec();

    let mut reader = SliceReader::new(&bytes[2..]);
    let parsed = read_cod(&mut reader).unwrap();

    assert_eq!(parsed.num_decomp, 5);
    assert_eq!(parsed.transform, 1);
    assert_eq!(parsed.num_layers, 1);
    assert_eq!(parsed.cblk_width_exp, 4);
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
            SizComp { precision: 7, dx: 1, dy: 1 },
            SizComp { precision: 7, dx: 1, dy: 1 },
            SizComp { precision: 7, dx: 1, dy: 1 },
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
        num_decomp: 3,
        cblk_width_exp: 3,
        cblk_height_exp: 3,
        cblk_style: 0,
        transform: 0,
        precinct_sizes: vec![0x44, 0x55, 0x66, 0x77],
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
    assert_eq!(parsed.num_decomp, 3);
    assert_eq!(parsed.cblk_width_exp, 3);
    assert_eq!(parsed.cblk_height_exp, 3);
    assert_eq!(parsed.transform, 0);
    assert_eq!(parsed.precinct_sizes, [0x44, 0x55, 0x66, 0x77]);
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
        width: 64, height: 64,
        x_offset: 0, y_offset: 0,
        tile_width: 64, tile_height: 64,
        tile_x_offset: 0, tile_y_offset: 0,
        num_comps: 1,
        comps: vec![SizComp { precision: 7, dx: 1, dy: 1 }], // 8-bit unsigned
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

fn segment(data: &[u8], code: u16) -> usize {
    let mut pos = 2;
    loop {
        let found = u16::from_be_bytes([data[pos], data[pos + 1]]);
        if found == code {
            return pos;
        }
        assert_ne!(found, SOT, "marker 0x{code:04X} not in the main header");
        pos += 2 + u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
    }
}

fn insert_before(data: &[u8], code: u16, bytes: &[u8]) -> Vec<u8> {
    let at = segment(data, code);
    [&data[..at], bytes, &data[at..]].concat()
}

fn first_sot(data: &[u8]) -> usize {
    data.windows(2).position(|w| w == [0xFF, 0x90]).unwrap()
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
    let (samples, info) = j2k::j2k_decode(&fixture("gray_lossless.j2k")).unwrap();
    assert_eq!(
        (info[0].width, info[0].height, samples[0].len()),
        (29, 23, 29 * 23)
    );
}

#[test]
fn informational_markers_are_skipped() {
    let original = j2k::j2k_decode(&fixture("gray_lossless.j2k")).unwrap().0;
    for code in [COM, TLM, PLM, CRG] {
        let mut bytes = code.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0x00, 0x04, 0xAB, 0xCD]);
        let data = insert_before(&fixture("gray_lossless.j2k"), QCD, &bytes);
        let decoded = j2k::j2k_decode(&data).unwrap().0;
        assert_eq!(decoded, original, "marker 0x{code:04X}");
    }
}

#[test]
fn markers_that_change_decoding_are_refused() {
    for (code, named) in [
        (COC, "COC"),
        (QCC, "QCC"),
        (RGN, "RGN"),
        (POC, "POC"),
        (PPM, "PPM"),
        (0xFF50, "0xFF50"),
    ] {
        let mut bytes = code.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0x00, 0x04, 0x00, 0x00]);
        let data = insert_before(&fixture("gray_lossless.j2k"), QCD, &bytes);
        assert_unsupported(&data, named);
    }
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
    let len = u16::from_be_bytes([data[cod + 2], data[cod + 3]]) as usize;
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
    assert_eq!(
        j2k::j2k_decode(&patched).unwrap().0,
        j2k::j2k_decode(&data).unwrap().0
    );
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
fn image_geometry_not_read_is_refused() {
    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, SIZ) + 41;
    data[at] = 2;
    assert_unsupported(&data, "sub-sampled component 0");

    let mut data = fixture("gray_lossless.j2k");
    let siz = segment(&data, SIZ);
    data[siz + 14..siz + 18].copy_from_slice(&1u32.to_be_bytes());
    data[siz + 30..siz + 34].copy_from_slice(&1u32.to_be_bytes());
    assert_unsupported(&data, "image offset");

    let mut data = fixture("gray_lossless.j2k");
    let at = segment(&data, SIZ) + 40;
    data[at] = 30;
    assert_unsupported(&data, "precision 31");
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

    let from_original = j2k::j2k_decode(&original).unwrap().0;
    let from_expounded = j2k::j2k_decode(&expounded).unwrap().0;
    let from_derived = j2k::j2k_decode(&derived).unwrap().0;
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
    let cod = segment(&data, COD);
    let cod_len = 2 + u16::from_be_bytes([data[cod + 2], data[cod + 3]]) as usize;
    let qcd = segment(&data, QCD);
    let qcd_len = 2 + u16::from_be_bytes([data[qcd + 2], data[qcd + 3]]) as usize;
    let markers = [&data[cod..cod + cod_len], &data[qcd..qcd + qcd_len]].concat();
    assert_eq!(
        j2k::j2k_decode(&in_tile_part_header(&data, 0, &markers))
            .unwrap()
            .0,
        j2k::j2k_decode(&data).unwrap().0
    );
}

#[test]
fn tile_part_headers_follow_figures_a4_and_a5() {
    let data = fixture("tile_parts.j2k");
    let cod = segment(&data, COD);
    let cod_marker =
        data[cod..cod + 2 + u16::from_be_bytes([data[cod + 2], data[cod + 3]]) as usize].to_vec();
    assert_invalid(
        &in_tile_part_header(&data, 1, &cod_marker),
        "marker 0xFF52 in a tile-part header other than the first",
    );
    assert_invalid(
        &in_tile_part_header(&data, 0, &[cod_marker.clone(), cod_marker].concat()),
        "a second marker 0xFF52",
    );
    for (code, named) in [
        (COC, "0xFF53"),
        (QCC, "0xFF5D"),
        (RGN, "0xFF5E"),
        (POC, "0xFF5F"),
        (PPT, "0xFF61"),
    ] {
        let mut bytes = code.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[0x00, 0x04, 0x00, 0x00]);
        assert_unsupported(&in_tile_part_header(&data, 0, &bytes), named);
    }
}

#[test]
fn reduce_beyond_the_decomposition_levels_is_invalid() {
    let data = fixture("gray_lossless.j2k");
    let (_, info) = j2k::j2k_decode_with_reduce(&data, 2).unwrap();
    assert_eq!((info[0].width, info[0].height), (8, 6));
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
