# block-coding

## What it is
Tier-1 coding: turning one code-block of wavelet coefficients into bytes and back, bit-plane by bit-plane, in three passes (significance propagation, magnitude refinement, cleanup) driven by context modelling. T.800 Annex D.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and checked against T.800 (11/2015 edition) and the fixtures, 2026-12-02.
- Coefficients are held as sign-magnitude `u32` (bit 31 the sign). State per sample is a struct of four booleans (significant, sign, refined, visited) on a grid with a one-sample border, so neighbours outside the block read as insignificant (D.3).
- Every pass scans in the stripe order of D.1: four rows at a time, each stripe column by column, each column top to bottom (`T1::stripe_order_into`). The encoder follows the same order.
- Workspace: the tile decoder keeps one `T1` for a whole decode (`j2k::j2k_decode_with_budget`) and makes it each code-block in turn with `T1::reset_for`, which clears it and reallocates its coefficients, flags and scan order only when the code-block does not fit them, at the next power of two, charging the decode's limit first (see [allocation-limit](allocation-limit.md)). The tile decoder reads the coefficients in place through `t1::to_signed`.
- 19 contexts: zero-coding 0..8, sign 9..13, magnitude refinement 14..16, run-length 17, uniform 18, with the initial states of Table D.7 (uniform 46, run-length 3, zero-coding context 0 at 4, the rest 0). Zero coding follows Table D.1: LL and LH driven by the horizontal neighbours, HL by the vertical ones, HH by the diagonal ones. Sign coding follows Tables D.2 and D.3 (contributions clamped to −1..1). Refinement follows Table D.4: 16 once refined, else 15 with a significant neighbour, else 14.
- Decoding: the bit-plane count comes from the caller, which takes it as Mb − P: Mb from QCD (G + ε_b − 1, Equation E-2), P from the packet header (see [packet-coding](packet-coding.md)). The passes work on twice the magnitude, so that a sample becoming significant at bit-plane `b` is `3·2^b` and each refinement adds or subtracts `2^b`. `decode_cblk_doubled` returns that doubled value, 2|q| + 2^(Mb − Nb), which the irreversible path multiplies by Δb/2 (E-6, r = 1/2; see [quantization](quantization.md)). `decode_cblk` halves it, which makes a fully decoded coefficient exact (E-7) and leaves any other at the midpoint of its open interval, r = 1/2 (E-8); the reversible path uses it. This is OpenJPEG's representation (`vendor/openjpeg/src/lib/openjp2/t1.c`, its `bpno_plus_one`, the division by 2 for reversible data and the multiplication by half the step for irreversible data).
- Bit-plane limit: `decode_cblk` refuses more than `t1::MAX_BITPLANES` (30) bit-planes with `InvalidData`, since the doubled magnitude must fit 31 bits; `tcd` checks the same constant first and turns a valid stream needing more into `UnsupportedFeature`. Samples near 30 bits can need more than 30 bit-planes in a high-pass band (the 5/3 HH gain and the RCT add bits), so `j2k`'s 30-bit precision limit does not guarantee this one; the README says so. T.800 allows Mb up to 37 (B.10.6, NOTE).
- Encoding: the bit-plane count is the position of the highest set bit of the largest magnitude. The first pass is a cleanup pass; the total is `3 * numbps - 2`. Nothing calls the encoder now (see [public-api](public-api.md)).
- Code-block styles, each honoured by the decoder (T.800 D.4 to D.7; OpenJPEG's `opj_t1_decode_cblk` read as the example):
  - Codeword segments: the decoder is given the length of each segment (`segments`, from [packet-coding](packet-coding.md)). After a pass that `CblkStyle::terminates_after` names (every pass under TERMALL; under BYPASS the fourth cleanup, then every raw refinement and every cleanup, Table D.9), the next segment starts with a fresh arithmetic decoder (`MqcDecoder::restart`) or raw reader (`restart_raw`). The contexts are kept across a termination: D.4 initializes them only at the start and on a reset.
  - BYPASS: from pass 10 on, significance propagation and refinement passes are raw bits (`CblkStyle::is_raw`, D.6): a significance bit then, if 1, a raw sign bit (D-2), with no context; refinement bits likewise.
  - RESET: the contexts are set back to Table D.7 after each arithmetic-coded pass.
  - VSC: for a sample in the last row of a stripe, the three neighbours below are read as insignificant in every context and in the neighbourhood tests (D.7, `T1::sees_south`); the encoder uses the same functions. The context functions index the flag grid directly and mask only the three south neighbours: a helper called once per neighbour made whole decodes 1 to 12% slower in 11 of 12 timings (`gray_lossless`, `rgb_layers`, check-it's proving agent, 2026-12-02).
  - SEGSYM: after each cleanup pass four symbols are decoded in the uniform context (D.5) and not compared with 0xA, as OpenJPEG does; D.5 calls a mismatch a sign of bit errors and sets no decoder action. A judgement made with #5.
  - PTERM changes only how the encoder terminates (D.4.2); the decoder does nothing for it.
- The encoder keeps its contexts across TERMALL terminations too (`MqcEncoder::restart_segment`) and resets them under RESET; it has no BYPASS and writes no segmentation symbols.

## Code
- `src/t1.rs — T1`, `T1::encode_cblk`, `T1::decode_cblk`, `T1::decode_cblk_doubled`, `T1::get_zc_ctx`, `T1::get_sc_ctx_and_spb`, `T1::get_mag_ctx`, `T1::sees_south`, `T1::get_numbps`, `T1::reset_for`, `T1::stripe_order_into`, `to_signed`, `zc_ctx_hv`, `CblkStyle`, `CblkStyle::terminates_after`, `CblkStyle::is_raw`, `Orient`, `CblkPass`, the pass functions `enc_sigpass`, `enc_refpass`, `enc_clnpass`, `dec_sigpass`, `dec_sigpass_raw`, `dec_refpass`, `dec_refpass_raw`, `refine`, `dec_clnpass`
- Tests: `tests/phase3_t1.rs`, the unit tests in `src/t1.rs`

## Reference behaviour
- Blocks of OpenJPEG-made codestreams decode to OpenJPEG's output exactly, single-layer and three-layer, with one and with several code-blocks per sub-band, and with each code-block style flag alone and all six together (`style_1` … `style_63.j2k`, `tests/reference_fixtures.rs`, 2026-12-02); `tile_lossy.j2k` has BYPASS and TERMALL on the irreversible path.
- Mutations run 2026-12-02, each red on the style fixture of its flag: ignoring VSC (`style_8`, `style_63`), not reading the segmentation symbols (`style_32`; in `style_63` RESET and TERMALL hide it), ignoring RESET (`style_2`, `style_63`), resetting the contexts at a termination (`style_4`, `style_1`), an inverted raw sign, raw passes from a later pass, or the first bypass termination one pass early (`style_1`). The pass indices of Table D.9 are checked by hand (`tests/phase3_t1.rs — bypass_terminates_and_reads_raw_passes_as_table_d9_gives`).
- Each of these, put back alone, turns those tests red: raster order in the significance or refinement pass, the old sign context for (H, V) = (0, ±1), the old refinement context order, an H+V-first HH context, no final halving (2026-12-02).
- The context functions are checked against every row of Tables D.1, D.3 and D.4 (`tests/phase3_t1.rs`), and a single coefficient decoded from one, three and six of its seven passes gives the E-8 midpoints worked by hand (`truncated_passes_reconstruct_at_the_midpoint`); decoded doubled from one, three and seven passes it gives twice the E-6 values with r = 1/2 (`doubled_decoding_keeps_the_half_step`).

## Cross-cutting invariants
- [coder-contexts-across-segments](../invariant/coder-contexts-across-segments.md) — the contexts kept across a termination, here and in the MQ coder's restarts. Encoder and decoder share the context functions and the scan order; both live here.

## Blast radius
- [mq-coder](mq-coder.md) — the context numbering and initial states are shared with it only through `types::MQC_NUMCTXS` being 19; a context added here needs that constant to follow.
- [tile-pipeline](tile-pipeline.md) — it places the decoded block in its sub-band and trusts the values to be exact on the reversible path.
- [packet-coding](packet-coding.md) — packets carry passes per layer; the block's bytes are the concatenation of its contributions.
- [quantization](quantization.md) — Mb comes from QCD's exponents and guard bits; the irreversible path dequantizes the doubled value.
- [wavelet-transform](wavelet-transform.md) — magnitudes must fit 31 bits; `set_data_from_i32` negates the input, which overflows for `i32::MIN`.

## Known holes / open
- The encoder has no BYPASS and writes no segmentation symbols, so a block it codes with either flag decodes wrongly; nothing calls the encoder (see [public-api](public-api.md)). The round trip that passed because both sides ignored BYPASS was removed with #5.
- `roishift` is accepted by `decode_cblk`; RGN is refused upstream, so it is always 0.
