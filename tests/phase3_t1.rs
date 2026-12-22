//! Phase 3 — Tier-1 EBCOT block coder tests

use justjp2::t1::*;

const NO_STYLE: CblkStyle = CblkStyle::empty();

fn zc(orient: Orient, neighbours: &[(u32, u32)]) -> usize {
    let mut t = T1::new(3, 3);
    for &(x, y) in neighbours {
        t.update_flags(x, y, false);
    }
    t.get_zc_ctx(1, 1, orient) - T1_CTXNO_ZC
}

const N: (u32, u32) = (1, 0);
const S: (u32, u32) = (1, 2);
const W: (u32, u32) = (0, 1);
const E: (u32, u32) = (2, 1);
const NW: (u32, u32) = (0, 0);
const NE: (u32, u32) = (2, 0);
const SW: (u32, u32) = (0, 2);
const SE: (u32, u32) = (2, 2);

#[test]
fn zc_context_ll_and_lh_are_driven_by_horizontal_neighbours() {
    for orient in [Orient::LL, Orient::LH] {
        assert_eq!(zc(orient, &[]), 0);
        assert_eq!(zc(orient, &[NW]), 1);
        assert_eq!(zc(orient, &[NW, SE]), 2);
        assert_eq!(zc(orient, &[N]), 3);
        assert_eq!(zc(orient, &[N, S]), 4);
        assert_eq!(zc(orient, &[W]), 5);
        assert_eq!(zc(orient, &[W, NE]), 6);
        assert_eq!(zc(orient, &[W, S]), 7);
        assert_eq!(zc(orient, &[W, E]), 8);
    }
}

#[test]
fn zc_context_hl_is_driven_by_vertical_neighbours() {
    assert_eq!(zc(Orient::HL, &[W]), 3);
    assert_eq!(zc(Orient::HL, &[W, E]), 4);
    assert_eq!(zc(Orient::HL, &[N]), 5);
    assert_eq!(zc(Orient::HL, &[N, SW]), 6);
    assert_eq!(zc(Orient::HL, &[N, E]), 7);
    assert_eq!(zc(Orient::HL, &[N, S]), 8);
}

#[test]
fn zc_context_hh_is_driven_by_diagonal_neighbours() {
    assert_eq!(zc(Orient::HH, &[]), 0);
    assert_eq!(zc(Orient::HH, &[N]), 1);
    assert_eq!(zc(Orient::HH, &[N, W]), 2);
    assert_eq!(zc(Orient::HH, &[NW]), 3);
    assert_eq!(zc(Orient::HH, &[NW, E]), 4);
    assert_eq!(zc(Orient::HH, &[NW, E, S]), 5);
    assert_eq!(zc(Orient::HH, &[NW, SE]), 6);
    assert_eq!(zc(Orient::HH, &[NW, SE, N]), 7);
    assert_eq!(zc(Orient::HH, &[NW, SE, NE]), 8);
}

fn sc(neighbours: &[((u32, u32), bool)]) -> (usize, u32) {
    let mut t = T1::new(3, 3);
    for &((x, y), negative) in neighbours {
        t.update_flags(x, y, negative);
    }
    let (ctx, xor_bit) = t.get_sc_ctx_and_spb(1, 1);
    (ctx - T1_CTXNO_SC + 9, xor_bit)
}

#[test]
fn sign_contexts_follow_table_d3() {
    let (pos, neg) = (false, true);
    assert_eq!(sc(&[(W, pos), (N, pos)]), (13, 0));
    assert_eq!(sc(&[(W, pos)]), (12, 0));
    assert_eq!(sc(&[(E, pos), (S, neg)]), (11, 0));
    assert_eq!(sc(&[(N, pos)]), (10, 0));
    assert_eq!(sc(&[]), (9, 0));
    assert_eq!(sc(&[(S, neg)]), (10, 1));
    assert_eq!(sc(&[(W, neg), (N, pos)]), (11, 1));
    assert_eq!(sc(&[(E, neg)]), (12, 1));
    assert_eq!(sc(&[(W, neg), (S, neg)]), (13, 1));
}

