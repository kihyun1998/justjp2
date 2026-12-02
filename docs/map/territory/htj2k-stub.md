# htj2k-stub

## What it is
A placeholder for High-Throughput JPEG 2000 (Part 15): a decoder state struct, a block-decode function that always fails, a test for the HT bit in the code-block style, and reading and writing of the CAP marker segment.

## Governing decisions
**None.** Part 15 is ITU-T T.814, which `docs/agents/thegraph.md` does not list as a source.

## Design model
Read from the source only. **Nothing in `src/` calls this module** (2026-12-02); only `tests/phase12_htj2k.rs` does.
- `ht_decode_cblk` returns `Err("HTJ2K decoding not yet implemented")` as a `String`, not a `Jp2Error`.
- `HtDecoder` is a struct of six public counters with a zeroing constructor and no methods that decode.
- `is_htj2k` tests bit `0x40` of the code-block style byte.
- `read_cap` reads `Lcap`, `Pcap` and one 16-bit word per set bit of `Pcap`, and rejects a length that does not match; `write_cap` writes the same without the marker code. The marker code itself (`0xFF50`, per the doc comment) is not among the constants in `marker.rs`.
- Input bound: `read_cap` reads at most 32 capability words, bounded by the bits of `Pcap`.

## Code
- `src/htj2k.rs — HtDecoder`, `ht_decode_cblk`, `is_htj2k`, `CapMarker`, `read_cap`, `write_cap`
- Tests: `tests/phase12_htj2k.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [codestream-framing](codestream-framing.md) — an HT codestream is not detected: CAP is skipped as an unknown segment and the style byte is dropped, so its blocks would be handed to the MQ-based coder.
- [block-coding](block-coding.md) — HT replaces the block coder per code-block; the dispatch point would be where the pipeline builds a `T1`.
- [error-model](error-model.md) — the `String` error does not convert to `Jp2Error`.

## Known holes / open
- No HT block decoding exists. The roadmap marks the step "✅ (stub + CAP marker)".
- An HT input fails late and for an unrelated reason instead of with `UnsupportedFeature`.
