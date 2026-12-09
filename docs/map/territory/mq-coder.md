# mq-coder

## What it is
The MQ binary arithmetic coder: the 47-state probability table, the encoder, and the decoder, with a raw (bypass) mode on both sides.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and its tests; not compared with T.800 or OpenJPEG in this repo.
- `MQC_STATES` has 47 entries of (Qe, next-MPS, next-LPS, switch). A source comment, removed in #10, attributed it to "ITU-T T.800 Table D.2"; the attribution was not checked against the standard.
- Encoder and decoder each hold one state index and MPS per context, `MQC_NUMCTXS` (19) of them.
- The encoder starts its buffer with one dummy byte; a source comment, removed in #10, gave the reason as OpenJPEG's `bp = start - 1` pattern. Byte stuffing after `0xFF` is done in `byteout` and undone in `bytein`.
- A new codeword segment keeps the contexts: `MqcDecoder::restart` and `restart_raw` start reading another segment, arithmetic-coded or raw, and `MqcEncoder::restart_segment` starts an empty buffer; the block coder calls them at each termination (see [block-coding](block-coding.md)). The decoder's `raw_decode` reads the raw passes of BYPASS, dropping the bit after a 0xFF.
- The encoder also has `bypass_init` / `bypass_enc` / `bypass_flush`, `erterm`, `restart_init` and `segmark`; block coding calls none of them (grep, 2026-12-02): they are exercised by `tests/phase2_mqc.rs` only.
- Input bound: `MqcDecoder::new` copies the segment it is given and appends two `0xFF` bytes; `bytein` stops advancing at that pair, so decoding past the end yields fill bits and never fails or indexes out of range.

## Code
- `src/mqc.rs — MqcState`, `MQC_STATES`, `MqcContext`, `MqcEncoder`, `MqcDecoder`
- `src/types.rs — MQC_NUMCTXS`
- Tests: `tests/phase2_mqc.rs`

## Reference behaviour
- The decoder reads OpenJPEG-made code-blocks: every reversible fixture decodes to OpenJPEG's output, and every irreversible one to within 1 of it, raw BYPASS passes and terminated segments included (`tests/reference_fixtures.rs`, 2026-12-02). The encoder is checked only by round trips; no known-answer vector from the standard is in the repo.

## Cross-cutting invariants
- [coder-contexts-across-segments](../invariant/coder-contexts-across-segments.md)

## Blast radius
- [block-coding](block-coding.md) — its only caller; it depends on the flush leaving a stream the decoder can read to the last pass, and on the context count.
- [tile-body-format](tile-body-format.md) — standard packet bodies must not contain a value above `0xFF8F` after an `0xFF`; that guarantee comes from this coder's flush and stuffing, and the private body never tested it.

## Known holes / open
- Whether the table, the flush and the termination produce the bytes a standard decoder expects is unverified; the first evidence either way would be a known-answer test.
- `MqcDecoder::new` copies its input (the roadmap's signature takes a slice); one allocation per code-block, or per pass under `TERMALL`. The decode's limit leaves this copy uncounted, as a copy made once at its exact size, one byte per input byte, held while its code-block decodes (maintainer, check-it's question on #17, 2026-12-09; [allocation-limit](allocation-limit.md)).