#[test]
fn opposite_signs_cancel_and_diagonals_do_not_count() {
    let (pos, neg) = (false, true);
    assert_eq!(sc(&[(W, pos), (E, neg)]), (9, 0));
    assert_eq!(sc(&[(W, pos), (E, pos), (N, neg)]), (11, 0));
    assert_eq!(sc(&[(NW, neg), (SE, neg)]), (9, 0));
}

#[test]
fn mag_context_first_refinement() {
    let mut t = T1::new(3, 3);
    assert_eq!(t.get_mag_ctx(1, 1), T1_CTXNO_MAG);
    t.update_flags(0, 0, false);
    assert_eq!(t.get_mag_ctx(1, 1), T1_CTXNO_MAG + 1);
}

// ── Encode/decode roundtrip tests ──

type Decode = fn(&mut T1, &[u8], u32, Orient, u32, u32, CblkStyle, &[usize]) -> justjp2::Result<()>;

fn roundtrip_passes(
    input: &[i32],
    w: u32,
    h: u32,
    orient: Orient,
    cblksty: CblkStyle,
    passes: Option<u32>,
) -> Vec<i32> {
    let decoding = Decoding {
        passes,
        roishift: 0,
        with: T1::decode_cblk,
    };
    encode_then_decode(input, w, h, orient, cblksty, decoding)
}

struct Decoding {
    passes: Option<u32>,
    roishift: u32,
    with: Decode,
}

fn encode(
    input: &[i32],
    w: u32,
    h: u32,
    orient: Orient,
    cblksty: CblkStyle,
) -> (T1, u32, Vec<u8>, Vec<CblkPass>) {
    let mut enc = T1::new(w, h);
    enc.set_data_from_i32(input);
    let numbps = enc.get_numbps();
    let (encoded, coded) = enc.encode_cblk(orient, cblksty);
    (enc, numbps, encoded, coded)
}

fn encode_then_decode(
    input: &[i32],
    w: u32,
    h: u32,
    orient: Orient,
    cblksty: CblkStyle,
    decoding: Decoding,
) -> Vec<i32> {
    let (_, numbps, encoded, coded) = encode(input, w, h, orient, cblksty);
    let mut segments = Vec::new();
    let mut start = 0;
    for (i, pass) in coded.iter().enumerate() {
        if cblksty.terminates_after(i as u32) || i + 1 == coded.len() {
            segments.push(pass.rate - start);
            start = pass.rate;
        }
    }

    let mut dec = T1::new(w, h);
    (decoding.with)(
        &mut dec,
        &encoded,
        decoding.passes.unwrap_or(coded.len() as u32),
        orient,
        decoding.roishift,
        numbps,
        cblksty,
        &segments,
    )
    .unwrap();
    dec.get_data_as_i32()
}

fn roundtrip_styled(input: &[i32], w: u32, h: u32, orient: Orient, cblksty: CblkStyle) -> Vec<i32> {
    roundtrip_passes(input, w, h, orient, cblksty, None)
}

fn roundtrip(input: &[i32], w: u32, h: u32, orient: Orient) -> Vec<i32> {
    roundtrip_styled(input, w, h, orient, NO_STYLE)
}

const MIXED_4X4: [i32; 16] = [
    42, -17, 0, 100, -55, 23, 7, -1, 0, 0, 63, -63, 31, -31, 15, -15,
];

#[test]
fn encode_decode_zero_block() {
    let input = vec![0i32; 16];
    assert_eq!(roundtrip(&input, 4, 4, Orient::LL), input);
}

#[test]
fn encode_decode_constant_block() {
    let input = vec![8i32; 16];
    assert_eq!(roundtrip(&input, 4, 4, Orient::LL), input);
}

#[test]
fn encode_decode_gradient() {
    let input: Vec<i32> = (0..16).collect();
    assert_eq!(roundtrip(&input, 4, 4, Orient::LL), input);
}

#[test]
fn encode_decode_mixed_signs_every_orientation() {
    for orient in [Orient::LL, Orient::HL, Orient::LH, Orient::HH] {
        assert_eq!(roundtrip(&MIXED_4X4, 4, 4, orient), MIXED_4X4, "{orient:?}");
    }
}

#[test]
fn encode_decode_64x64() {
    let n = 64 * 64;
    let input: Vec<i32> = (0..n)
        .map(|i| {
            let v = (i * 7 + 13) % 201 - 100;
            if i % 5 == 0 {
                0
            } else {
                v
            }
        })
        .collect();
    assert_eq!(roundtrip(&input, 64, 64, Orient::HH), input);
}

