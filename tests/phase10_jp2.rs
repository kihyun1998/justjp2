/// Phase 10: JP2 File Format tests
use justjp2::jp2_box::*;
use justjp2::stream::{SliceReader, VecWriter};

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
    let colr = ColrBox {
        method: 1,
        precedence: 0,
        approx: 0,
        enum_cs: Some(CS_SRGB),
        icc_profile: None,
    };
    let payload_len = 7u64; // method(1) + prec(1) + approx(1) + enum_cs(4)
    write_box_header(&mut w, JP2_COLR, payload_len);
    write_colr(&mut w, &colr);

    let data = w.into_vec();
    let mut reader = SliceReader::new(&data);
    let header = read_box_header(&mut reader).unwrap();
    assert_eq!(header.box_type, JP2_COLR);

    let content_len = header.length as usize - header.header_size as usize;
    let parsed = read_colr(&mut reader, content_len).unwrap();
    assert_eq!(parsed.method, 1);
    assert_eq!(parsed.enum_cs, Some(CS_SRGB));
    assert!(parsed.icc_profile.is_none());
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
    write_colr(
        &mut inner,
        &ColrBox {
            method: 1,
            precedence: 0,
            approx: 0,
            enum_cs: Some(CS_GRAYSCALE),
            icc_profile: None,
        },
    );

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
    let colr = read_colr(&mut reader, content_len).unwrap();
    assert_eq!(colr.enum_cs, Some(CS_GRAYSCALE));

    assert_eq!(reader.tell(), jp2h_end);
}

#[test]
fn read_colr_box_icc() {
    // Write a COLR box with method=2 (ICC profile)
    let fake_icc = vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
    let mut writer = VecWriter::new();
    let colr = ColrBox {
        method: 2,
        precedence: 0,
        approx: 0,
        enum_cs: None,
        icc_profile: Some(fake_icc.clone()),
    };
    let payload_len = 3 + fake_icc.len() as u64; // method(1) + prec(1) + approx(1) + icc
    write_box_header(&mut writer, JP2_COLR, payload_len);
    write_colr(&mut writer, &colr);
    let data = writer.into_vec();

    // Read it back
    let mut reader = SliceReader::new(&data);
    let hdr = read_box_header(&mut reader).unwrap();
    assert_eq!(hdr.box_type, JP2_COLR);
    let content_len = hdr.length as usize - hdr.header_size as usize;
    let parsed = read_colr(&mut reader, content_len).unwrap();
    assert_eq!(parsed.method, 2);
    assert!(parsed.enum_cs.is_none());
    assert_eq!(parsed.icc_profile.as_ref().unwrap(), &fake_icc);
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

#[test]
fn icc_profile_passthrough() {
    // Test ICC profile COLR box roundtrip.
    let fake_icc = vec![0x10; 256]; // 256-byte fake ICC profile
    let mut writer = VecWriter::new();
    let colr_in = ColrBox {
        method: 2,
        precedence: 0,
        approx: 0,
        enum_cs: None,
        icc_profile: Some(fake_icc.clone()),
    };
    let payload_len = 3 + fake_icc.len() as u64;
    write_box_header(&mut writer, JP2_COLR, payload_len);
    write_colr(&mut writer, &colr_in);
    let data = writer.into_vec();

    let mut reader = SliceReader::new(&data);
    let hdr = read_box_header(&mut reader).unwrap();
    let content_len = hdr.length as usize - hdr.header_size as usize;
    let colr_out = read_colr(&mut reader, content_len).unwrap();

    assert_eq!(colr_out.method, 2);
    assert_eq!(colr_out.icc_profile.unwrap(), fake_icc);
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
fn palette_and_channel_boxes_are_refused() {
    let pclr = sub_box(b"pclr", &[0, 2, 1, 7, 0, 255]);
    let cmap = sub_box(b"cmap", &[0, 0, 1, 0]);
    let cdef = sub_box(b"cdef", &[0, 1, 0, 0, 0, 0, 0, 1]);
    for (name, extra) in [("pclr", &pclr), ("cmap", &cmap), ("cdef", &cdef)] {
        match justjp2::decode(&with_jp2h_sub_box(extra)) {
            Err(justjp2::Jp2Error::UnsupportedFeature(msg)) => {
                assert!(msg.contains(name), "{name}: message {msg:?}")
            }
            other => panic!("{name}: expected UnsupportedFeature, got {other:?}"),
        }
    }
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
