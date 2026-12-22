/// Phase 10: JP2 File Format tests
use justjp2::jp2_box::*;
use justjp2::stream::{SliceReader, VecWriter};
use justjp2::ColorSpec;

// ── Box header tests ──

#[test]
fn read_signature_box() {
    // Build a JP signature box: length=12, type=JP, data=signature
    let mut w = VecWriter::new();
    w.write_u32_be(12); // LBox = 12
    w.write_u32_be(JP2_JP); // TBox
    w.write_u32_be(JP2_SIGNATURE); // content

    let data = w.into_vec();
    let mut reader = SliceReader::new(&data);
    let header = read_box_header(&mut reader).unwrap();

    assert_eq!(header.box_type, JP2_JP);
    assert_eq!(header.length, 12);
    assert_eq!(header.header_size, 8);

    let sig = reader.read_u32_be().unwrap();
    assert_eq!(sig, JP2_SIGNATURE);
}

#[test]
fn read_ftyp_box() {
    let mut w = VecWriter::new();
    // FTYP box: header(8) + brand(4) + MinVer(4) + CL(4) = 20
    w.write_u32_be(20);
    w.write_u32_be(JP2_FTYP);
    w.write_u32_be(JP2_BRAND); // brand
    w.write_u32_be(0); // MinVersion
    w.write_u32_be(JP2_BRAND); // compatibility

    let data = w.into_vec();
    let mut reader = SliceReader::new(&data);
    let header = read_box_header(&mut reader).unwrap();

    assert_eq!(header.box_type, JP2_FTYP);
    assert_eq!(header.length, 20);

    let brand = reader.read_u32_be().unwrap();
    assert_eq!(brand, JP2_BRAND);
    let min_ver = reader.read_u32_be().unwrap();
    assert_eq!(min_ver, 0);
    let compat = reader.read_u32_be().unwrap();
    assert_eq!(compat, JP2_BRAND);
}

#[test]
fn read_ihdr_box() {
    let mut w = VecWriter::new();
    write_box_header(&mut w, JP2_IHDR, 14);
    let ihdr = IhdrBox {
        height: 480,
        width: 640,
        num_comps: 3,
        bpc: 7, // 8 bits unsigned = (8-1) = 7
        compression: 7,
        unk_colorspace: 0,
        ipr: 0,
    };
    write_ihdr(&mut w, &ihdr);

    let data = w.into_vec();
    let mut reader = SliceReader::new(&data);
    let header = read_box_header(&mut reader).unwrap();
    assert_eq!(header.box_type, JP2_IHDR);

    let parsed = read_ihdr(&mut reader).unwrap();
    assert_eq!(parsed.height, 480);
    assert_eq!(parsed.width, 640);
    assert_eq!(parsed.num_comps, 3);
    assert_eq!(parsed.bpc, 7);
    assert_eq!(parsed.compression, 7);
}

#[test]
fn read_colr_box_enum() {
    let mut w = VecWriter::new();
    let payload_len = 7u64; // method(1) + prec(1) + approx(1) + enum_cs(4)
    write_box_header(&mut w, JP2_COLR, payload_len);
    write_colr(&mut w, &ColorSpec::Enumerated(CS_SRGB));

    let data = w.into_vec();
    let mut reader = SliceReader::new(&data);
    let header = read_box_header(&mut reader).unwrap();
    assert_eq!(header.box_type, JP2_COLR);

    let content_len = header.length as usize - header.header_size as usize;
    let body = reader.read_bytes(content_len).unwrap();
    assert_eq!(
        read_colr(body).unwrap(),
        Some(ColorSpec::Enumerated(CS_SRGB))
    );
}

