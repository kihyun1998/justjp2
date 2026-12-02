# block-coding

## What it is
Tier-1 coding: turning one code-block of wavelet coefficients into bytes and back, bit-plane by bit-plane, in three passes (significance propagation, magnitude refinement, cleanup) driven by context modelling. T.800 Annex D.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and checked against T.800 (11/2015 edition) and the fixtures, 2026-12-02.
- Coefficients are held as sign-magnitude `u32` (bit 31 the sign). State per sample is a struct of four booleans (significant, sign, refined, visited) on a grid with a one-sample border, so neighbours outside the block read as insignificant (D.3).
- Every pass scans in the stripe order of D.1: four rows at a time, each stripe column by column, each column top to bottom (`T1::stripe_order`). The encoder follows the same order.
- 19 contexts: zero-coding 0..8, sign 9..13, magnitude refinement 14..16, run-length 17, uniform 18, with the initial states of Table D.7 (uniform 46, run-length 3, zero-coding context 0 at 4, the rest 0). Zero coding follows Table D.1: LL and LH driven by the horizontal neighbours, HL by the vertical ones, HH by the diagonal ones. Sign coding follows Tables D.2 and D.3 (contributions clamped to −1..1). Refinement follows Table D.4: 16 once refined, else 15 with a significant neighbour, else 14.
- Decoding: the bit-plane count comes from the caller, which takes it as Mb − P: Mb from QCD (G + ε_b − 1, Equation E-2), P from the packet header (see [packet-coding](packet-coding.md)). The passes work on twice the magnitude, so that a sample becoming significant at bit-plane `b` is `3·2^b` and each refinement adds or subtracts `2^b`. `decode_cblk_doubled` returns that doubled value, 2|q| + 2^(Mb − Nb), which the irreversible path multiplies by Δb/2 (E-6, r = 1/2; see [quantization](quantization.md)). `decode_cblk` halves it, which makes a fully decoded coefficient exact (E-7) and leaves any other at the midpoint of its open interval, r = 1/2 (E-8); the reversible path uses it. This is OpenJPEG's representation (`vendor/openjpeg/src/lib/openjp2/t1.c`, its `bpno_plus_one`, the division by 2 for reversible data and the multiplication by half the step for irreversible data).
- Bit-plane limit: `decode_cblk` refuses more than `t1::MAX_BITPLANES` (30) bit-planes with `InvalidData`, since the doubled magnitude must fit 31 bits; `tcd` checks the same constant first and turns a valid stream needing more into `UnsupportedFeature`. Samples near 30 bits can need more than 30 bit-planes in a high-pass band (the 5/3 HH gain and the RCT add bits), so `j2k`'s 30-bit precision limit does not guarantee this one; the README says so. T.800 allows Mb up to 37 (B.10.6, NOTE).
- Encoding: the bit-plane count is the position of the highest set bit of the largest magnitude. The first pass is a cleanup pass; the total is `3 * numbps - 2`. Nothing calls the encoder now (see [public-api](public-api.md)).
- Of the `CblkStyle` flags, `TERMALL` and `RESET` change behaviour. `BYPASS`, `VSC`, `PTERM` and `SEGSYM` are declared and no code reads them; the decoder is never handed any flag, since [codestream-framing](codestream-framing.md) refuses a non-zero code-block style.

## Code
- `src/t1.rs — T1`, `T1::encode_cblk`, `T1::decode_cblk`, `T1::decode_cblk_doubled`, `T1::get_zc_ctx`, `T1::get_sc_ctx_and_spb`, `T1::get_mag_ctx`, `T1::get_numbps`, `T1::stripe_order`, `zc_ctx_hv`, `CblkStyle`, `Orient`, `CblkPass`, the pass functions `enc_sigpass`, `enc_refpass`, `enc_clnpass`, `dec_sigpass`, `dec_refpass`, `dec_clnpass`
- Tests: `tests/phase3_t1.rs`, the unit tests in `src/t1.rs`

## Reference behaviour
- Blocks of OpenJPEG-made codestreams decode to OpenJPEG's output exactly, single-layer and three-layer, with one and with several code-blocks per sub-band (`tests/reference_fixtures.rs`, 2026-12-02).
- Each of these, put back alone, turns those tests red: raster order in the significance or refinement pass, the old sign context for (H, V) = (0, ±1), the old refinement context order, an H+V-first HH context, no final halving (2026-12-02).
- The context functions are checked against every row of Tables D.1, D.3 and D.4 (`tests/phase3_t1.rs`), and a single coefficient decoded from one, three and six of its seven passes gives the E-8 midpoints worked by hand (`truncated_passes_reconstruct_at_the_midpoint`); decoded doubled from one, three and seven passes it gives twice the E-6 values with r = 1/2 (`doubled_decoding_keeps_the_half_step`).

## Cross-cutting invariants
**None.** Encoder and decoder share the context functions and the scan order; both live here.

## Blast radius
- [mq-coder](mq-coder.md) — the context numbering and initial states are shared with it only through `types::MQC_NUMCTXS` being 19; a context added here needs that constant to follow.
- [tile-pipeline](tile-pipeline.md) — it places the decoded block in its sub-band and trusts the values to be exact on the reversible path.
- [packet-coding](packet-coding.md) — packets carry passes per layer; the block's bytes are the concatenation of its contributions.
- [quantization](quantization.md) — Mb comes from QCD's exponents and guard bits; the irreversible path dequantizes the doubled value.
- [wavelet-transform](wavelet-transform.md) — magnitudes must fit 31 bits; `set_data_from_i32` negates the input, which overflows for `i32::MIN`.

## Known holes / open
- `BYPASS` is advertised (changelog of 0.1.0) and not implemented here; its test passes because both sides ignore the flag. The raw coding it would call exists in [mq-coder](mq-coder.md). Tracked: #5.
- `roishift` is accepted by `decode_cblk`; RGN is refused upstream, so it is always 0.
