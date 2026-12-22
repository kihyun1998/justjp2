//! Packet header decoding against the examples and code tables of T.800 B.10.
#[path = "common/random.rs"]
mod random;

use justjp2::bio::{BioReader, BioWriter};
use justjp2::budget::Budget;
use justjp2::t1::CblkStyle;
use justjp2::t2::{read_num_passes, read_packet, PacketSyntax, PrecinctBand};
use justjp2::tgt::TgtTree;
use justjp2::Jp2Error;
use random::Random;

fn band(width: u32, height: u32) -> PrecinctBand {
    PrecinctBand::new(width, height, &mut unlimited()).unwrap()
}

fn unlimited() -> Budget {
    Budget::new(u64::MAX)
}

fn read_plain(data: &[u8], layer: u32, bands: &mut [PrecinctBand]) -> Result<usize, Jp2Error> {
    read_packet(
        data,
        layer,
        bands,
        PacketSyntax::default(),
        &mut unlimited(),
    )
}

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
    let mut bands = vec![band(1, 1)];
    assert_eq!(read_plain(&[0x00, 0xAA], 0, &mut bands).unwrap(), 1);
    assert!(!bands[0].blocks[0].included);
    assert_eq!(bands[0].blocks[0].num_passes, 0);
}

#[test]
fn lblock_follows_the_t800_example() {
    let mut bands = vec![band(1, 1)];
    let bodies: Vec<Vec<u8>> = [6usize, 31, 44, 134]
        .iter()
        .enumerate()
        .map(|(layer, &n)| (0..n).map(|i| (layer * 50 + i) as u8 & 0x7F).collect())
        .collect();

    let packet = with_body("1 1 001 0 0 110", &bodies[0]);
    assert_eq!(read_plain(&packet, 0, &mut bands).unwrap(), 2 + 6);
    let block = &bands[0].blocks[0];
    assert_eq!(
        (block.included, block.zero_bitplanes, block.num_passes),
        (true, 2, 1)
    );

    let packet = with_body("1 1 1111 00011 0 011111", &bodies[1]);
    assert_eq!(read_plain(&packet, 1, &mut bands).unwrap(), 3 + 31);

    let packet = with_body("1 1 10 11 0 101100", &bodies[2]);
    assert_eq!(read_plain(&packet, 2, &mut bands).unwrap(), 2 + 44);

    let packet = with_body("1 1 1110 1 0 10000110", &bodies[3]);
    assert_eq!(read_plain(&packet, 3, &mut bands).unwrap(), 2 + 134);

    let block = &bands[0].blocks[0];
    assert_eq!(block.num_passes, 1 + 9 + 2 + 5);
    assert_eq!(block.lblock, 6);
    assert_eq!(block.data, bodies.concat());
}

#[test]
fn tag_trees_carry_over_between_blocks_and_layers() {
    let mut bands = vec![band(3, 1)];

    let packet = with_body("1  111 111 0 0 001  0  11 11 0 0 001", &[0x11, 0x44]);
    assert_eq!(read_plain(&packet, 0, &mut bands).unwrap(), 3 + 2);

    let packet = with_body("1  0  1 01 0 0 010  0", &[0x22, 0x33]);
    assert_eq!(read_plain(&packet, 1, &mut bands).unwrap(), 2 + 2);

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
    let mut bands = vec![band(1, 1), band(1, 1)];
    let packet = with_body("1  1 1 0 0 001  1 1 0 0 010", &[0xA1, 0xB1, 0xB2]);
    assert_eq!(read_plain(&packet, 0, &mut bands).unwrap(), 2 + 3);
    assert_eq!(bands[0].blocks[0].data, [0xA1]);
    assert_eq!(bands[1].blocks[0].data, [0xB1, 0xB2]);
}

#[test]
fn body_past_the_data_is_an_error() {
    let mut bands = vec![band(1, 1)];
    let packet = with_body("1 1 1 0 0 110", &[0; 5]);
    assert!(matches!(
        read_plain(&packet, 0, &mut bands),
        Err(Jp2Error::InvalidData(_))
    ));
}