#[test]
fn write_read_box_roundtrip() {
    // Normal header
    let mut w = VecWriter::new();
    write_box_header(&mut w, JP2_IHDR, 14);
    let data = w.into_vec();
    let mut reader = SliceReader::new(&data);
    let h = read_box_header(&mut reader).unwrap();
    assert_eq!(h.box_type, JP2_IHDR);
    assert_eq!(h.length, 22); // 8 + 14
    assert_eq!(h.header_size, 8);

    // Extended header
    let mut w2 = VecWriter::new();
    write_box_header_xl(&mut w2, JP2_JP2C, 0x1_0000_0000); // > 4GB
    let data2 = w2.into_vec();
    let mut reader2 = SliceReader::new(&data2);
    let h2 = read_box_header(&mut reader2).unwrap();
    assert_eq!(h2.box_type, JP2_JP2C);
    assert_eq!(h2.length, 0x1_0000_0000 + 16);
    assert_eq!(h2.header_size, 16);
}

#[test]
fn nested_jp2h_box() {
    // Build a JP2H super box containing IHDR + COLR
    let mut inner = VecWriter::new();

    // IHDR sub-box
    write_box_header(&mut inner, JP2_IHDR, 14);
    write_ihdr(
        &mut inner,
        &IhdrBox {
            height: 100,
            width: 200,
            num_comps: 1,
            bpc: 7,
            compression: 7,
            unk_colorspace: 0,
            ipr: 0,
        },
    );

    // COLR sub-box
    let colr_payload = 7u64;
    write_box_header(&mut inner, JP2_COLR, colr_payload);
    write_colr(&mut inner, &ColorSpec::Enumerated(CS_GRAYSCALE));

    let inner_data = inner.into_vec();

    // Wrap in JP2H
    let mut outer = VecWriter::new();
    write_box_header(&mut outer, JP2_JP2H, inner_data.len() as u64);
    outer.write_bytes(&inner_data);

    let data = outer.into_vec();
    let mut reader = SliceReader::new(&data);

    // Parse JP2H header
    let jp2h = read_box_header(&mut reader).unwrap();
    assert_eq!(jp2h.box_type, JP2_JP2H);

    let jp2h_end = reader.tell() + (jp2h.length as usize - jp2h.header_size as usize);

    // Parse IHDR sub-box
    let ihdr_hdr = read_box_header(&mut reader).unwrap();
    assert_eq!(ihdr_hdr.box_type, JP2_IHDR);
    let ihdr = read_ihdr(&mut reader).unwrap();
    assert_eq!(ihdr.width, 200);
    assert_eq!(ihdr.height, 100);
    assert_eq!(ihdr.num_comps, 1);

    // Parse COLR sub-box
    let colr_hdr = read_box_header(&mut reader).unwrap();
    assert_eq!(colr_hdr.box_type, JP2_COLR);
    let content_len = colr_hdr.length as usize - colr_hdr.header_size as usize;
    let colr = read_colr(reader.read_bytes(content_len).unwrap()).unwrap();
    assert_eq!(colr, Some(ColorSpec::Enumerated(CS_GRAYSCALE)));

    assert_eq!(reader.tell(), jp2h_end);
}

#[test]
fn read_colr_box_icc() {
    let fake_icc = vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    let mut writer = VecWriter::new();
    let payload_len = 3 + fake_icc.len() as u64; // method(1) + prec(1) + approx(1) + icc
    write_box_header(&mut writer, JP2_COLR, payload_len);
    write_colr(&mut writer, &ColorSpec::Icc(fake_icc.clone()));
    let data = writer.into_vec();

    let mut reader = SliceReader::new(&data);
    let hdr = read_box_header(&mut reader).unwrap();
    assert_eq!(hdr.box_type, JP2_COLR);
    let content_len = hdr.length as usize - hdr.header_size as usize;
    let body = reader.read_bytes(content_len).unwrap();
    assert_eq!(read_colr(body).unwrap(), Some(ColorSpec::Icc(fake_icc)));
}

#[test]
fn read_colr_box_of_another_method_is_none() {
    assert_eq!(read_colr(&[3, 0, 0, 0, 0, 0, 16]).unwrap(), None);
}