#[test]
fn encode_decode_heights_that_end_in_a_partial_stripe() {
    for h in [1u32, 2, 3, 5, 6, 7, 9] {
        let w = 5u32;
        let input: Vec<i32> = (0..w * h)
            .map(|i| ((i * 37 + 11) % 61) as i32 - 30)
            .collect();
        assert_eq!(roundtrip(&input, w, h, Orient::LH), input, "height {h}");
    }
}

#[test]
fn encode_decode_signed() {
    let input: Vec<i32> = (-8..8).collect();
    assert_eq!(roundtrip(&input, 4, 4, Orient::LL), input);
}

#[test]
fn truncated_passes_reconstruct_at_the_midpoint() {
    let input = [6];
    let decode = |passes| roundtrip_passes(&input, 1, 1, Orient::LL, NO_STYLE, Some(passes))[0];
    assert_eq!(decode(1), 6);
    assert_eq!(decode(3), 7);
    assert_eq!(decode(6), 6);
    assert_eq!(decode(7), 6);

    let input = [-5];
    let decode = |passes| roundtrip_passes(&input, 1, 1, Orient::LL, NO_STYLE, Some(passes))[0];
    assert_eq!(decode(1), -6);
    assert_eq!(decode(3), -5);
    assert_eq!(decode(6), -5);
}

#[test]
fn doubled_decoding_keeps_the_half_step() {
    let decode = |input: i32, passes| {
        let input = [input];
        let decoding = Decoding {
            passes: Some(passes),
            roishift: 0,
            with: T1::decode_cblk_doubled,
        };
        encode_then_decode(&input, 1, 1, Orient::LL, NO_STYLE, decoding)[0]
    };
    assert_eq!(decode(6, 1), 12);
    assert_eq!(decode(6, 3), 14);
    assert_eq!(decode(6, 7), 13);
    assert_eq!(decode(-5, 1), -12);
    assert_eq!(decode(-5, 7), -11);
}

#[test]
fn multiple_passes_count() {
    // Verify pass count = 3 * numbps - 2
    let mut t = T1::new(4, 4);
    let input = vec![15i32; 16]; // numbps = 4
    t.set_data_from_i32(&input);
    let numbps = t.get_numbps();
    assert_eq!(numbps, 4);

    let (_, passes) = t.encode_cblk(Orient::LL, NO_STYLE);
    let expected = 3 * numbps - 2;
    assert_eq!(
        passes.len() as u32,
        expected,
        "expected {} passes for {} bitplanes, got {}",
        expected,
        numbps,
        passes.len()
    );

    // Verify pass types cycle: 2, 0, 1, 2, 0, 1, ...
    for (i, pass) in passes.iter().enumerate() {
        // First pass is always cleanup (2), then sig(0), ref(1), cln(2), ...
        let expected_type = match i {
            0 => 2u8,
            _ => [0u8, 1, 2][(i - 1) % 3],
        };
        assert_eq!(
            pass.pass_type, expected_type,
            "pass {} should be type {}, got {}",
            i, expected_type, pass.pass_type
        );
    }
}

#[test]
fn too_many_bitplanes_is_an_error() {
    let mut t = T1::new(1, 1);
    assert!(t
        .decode_cblk(&[], 1, Orient::LL, 0, 31, NO_STYLE, &[])
        .is_err());
    assert!(t
        .decode_cblk(&[], 1, Orient::LL, 0, 30, NO_STYLE, &[])
        .is_ok());
    assert!(t
        .decode_cblk(&[], 1, Orient::LL, 7, 30, NO_STYLE, &[])
        .is_ok());
}

fn maxshift(input: i32, passes: u32, decode: Decode) -> i32 {
    let decoding = Decoding {
        passes: Some(passes),
        roishift: 3,
        with: decode,
    };
    encode_then_decode(&[input], 1, 1, Orient::LL, NO_STYLE, decoding)[0]
}