#[test]
fn header_past_the_data_is_an_error() {
    let mut bands = vec![band(1, 1)];
    let packet = pack("1 1 000000");
    assert!(matches!(
        read_plain(&packet, 0, &mut bands),
        Err(Jp2Error::OutOfBounds { .. })
    ));
}

#[test]
fn bypass_lengths_follow_the_example_of_b_10_7_2() {
    let mut bands = vec![band(1, 1)];
    let block = &mut bands[0].blocks[0];
    block.included = true;
    block.num_passes = 9;
    block.data = vec![0; 10];
    block.segments = vec![10];
    let syntax = PacketSyntax {
        cblk_style: CblkStyle::BYPASS,
        ..PacketSyntax::default()
    };
    let header = "1 1 1110 111110 00000110 001001011 10000110 11000000";
    let body: Vec<u8> = (0..407).map(|i| i as u8).collect();
    let packet = with_body(header, &body);
    let header_len = packet.len() - body.len();

    assert_eq!(
        read_packet(&packet, 1, &mut bands, syntax, &mut unlimited()).unwrap(),
        packet.len()
    );
    let block = &bands[0].blocks[0];
    assert_eq!(block.num_passes, 14);
    assert_eq!(block.lblock, 8);
    assert_eq!(block.segments, [10 + 6, 75, 134, 192]);
    assert_eq!(&block.data[10..], &packet[header_len..]);
}

#[test]
fn sop_before_and_eph_after_a_header_are_skipped() {
    let syntax = PacketSyntax {
        sop: true,
        eph: true,
        ..PacketSyntax::default()
    };
    let mut packet = vec![0xFF, 0x91, 0x00, 0x04, 0x00, 0x07];
    packet.extend(pack("1 1 1 0 0 110"));
    packet.extend([0xFF, 0x92]);
    packet.extend([1, 2, 3, 4, 5, 6]);
    let mut bands = vec![band(1, 1)];
    assert_eq!(
        read_packet(&packet, 0, &mut bands, syntax, &mut unlimited()).unwrap(),
        packet.len()
    );
    assert_eq!(bands[0].blocks[0].data, [1, 2, 3, 4, 5, 6]);

    let without_sop = &packet[6..];
    let mut bands = vec![band(1, 1)];
    assert_eq!(
        read_packet(without_sop, 0, &mut bands, syntax, &mut unlimited()).unwrap(),
        without_sop.len()
    );
}

#[test]
fn a_missing_eph_is_invalid() {
    let syntax = PacketSyntax {
        eph: true,
        ..PacketSyntax::default()
    };
    let packet = with_body("1 1 1 0 0 110", &[1, 2, 3, 4, 5, 6, 7, 8]);
    let mut bands = vec![band(1, 1)];
    match read_packet(&packet, 0, &mut bands, syntax, &mut unlimited()) {
        Err(Jp2Error::InvalidData(message)) => assert!(message.contains("EPH"), "{message}"),
        other => panic!("expected InvalidData, got {other:?}"),
    }
}

#[test]
fn zero_bit_planes_reach_the_largest_mb_plus_the_largest_roi_shift() {
    for zero_bitplanes in [38usize, 292] {
        let header = format!("1 1 {}1 0 0 001", "0".repeat(zero_bitplanes));
        let mut bands = vec![band(1, 1)];
        read_plain(&with_body(&header, &[0xAA]), 0, &mut bands).unwrap();
        assert_eq!(bands[0].blocks[0].zero_bitplanes, zero_bitplanes as u32);
    }
    let header = format!("1 1 {}1 0 0 001", "0".repeat(293));
    let mut bands = vec![band(1, 1)];
    match read_plain(&with_body(&header, &[0xAA]), 0, &mut bands) {
        Err(Jp2Error::InvalidData(msg)) if msg.contains("more than 292 zero bit-planes") => {}
        other => panic!("expected InvalidData, got {other:?}"),
    }
}