#[test]
fn extended_length_box() {
    // Write a box with extended length header (16 bytes)
    let mut writer = VecWriter::new();
    let payload = vec![0xABu8; 100];
    write_box_header_xl(&mut writer, JP2_JP2C, payload.len() as u64);
    writer.write_bytes(&payload);
    let data = writer.into_vec();

    // Read it back
    let mut reader = SliceReader::new(&data);
    let hdr = read_box_header(&mut reader).unwrap();
    assert_eq!(hdr.box_type, JP2_JP2C);
    assert_eq!(hdr.header_size, 16); // extended length uses 16-byte header
    let content_len = hdr.length as usize - 16;
    assert_eq!(content_len, 100);
    let body = reader.read_bytes(content_len).unwrap();
    assert_eq!(body, &payload[..]);
}

mod common;

fn with_jp2h_sub_box(extra: &[u8]) -> Vec<u8> {
    let data = common::fixture("gray_lossless.jp2");
    let jp2h = 32;
    assert_eq!(&data[jp2h + 4..jp2h + 8], b"jp2h");
    let len = u32::from_be_bytes(data[jp2h..jp2h + 4].try_into().unwrap()) as usize;
    let mut out = data[..jp2h + len].to_vec();
    out.extend_from_slice(extra);
    out[jp2h..jp2h + 4].copy_from_slice(&((len + extra.len()) as u32).to_be_bytes());
    out.extend_from_slice(&data[jp2h + len..]);
    out
}

fn sub_box(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut b = ((8 + content.len()) as u32).to_be_bytes().to_vec();
    b.extend_from_slice(kind);
    b.extend_from_slice(content);
    b
}

#[test]
fn other_header_sub_boxes_are_skipped() {
    let res = sub_box(b"res ", &[]);
    let image = justjp2::decode(&with_jp2h_sub_box(&res)).unwrap();
    assert_eq!((image.width, image.height), (29, 23));
}

#[test]
fn box_lengths_shorter_than_the_header_or_past_the_container_are_invalid() {
    let data = common::fixture("gray_lossless.jp2");
    let mut cases = Vec::new();
    for at in [12, 32] {
        for len in [2u32, 7] {
            let mut short = data.clone();
            short[at..at + 4].copy_from_slice(&len.to_be_bytes());
            cases.push(short);
        }
    }
    let mut long_sub_box = sub_box(b"xml ", &[0; 4]);
    long_sub_box[..4].copy_from_slice(&64u32.to_be_bytes());
    cases.push(with_jp2h_sub_box(&long_sub_box));
    for case in cases {
        match justjp2::decode(&case) {
            Err(justjp2::Jp2Error::InvalidData(msg)) => {
                assert!(msg.contains("box length"), "{msg:?}")
            }
            other => panic!("expected InvalidData naming the box length, got {other:?}"),
        }
    }
}

fn jp2(header: &[Vec<u8>]) -> Vec<u8> {
    jp2_around(&common::fixture("gray_lossless.j2k"), header)
}

fn jp2_around(codestream: &[u8], header: &[Vec<u8>]) -> Vec<u8> {
    let mut ihdr = VecWriter::new();
    write_ihdr(
        &mut ihdr,
        &IhdrBox {
            height: 23,
            width: 29,
            num_comps: 1,
            bpc: 7,
            compression: 7,
            unk_colorspace: 0,
            ipr: 0,
        },
    );
    let mut jp2h = sub_box(b"ihdr", &ihdr.into_vec());
    for b in header {
        jp2h.extend_from_slice(b);
    }
    let mut out = sub_box(b"jP  ", &[0x0D, 0x0A, 0x87, 0x0A]);
    out.extend(sub_box(b"ftyp", b"jp2 \0\0\0\0jp2 "));
    out.extend(sub_box(b"jp2h", &jp2h));
    out.extend(sub_box(b"jp2c", codestream));
    out
}