#[test]
fn maxshift_scales_a_region_coefficient_back_as_h1_says() {
    assert_eq!(maxshift(5 << 3, 16, T1::decode_cblk), 5);
    assert_eq!(maxshift(5 << 3, 16, T1::decode_cblk_doubled), 11);
    assert_eq!(maxshift(-(5 << 3), 16, T1::decode_cblk), -5);
    assert_eq!(maxshift(5 << 3, 1, T1::decode_cblk_doubled), 12);
    assert_eq!(maxshift(5 << 3, 4, T1::decode_cblk_doubled), 10);
    assert_eq!(maxshift(42, 16, T1::decode_cblk_doubled), 11);
    assert_eq!(maxshift(1 << 3, 1, T1::decode_cblk), 1);
}

#[test]
fn maxshift_keeps_a_background_coefficient_as_h1_says() {
    assert_eq!(maxshift(5, 7, T1::decode_cblk), 5);
    assert_eq!(maxshift(5, 7, T1::decode_cblk_doubled), 11);
    assert_eq!(maxshift(-7, 7, T1::decode_cblk), -7);
    assert_eq!(maxshift(6, 3, T1::decode_cblk_doubled), 14);
    assert_eq!(maxshift(4, 1, T1::decode_cblk_doubled), 12);
    assert_eq!(maxshift(0, 1, T1::decode_cblk), 0);
}

// ── Code-block style mode tests ──

#[test]
fn bypass_terminates_and_reads_raw_passes_as_table_d9_gives() {
    let style = CblkStyle::BYPASS;
    let terminated: Vec<u32> = (0..19).filter(|&p| style.terminates_after(p)).collect();
    assert_eq!(terminated, [9, 11, 12, 14, 15, 17, 18]);
    let raw: Vec<u32> = (0..19).filter(|&p| style.is_raw(p)).collect();
    assert_eq!(raw, [10, 11, 13, 14, 16, 17]);
}

#[test]
fn termall_terminates_every_pass() {
    assert!((0..40).all(|p| CblkStyle::TERMALL.terminates_after(p)));
    assert!((0..40).all(|p| !CblkStyle::empty().terminates_after(p)));
    assert!((0..40).all(|p| !CblkStyle::empty().is_raw(p)));
}

#[test]
fn reset_with_termall_mode() {
    assert_eq!(
        roundtrip_styled(
            &MIXED_4X4,
            4,
            4,
            Orient::LL,
            CblkStyle::RESET | CblkStyle::TERMALL
        ),
        MIXED_4X4
    );
}

#[test]
fn vsc_mode() {
    let input: Vec<i32> = (0..64).map(|i| (i * 37 % 61) - 30).collect();
    assert_eq!(
        roundtrip_styled(&input, 8, 8, Orient::HH, CblkStyle::VSC),
        input
    );
}

#[test]
fn reset_mode() {
    // RESET: MQC contexts reset after every pass
    assert_eq!(
        roundtrip_styled(&MIXED_4X4, 4, 4, Orient::LL, CblkStyle::RESET),
        MIXED_4X4
    );
}

#[test]
fn termall_mode() {
    // TERMALL: flush after every pass
    assert_eq!(
        roundtrip_styled(&MIXED_4X4, 4, 4, Orient::LL, CblkStyle::TERMALL),
        MIXED_4X4
    );
}

#[test]
fn a_t1_used_before_decodes_as_a_new_one() {
    let (mut used, numbps, bytes, passes) = encode(&MIXED_4X4, 4, 4, Orient::LL, NO_STYLE);
    let decode = |t: &mut T1, passes: u32| {
        t.decode_cblk(&bytes, passes, Orient::LL, 0, numbps, NO_STYLE, &[])
            .unwrap();
        t.get_data_as_i32()
    };
    let first_pass = decode(&mut T1::new(4, 4), 1);
    assert_eq!(decode(&mut used, 1), first_pass);
    assert_eq!(decode(&mut used, passes.len() as u32), MIXED_4X4);
}

#[test]
fn a_segment_length_past_the_end_of_the_data_stops_at_it() {
    let (_, numbps, bytes, passes) = encode(&MIXED_4X4, 4, 4, Orient::LL, NO_STYLE);
    let mut dec = T1::new(4, 4);
    dec.decode_cblk(
        &bytes,
        passes.len() as u32,
        Orient::LL,
        0,
        numbps,
        NO_STYLE,
        &[bytes.len() + 1],
    )
    .unwrap();
    assert_eq!(dec.get_data_as_i32(), MIXED_4X4);
}