struct WrittenBlock {
    first_layer: u32,
    zero_bitplanes: u32,
    num_passes: u32,
    data: Vec<u8>,
}

struct WrittenBand {
    width: u32,
    height: u32,
    blocks: Vec<WrittenBlock>,
    inclusion: TgtTree,
    zero_bitplanes: TgtTree,
}

impl WrittenBand {
    fn new(random: &mut Random, layers: u32) -> Self {
        let (width, height) = (random.below(10), random.below(10));
        let mut inclusion = TgtTree::create(width, height);
        let mut zero_bitplanes = TgtTree::create(width, height);
        let mut blocks = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let block = WrittenBlock {
                    first_layer: random.below(layers + 2),
                    zero_bitplanes: random.below(6),
                    num_passes: 0,
                    data: Vec::new(),
                };
                inclusion.setvalue(x, y, block.first_layer as i32);
                zero_bitplanes.setvalue(x, y, block.zero_bitplanes as i32);
                blocks.push(block);
            }
        }
        Self {
            width,
            height,
            blocks,
            inclusion,
            zero_bitplanes,
        }
    }

    fn write(&mut self, layer: u32, random: &mut Random, header: &mut BioWriter) -> Vec<u8> {
        let mut body = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let block = &mut self.blocks[(y * self.width + x) as usize];
                if block.first_layer < layer {
                    let included = random.below(2);
                    header.putbit(included);
                    if included == 0 {
                        continue;
                    }
                } else {
                    self.inclusion.encode(header, x, y, layer as i32 + 1);
                    if block.first_layer > layer {
                        continue;
                    }
                    self.zero_bitplanes
                        .encode(header, x, y, block.zero_bitplanes as i32 + 1);
                }
                let passes = 1 + random.below(5);
                match passes {
                    1 => header.write(0b0, 1),
                    2 => header.write(0b10, 2),
                    _ => header.write(0b1100 + passes - 3, 4),
                }
                header.putbit(0);
                let length = random.below(8);
                header.write(length, 3 + passes.ilog2());
                let bytes: Vec<u8> = (0..length).map(|_| random.below(256) as u8).collect();
                block.num_passes += passes;
                block.data.extend(&bytes);
                body.extend(bytes);
            }
        }
        body
    }
}

#[test]
fn random_precincts_read_as_they_were_written_in_raster_order() {
    const LAYERS: u32 = 7;
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for case in 0..400 {
        let mut written: Vec<_> = (0..1 + 2 * random.below(2))
            .map(|_| WrittenBand::new(&mut random, LAYERS))
            .collect();
        let mut bands: Vec<_> = written.iter().map(|b| band(b.width, b.height)).collect();
        for layer in 0..LAYERS {
            let mut packet = vec![0x00];
            if random.below(4) > 0
                || written
                    .iter()
                    .flat_map(|b| &b.blocks)
                    .any(|b| b.first_layer == layer)
            {
                let mut header = BioWriter::new();
                header.putbit(1);
                let bodies: Vec<_> = written
                    .iter_mut()
                    .map(|b| b.write(layer, &mut random, &mut header))
                    .collect();
                header.flush().unwrap();
                packet = header.into_vec();
                packet.extend(bodies.concat());
            }
            let read = read_plain(&packet, layer, &mut bands).unwrap();
            assert_eq!(read, packet.len(), "case {case}, layer {layer}");
        }
        for (band, written) in bands.iter().zip(&written) {
            for (block, written) in band.blocks.iter().zip(&written.blocks) {
                let included = written.first_layer < LAYERS;
                assert_eq!(block.included, included, "case {case}");
                if included {
                    assert_eq!(block.zero_bitplanes, written.zero_bitplanes, "case {case}");
                }
                assert_eq!(block.num_passes, written.num_passes, "case {case}");
                assert_eq!(block.data, written.data, "case {case}");
            }
        }
    }
}