fn colr_enum(cs: u32) -> Vec<u8> {
    let mut c = vec![1, 0, 0];
    c.extend_from_slice(&cs.to_be_bytes());
    sub_box(b"colr", &c)
}

fn pclr(entries: u16, depths: &[u8], table: &[u8]) -> Vec<u8> {
    let mut c = entries.to_be_bytes().to_vec();
    c.push(depths.len() as u8);
    c.extend_from_slice(depths);
    c.extend_from_slice(table);
    sub_box(b"pclr", &c)
}

fn byte_palette(columns: &[fn(u32) -> u8]) -> Vec<u8> {
    let depths = vec![7; columns.len()];
    let table: Vec<u8> = (0..256)
        .flat_map(|j| columns.iter().map(move |f| f(j)))
        .collect();
    pclr(256, &depths, &table)
}

fn cmap(channels: &[(u16, u8, u8)]) -> Vec<u8> {
    let c: Vec<u8> = channels
        .iter()
        .flat_map(|&(cmp, mtyp, pcol)| {
            let mut e = cmp.to_be_bytes().to_vec();
            e.extend_from_slice(&[mtyp, pcol]);
            e
        })
        .collect();
    sub_box(b"cmap", &c)
}

fn cdef(descriptions: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut c = (descriptions.len() as u16).to_be_bytes().to_vec();
    for &(cn, typ, asoc) in descriptions {
        for v in [cn, typ, asoc] {
            c.extend_from_slice(&v.to_be_bytes());
        }
    }
    sub_box(b"cdef", &c)
}

fn indices() -> Vec<i32> {
    justjp2::decode(&common::fixture("gray_lossless.j2k"))
        .unwrap()
        .components
        .remove(0)
        .data
}

fn decode(header: &[Vec<u8>]) -> justjp2::Image {
    justjp2::decode(&jp2(header)).unwrap_or_else(|e| panic!("decode failed: {e:?}"))
}

fn assert_invalid(label: &str, header: &[Vec<u8>]) {
    match justjp2::decode(&jp2(header)) {
        Err(justjp2::Jp2Error::InvalidData(_)) => {}
        other => panic!("{label}: expected InvalidData, got {other:?}"),
    }
}

const THREE: [fn(u32) -> u8; 3] = [|j| j as u8, |j| (255 - j) as u8, |j| (j / 2) as u8];

#[test]
fn the_index_range_covers_the_palette() {
    let index = indices();
    assert!(index.contains(&0) && index.iter().any(|&v| v > 3));
}

#[test]
fn palette_entries_are_read_from_their_low_bits_and_signed_columns_sign_extended() {
    let table: Vec<u8> = (0..256u32)
        .flat_map(|j| {
            let wide = ((j * 5) % 1024) as u16;
            let [hi, lo] = wide.to_be_bytes();
            [hi, lo, 0xE0 | (j % 32) as u8]
        })
        .collect();
    let image = decode(&[
        colr_enum(16),
        pclr(256, &[0x89, 0x04], &table),
        cmap(&[(0, 1, 0), (0, 1, 1)]),
    ]);
    let (wide, narrow) = (&image.components[0], &image.components[1]);
    assert_eq!((wide.precision, wide.signed), (10, true));
    assert_eq!((narrow.precision, narrow.signed), (5, false));
    for (i, &v) in indices().iter().enumerate() {
        let raw = (v * 5) % 1024;
        let signed = if raw >= 512 { raw - 1024 } else { raw };
        assert_eq!(wide.data[i], signed, "sample {i}, index {v}");
        assert_eq!(narrow.data[i], v % 32, "sample {i}, index {v}");
    }
}

#[test]
fn an_index_past_the_palette_takes_its_last_entry() {
    let image = decode(&[
        colr_enum(17),
        pclr(4, &[7], &[10, 20, 30, 40]),
        cmap(&[(0, 1, 0)]),
    ]);
    let expected: Vec<i32> = indices()
        .iter()
        .map(|&v| [10, 20, 30, 40][v.clamp(0, 3) as usize])
        .collect();
    assert_eq!(image.components[0].data, expected);
}

