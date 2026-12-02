# coder-contexts-across-segments

## The fact
A codeword segment ends where a coding pass is terminated (every pass under TERMALL; under BYPASS where the next pass switches between raw and arithmetic coding, Table D.9). The next segment starts a fresh arithmetic decoder or raw reader on its own bytes, and the 19 contexts keep the states they had. They return to Table D.7 only at the start of a code-block and, under RESET, after each arithmetic-coded pass (T.800 D.4; OpenJPEG's `opj_t1_decode_cblk` does the same).

## Why it is cross-cutting
The fact holds on both sides of the coder, in two territories: the block decoder and encoder in `t1`, and the MQ coder's segment restarts in `mqc`. Before #5 both coders reset the contexts at every termination, so their round trip agreed and passed while each was wrong against T.800; only a stream from another encoder showed it. Where segments end is shared the same way between the packet reader and the block decoder, through one function.

## Territories it holds in
- [block-coding](../territory/block-coding.md) — `T1::decode_cblk` and `decode_cblk_doubled` restart the decoder after each pass `CblkStyle::terminates_after` names and keep the contexts; `T1::encode_cblk` does the same under TERMALL; both reset under RESET.
- [mq-coder](../territory/mq-coder.md) — `MqcDecoder::restart`, `MqcDecoder::restart_raw` and `MqcEncoder::restart_segment` start a segment and leave the contexts as they are; `resetstates` is the only reset.
- [packet-coding](../territory/packet-coding.md) — `t2::read_packet` cuts the lengths at the same passes, through `CblkStyle::terminates_after`.

## What a violation looks like
A TERMALL or BYPASS stream from another encoder that decodes to wrong samples from the first terminated pass on, while this crate's own encode-decode round trip still passes. `style_4.j2k` and `style_1.j2k` are such streams; RESET hides it in `style_63.j2k`.

## Discovery history
- With #5, 2026-12-02: `style_4.j2k` (TERMALL, from OpenJPEG 2.5.4) decoded wrongly while `tests/phase3_t1.rs`'s round trip passed. Both coders were changed to keep the contexts; resetting them at a termination turns `code_block_style_termination_on_each_pass` and `code_block_style_bypass` red, and dropping the kept contexts from `MqcEncoder::restart_segment` turns `termall_mode` red.
