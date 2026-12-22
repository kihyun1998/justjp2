# mq-coder

## What it is
The MQ binary arithmetic coder: the 47-state probability table, the encoder, and the decoder, which also reads the raw bits of BYPASS.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and its tests. The decoder's initialisation (C.3.5, Figure C.20), its byte input (C.3.4, Figure C.19; D.4.1) and its raw bits (D.6) were written from T.800's text with #27, 2026-12-22; the rest was not compared with T.800 line by line.
- `MQC_STATES` has 47 entries of (Qe, next-MPS, next-LPS, switch). A source comment, removed in #10, attributed it to "ITU-T T.800 Table D.2"; the attribution was not checked against the standard.
- Encoder and decoder each hold one state index and MPS per context, `MQC_NUMCTXS` (19) of them.
- The bit stuffed after a `0xFF` byte is written as C.2.7 (BYTEOUT) says and taken out as C.3.4 (BYTEIN) says.
- A new codeword segment keeps the contexts: `MqcDecoder::restart` and `restart_raw` start reading another segment, arithmetic-coded or raw, and `MqcEncoder::restart_segment` starts an empty buffer; the block coder calls them at each termination (see [block-coding](block-coding.md)). The decoder's `raw_decode` reads the raw passes of BYPASS (D.6).
- `MqcDecoder::next_byte` gives both readers their next byte: the bit after a 0xFF is dropped, and at a value above 0xFF8F, which D.4 keeps for markers, the reader stays there and reads 1 bits from then on. C.3.4 says so of the arithmetic decoder; D.6 says nothing of such a value in raw bits, which no conforming segment holds. The raw reader takes C.3.4's rule because every codestream had to decode as it did before #27 (the comparison under *Reference behaviour*).
- Chigh (Table C.3) has 16 bits, and a carry out of it is dropped, by `bytein`'s `wrapping_add` as by the shifts. No conforming segment makes one. After `FF 80`, C equals A × 2^16, and a later stuffed byte can then carry out: `FF 80 8B FF 89` does after 17 decisions (`tests/phase2_mqc.rs — a_carry_out_of_the_code_register_does_not_panic`), where a plain addition panics in a build that checks overflow.
- The encoder has no raw mode and no segmentation symbol. It also has `erterm`, which block coding does not call (grep, 2026-12-22): `tests/phase2_mqc.rs` alone exercises it.
- Input bound: past the end of its segment the arithmetic decoder reads the `0xFF` bytes D.4.1 extends the bit stream with, and the raw reader 1 bits, so decoding past the end never fails or indexes out of range.

## Code
- `src/mqc.rs — MqcState`, `MQC_STATES`, `MqcContext`, `MqcEncoder`, `MqcDecoder`, `MqcDecoder::next_byte`
- `src/types.rs — MQC_NUMCTXS`
- Tests: `tests/phase2_mqc.rs`

## Reference behaviour
- The decoder reads OpenJPEG-made code-blocks: every reversible fixture decodes to OpenJPEG's output, and every irreversible one to within 1 of it, raw BYPASS passes and terminated segments included (`tests/reference_fixtures.rs`, 2026-12-02).
- T.800 J.10's codestream decodes to the samples J.10.5 prints (`tests/phase11_api.rs — the_codestream_of_t800_j10_decodes_to_its_printed_samples`, 2026-12-22); a byte read into the wrong bits of the code register and an inverted conditional exchange each turn it red (mutation run, 2026-12-22).
- With #27, 2026-12-22, the decoder was compared with the one it replaced on the 49 `.j2k` and `.jp2` fixtures and 36 000 corrupted, truncated and restyled variants of them (three fixed seeds): the samples and errors agree on all. Before the raw reader took C.3.4's rule for a marker value, 40 of 4 000 variants differed.
- The encoder is checked only by round trips.

## Cross-cutting invariants
- [coder-contexts-across-segments](../invariant/coder-contexts-across-segments.md)

## Blast radius
- [block-coding](block-coding.md) — its only caller; it depends on the flush leaving a stream the decoder can read to the last pass, and on the context count.
- [tile-body-format](tile-body-format.md) — standard packet bodies must not contain a value above `0xFF8F` after an `0xFF`; that guarantee comes from this coder's flush and stuffing, and the private body never tested it.

## Known holes / open
- Whether the encoder's flush and termination produce the bytes a standard decoder expects is unverified: J.10 and the fixtures check the decoder alone.
- `MqcDecoder::new` copies its input (the roadmap's signature takes a slice); one allocation per code-block, or per pass under `TERMALL`. The decode's limit leaves this copy uncounted, as a copy made once at its exact size, one byte per input byte, held while its code-block decodes (maintainer, check-it's question on #17, 2026-12-09; [allocation-limit](allocation-limit.md)).