#[test]
fn a_negative_index_takes_the_first_palette_entry() {
    let codestream = common::fixture("roi_maxshift.j2k");
    let index = justjp2::decode(&codestream)
        .unwrap()
        .components
        .remove(0)
        .data;
    assert!(index.iter().any(|&v| v < 0) && index.iter().any(|&v| v > 3));
    let data = jp2_around(
        &codestream,
        &[
            colr_enum(17),
            pclr(4, &[7], &[10, 20, 30, 40]),
            cmap(&[(0, 1, 0)]),
        ],
    );
    let image = justjp2::decode(&data).unwrap();
    let expected: Vec<i32> = index
        .iter()
        .map(|&v| match v {
            ..=0 => 10,
            1 => 20,
            2 => 30,
            _ => 40,
        })
        .collect();
    assert_eq!(image.components[0].data, expected);
}

#[test]
fn a_component_mapping_may_use_a_component_directly_beside_the_palette() {
    let image = decode(&[
        colr_enum(16),
        byte_palette(&[|j| (255 - j) as u8]),
        cmap(&[(0, 1, 0), (0, 0, 0)]),
    ]);
    let index = indices();
    assert_eq!(image.components.len(), 2);
    assert_eq!(image.components[1].data, index);
    let mapped: Vec<i32> = index.iter().map(|&v| 255 - v).collect();
    assert_eq!(image.components[0].data, mapped);
}

#[test]
fn the_component_mapping_may_come_before_the_palette() {
    let palette = byte_palette(&THREE);
    let mapping = cmap(&[(0, 1, 0), (0, 1, 1), (0, 1, 2)]);
    let after = decode(&[colr_enum(16), palette.clone(), mapping.clone()]);
    let before = decode(&[colr_enum(16), mapping, palette]);
    assert_eq!(before.components.len(), 3);
    for (a, b) in after.components.iter().zip(&before.components) {
        assert_eq!(a.data, b.data);
    }
}

#[test]
fn a_palette_column_deeper_than_30_bits_is_unsupported() {
    let table: Vec<u8> = (0..4u8).flat_map(|j| [0, 0, 0, j]).collect();
    let mapping = cmap(&[(0, 1, 0)]);
    let image = decode(&[colr_enum(17), pclr(4, &[29], &table), mapping.clone()]);
    assert_eq!(image.components[0].precision, 30);
    match justjp2::decode(&jp2(&[colr_enum(17), pclr(4, &[30], &table), mapping])) {
        Err(justjp2::Jp2Error::UnsupportedFeature(msg)) => assert!(msg.contains("31"), "{msg}"),
        other => panic!("expected UnsupportedFeature, got {other:?}"),
    }
}

#[test]
fn palettes_and_mappings_that_break_annex_i_are_invalid() {
    let palette = || byte_palette(&THREE);
    let mapping = || cmap(&[(0, 1, 0), (0, 1, 1), (0, 1, 2)]);
    let cases: Vec<(&str, Vec<Vec<u8>>)> = vec![
        ("palette without mapping", vec![palette()]),
        ("mapping without palette", vec![cmap(&[(0, 0, 0)])]),
        ("two palettes", vec![palette(), palette(), mapping()]),
        ("two mappings", vec![palette(), mapping(), mapping()]),
        ("no entries", vec![pclr(0, &[7], &[]), cmap(&[(0, 1, 0)])]),
        (
            "1025 entries",
            vec![pclr(1025, &[7], &[0; 1025]), cmap(&[(0, 1, 0)])],
        ),
        ("no columns", vec![pclr(1, &[], &[]), cmap(&[(0, 0, 0)])]),
        (
            "entries cut short",
            vec![pclr(4, &[7], &[1, 2, 3]), cmap(&[(0, 1, 0)])],
        ),
        (
            "mapping length",
            vec![palette(), sub_box(b"cmap", &[0, 0, 1, 0, 0, 0])],
        ),
        ("empty mapping", vec![palette(), sub_box(b"cmap", &[])]),
        (
            "component past the image",
            vec![palette(), cmap(&[(1, 1, 0), (0, 1, 1), (0, 1, 2)])],
        ),
        (
            "column past the palette",
            vec![palette(), cmap(&[(0, 1, 3)])],
        ),
        ("reserved mapping type", vec![palette(), cmap(&[(0, 2, 0)])]),
        (
            "direct use with a column",
            vec![palette(), cmap(&[(0, 1, 0), (0, 0, 1)])],
        ),
    ];
    for (label, header) in cases {
        assert_invalid(label, &header);
    }
}

