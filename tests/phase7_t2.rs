//! Packet header decoding against the examples and code tables of T.800 B.10.
use justjp2::bio::BioReader;
use justjp2::t2::{read_num_passes, read_packet, PrecinctBand};
use justjp2::Jp2Error;

fn pack(bits: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut byte, mut room) = (0u8, 8u32);
    for bit in bits.bytes().filter(|b| *b != b' ').map(|b| b - b'0') {
        room -= 1;
        byte |= bit << room;
        if room == 0 {
            out.push(byte);
            room = if byte == 0xFF { 7 } else { 8 };
            byte = 0;
        }
    }
    if room < 8 || out.last() == Some(&0xFF) {
        out.push(byte);
    }
    out
}

fn with_body(header: &str, body: &[u8]) -> Vec<u8> {
    let mut packet = pack(header);
    packet.extend_from_slice(body);
    packet
}

#[test]
fn num_passes_follow_table_b4() {
    for (bits, passes) in [
        ("0", 1),
        ("10", 2),
        ("1100", 3),
        ("1101", 4),
        ("1110", 5),
        ("1111 00000", 6),
        ("1111 11110", 36),
        ("1111 11111 0000000", 37),
        ("1111 11111 1111111", 164),
    ] {
        let data = pack(bits);
        let mut bio = BioReader::new(&data);
        assert_eq!(
            read_num_passes(&mut bio).unwrap(),
            passes,
            "codeword {bits}"
        );
    }
}

#[test]
fn empty_packet_is_one_byte() {
    let mut bands = vec![PrecinctBand::new(1, 1)];
    assert_eq!(read_packet(&[0x00, 0xAA], 0, &mut bands).unwrap(), 1);
    assert!(!bands[0].blocks[0].included);
    assert_eq!(bands[0].blocks[0].num_passes, 0);
}

#[test]
fn lblock_follows_the_t800_example() {
    let mut bands = vec![PrecinctBand::new(1, 1)];
    let bodies: Vec<Vec<u8>> = [6usize, 31, 44, 134]
        .iter()
        .enumerate()
        .map(|(layer, &n)| (0..n).map(|i| (layer * 50 + i) as u8 & 0x7F).collect())
        .collect();

    let packet = with_body("1 1 001 0 0 110", &bodies[0]);
    assert_eq!(read_packet(&packet, 0, &mut bands).unwrap(), 2 + 6);
    let block = &bands[0].blocks[0];
    assert_eq!(
        (block.included, block.zero_bitplanes, block.num_passes),
        (true, 2, 1)
    );

    let packet = with_body("1 1 1111 00011 0 011111", &bodies[1]);
    assert_eq!(read_packet(&packet, 1, &mut bands).unwrap(), 3 + 31);

    let packet = with_body("1 1 10 11 0 101100", &bodies[2]);
    assert_eq!(read_packet(&packet, 2, &mut bands).unwrap(), 2 + 44);

    let packet = with_body("1 1 1110 1 0 10000110", &bodies[3]);
    assert_eq!(read_packet(&packet, 3, &mut bands).unwrap(), 2 + 134);

    let block = &bands[0].blocks[0];
    assert_eq!(block.num_passes, 1 + 9 + 2 + 5);
    assert_eq!(block.lblock, 6);
    assert_eq!(block.data, bodies.concat());
}

#[test]
fn tag_trees_carry_over_between_blocks_and_layers() {
    let mut bands = vec![PrecinctBand::new(3, 1)];

    let packet = with_body("1  111 111 0 0 001  0  11 11 0 0 001", &[0x11, 0x44]);
    assert_eq!(read_packet(&packet, 0, &mut bands).unwrap(), 3 + 2);

    let packet = with_body("1  0  1 01 0 0 010  0", &[0x22, 0x33]);
    assert_eq!(read_packet(&packet, 1, &mut bands).unwrap(), 2 + 2);

    let [b0, b1, b2] = &bands[0].blocks[..] else {
        panic!("three blocks")
    };
    assert_eq!(
        (b0.zero_bitplanes, b0.num_passes, b0.data.as_slice()),
        (0, 1, &[0x11][..])
    );
    assert_eq!(
        (b1.zero_bitplanes, b1.num_passes, b1.data.as_slice()),
        (1, 1, &[0x22, 0x33][..])
    );
    assert_eq!(
        (b2.zero_bitplanes, b2.num_passes, b2.data.as_slice()),
        (0, 1, &[0x44][..])
    );
}

#[test]
fn bodies_follow_header_order_across_bands() {
    let mut bands = vec![PrecinctBand::new(1, 1), PrecinctBand::new(1, 1)];
    let packet = with_body("1  1 1 0 0 001  1 1 0 0 010", &[0xA1, 0xB1, 0xB2]);
    assert_eq!(read_packet(&packet, 0, &mut bands).unwrap(), 2 + 3);
    assert_eq!(bands[0].blocks[0].data, [0xA1]);
    assert_eq!(bands[1].blocks[0].data, [0xB1, 0xB2]);
}

#[test]
fn body_past_the_data_is_an_error() {
    let mut bands = vec![PrecinctBand::new(1, 1)];
    let packet = with_body("1 1 1 0 0 110", &[0; 5]);
    assert!(matches!(
        read_packet(&packet, 0, &mut bands),
        Err(Jp2Error::InvalidData(_))
    ));
}

#[test]
fn header_past_the_data_is_an_error() {
    let mut bands = vec![PrecinctBand::new(1, 1)];
    let packet = pack("1 1 000000");
    assert!(matches!(
        read_packet(&packet, 0, &mut bands),
        Err(Jp2Error::OutOfBounds { .. })
    ));
}