fn three_channel_header(descriptions: &[(u16, u16, u16)]) -> Vec<Vec<u8>> {
    vec![
        colr_enum(16),
        byte_palette(&THREE),
        cmap(&[(0, 1, 0), (0, 1, 1), (0, 1, 2)]),
        cdef(descriptions),
    ]
}

fn three_channels(descriptions: &[(u16, u16, u16)]) -> justjp2::Image {
    decode(&three_channel_header(descriptions))
}

fn column(c: usize) -> Vec<i32> {
    indices()
        .iter()
        .map(|&v| i32::from(THREE[c](v as u32)))
        .collect()
}

#[test]
fn a_channel_definition_puts_each_colour_at_its_index() {
    let image = three_channels(&[(0, 0, 3), (1, 0, 2), (2, 0, 1)]);
    let data: Vec<&Vec<i32>> = image.components.iter().map(|c| &c.data).collect();
    assert_eq!(data, [&column(2), &column(1), &column(0)]);
}

#[test]
fn an_opacity_channel_keeps_its_type_when_a_colour_takes_its_place() {
    use justjp2::ChannelType::{Color, Opacity};
    let image = three_channels(&[(0, 1, 0), (1, 0, 1), (2, 0, 2)]);
    let data: Vec<&Vec<i32>> = image.components.iter().map(|c| &c.data).collect();
    assert_eq!(data, [&column(1), &column(2), &column(0)]);
    let types: Vec<_> = image.components.iter().map(|c| c.channel_type).collect();
    assert_eq!(types, [Color, Color, Opacity]);
}

#[test]
fn each_channel_type_is_returned() {
    use justjp2::ChannelType::{Color, PremultipliedOpacity, Unspecified};
    let image = three_channels(&[(0, 0, 1), (1, 2, 0), (2, 65535, 65535)]);
    let types: Vec<_> = image.components.iter().map(|c| c.channel_type).collect();
    assert_eq!(types, [Color, PremultipliedOpacity, Unspecified]);
}

#[test]
fn without_a_channel_definition_every_channel_is_a_colour() {
    let image = decode(&[
        colr_enum(16),
        byte_palette(&THREE),
        cmap(&[(0, 1, 0), (0, 1, 1), (0, 1, 2)]),
    ]);
    assert!(image
        .components
        .iter()
        .all(|c| c.channel_type == justjp2::ChannelType::Color));
}

#[test]
fn channel_definitions_that_break_annex_i_are_invalid() {
    let two = || {
        vec![
            colr_enum(16),
            byte_palette(&THREE[..2]),
            cmap(&[(0, 1, 0), (0, 1, 1)]),
        ]
    };
    let with = |mut header: Vec<Vec<u8>>, extra: Vec<u8>| {
        header.push(extra);
        header
    };
    let cases: Vec<(&str, Vec<Vec<u8>>)> = vec![
        ("no descriptions", vec![colr_enum(17), cdef(&[])]),
        (
            "cut short",
            vec![colr_enum(17), sub_box(b"cdef", &[0, 2, 0, 0, 0, 0, 0, 1])],
        ),
        (
            "channel past the image",
            vec![colr_enum(17), cdef(&[(1, 0, 1)])],
        ),
        (
            "colour past the channels",
            vec![colr_enum(17), cdef(&[(0, 0, 2)])],
        ),
        ("reserved type", vec![colr_enum(17), cdef(&[(0, 3, 1)])]),
        (
            "two definitions",
            vec![colr_enum(17), cdef(&[(0, 0, 1)]), cdef(&[(0, 0, 1)])],
        ),
        ("a channel left out", with(two(), cdef(&[(0, 0, 1)]))),
        (
            "one colour twice",
            with(two(), cdef(&[(0, 0, 1), (1, 0, 1)])),
        ),
        (
            "two opacity channels for one colour",
            three_channel_header(&[(0, 0, 1), (1, 1, 1), (2, 1, 1)]),
        ),
    ];
    for (label, header) in cases {
        assert_invalid(label, &header);
    }
}

#[test]
fn a_channel_described_twice_the_same_way_is_one_channel() {
    let once = three_channels(&[(0, 0, 3), (1, 0, 2), (2, 0, 1)]);
    let twice = three_channels(&[(0, 0, 3), (0, 0, 3), (1, 0, 2), (2, 0, 1)]);
    let data = |i: &justjp2::Image| {
        i.components
            .iter()
            .map(|c| c.data.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(data(&twice), data(&once));
}

#[test]
fn a_channel_described_with_two_colours_ends_at_the_later_one() {
    for (descriptions, order) in [
        ([(0, 0, 1), (0, 0, 2), (1, 0, 3), (2, 0, 65535)], [2, 0, 1]),
        ([(2, 0, 65535), (1, 0, 3), (0, 0, 1), (0, 0, 2)], [2, 0, 1]),
        ([(0, 0, 2), (0, 0, 1), (1, 0, 3), (2, 0, 65535)], [0, 2, 1]),
    ] {
        let image = three_channels(&descriptions);
        let data: Vec<_> = image.components.iter().map(|c| c.data.clone()).collect();
        assert_eq!(data, order.map(column), "{descriptions:?}");
    }
}

#[test]
fn a_channel_definition_broken_in_several_ways_names_one_reason() {
    for (descriptions, reason) in [
        (vec![(5, 0, 7)], "channel 5 of 3"),
        (vec![(0, 0, 7), (5, 0, 1)], "colour 7 of 3"),
        (vec![(0, 0, 1), (0, 1, 7)], "colour 7 of 3"),
        (vec![(0, 0, 1), (5, 0, 1), (0, 1, 0)], "channel 5 of 3"),
        (
            vec![(0, 0, 1), (0, 1, 0), (5, 0, 1)],
            "channel 0 described as",
        ),
        (vec![(1, 0, 1), (2, 0, 1)], "channels 1 and 2 both"),
        (
            vec![(1, 0, 1), (2, 0, 1), (0, 0, 2), (1, 0, 2)],
            "channels 0 and 1 both",
        ),
        (
            vec![(1, 0, 2), (0, 0, 2), (0, 0, 1), (1, 0, 1)],
            "association 1",
        ),
        (vec![(2, 0, 1)], "no description of channel 0"),
    ] {
        match justjp2::decode(&jp2(&three_channel_header(&descriptions))) {
            Err(
                justjp2::Jp2Error::InvalidData(msg) | justjp2::Jp2Error::UnsupportedFeature(msg),
            ) => assert!(msg.contains(reason), "{descriptions:?}: {msg}"),
            other => panic!("{descriptions:?}: expected {reason}, got {other:?}"),
        }
    }
}

#[test]
fn channels_of_unspecified_type_or_association_may_share_it() {
    use justjp2::ChannelType::{Color, Opacity, Unspecified};
    let image = three_channels(&[(0, 0, 1), (1, 65535, 1), (2, 65535, 1)]);
    let types: Vec<_> = image.components.iter().map(|c| c.channel_type).collect();
    assert_eq!(types, [Color, Unspecified, Unspecified]);
    let image = three_channels(&[(0, 0, 1), (1, 1, 65535), (2, 1, 65535)]);
    let types: Vec<_> = image.components.iter().map(|c| c.channel_type).collect();
    assert_eq!(types, [Color, Opacity, Opacity]);
}

#[test]
fn a_channel_described_with_two_types_is_unsupported() {
    let header = [
        colr_enum(16),
        byte_palette(&THREE[..2]),
        cmap(&[(0, 1, 0), (0, 1, 1)]),
        cdef(&[(0, 0, 1), (0, 1, 0), (1, 0, 2)]),
    ];
    match justjp2::decode(&jp2(&header)) {
        Err(justjp2::Jp2Error::UnsupportedFeature(msg)) => {
            assert!(msg.contains("channel 0"), "{msg}")
        }
        other => panic!("expected UnsupportedFeature, got {other:?}"),
    }
}

#[test]
fn the_first_colour_specification_is_returned() {
    use justjp2::ColorSpec::{Enumerated, Icc};
    let mut long = vec![1, 0, 0, 0, 0, 0, 16];
    long.extend_from_slice(&[0xAA; 9]);
    let mut icc = vec![2, 0, 0];
    icc.extend_from_slice(b"profile bytes");
    for (label, header, expected) in [
        (
            "first of two",
            vec![colr_enum(16), colr_enum(17)],
            Some(Enumerated(16)),
        ),
        (
            "after a method it ignores",
            vec![sub_box(b"colr", &[3, 0, 0, 9]), colr_enum(18)],
            Some(Enumerated(18)),
        ),
        (
            "longer than its fields",
            vec![sub_box(b"colr", &long), sub_box(b"res ", &[])],
            Some(Enumerated(16)),
        ),
        (
            "an ICC profile",
            vec![sub_box(b"colr", &icc)],
            Some(Icc(b"profile bytes".to_vec())),
        ),
        ("none", vec![], None),
    ] {
        assert_eq!(decode(&header).color, expected, "{label}");
    }
}

#[test]
fn colour_specifications_too_short_for_their_fields_are_invalid() {
    assert_invalid("no method", &[sub_box(b"colr", &[1, 0])]);
    assert_invalid("no colour space", &[sub_box(b"colr", &[1, 0, 0, 0, 16])]);
}

#[test]
fn a_region_keeps_the_colour_space_and_channel_types() {
    let data = common::fixture("cdef_alpha.jp2");
    let full = justjp2::decode(&data).unwrap();
    let region = justjp2::decode_region(&data, 3, 4, 10, 9).unwrap();
    assert_eq!(region.color, full.color);
    let types = |i: &justjp2::Image| {
        i.components
            .iter()
            .map(|c| c.channel_type)
            .collect::<Vec<_>>()
    };
    assert_eq!(types(&region), types(&full));
}

#[test]
fn two_channels_holding_one_type_and_association_name_the_lowest_pair() {
    let four: [fn(u32) -> u8; 4] = [
        |j| j as u8,
        |j| (255 - j) as u8,
        |j| (j / 2) as u8,
        |j| (j / 3) as u8,
    ];
    for descriptions in [
        [(0, 1, 1), (1, 1, 1), (2, 0, 1), (3, 0, 1)],
        [(3, 0, 1), (2, 0, 1), (1, 1, 1), (0, 1, 1)],
    ] {
        let header = [
            colr_enum(16),
            byte_palette(&four),
            cmap(&[(0, 1, 0), (0, 1, 1), (0, 1, 2), (0, 1, 3)]),
            cdef(&descriptions),
        ];
        match justjp2::decode(&jp2(&header)) {
            Err(justjp2::Jp2Error::InvalidData(msg)) => {
                assert!(msg.contains("channels 0 and 1"), "{descriptions:?}: {msg}")
            }
            other => panic!("{descriptions:?}: expected InvalidData, got {other:?}"),
        }
    }
}
