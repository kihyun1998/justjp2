# rate-limiting

## What it is
Capping the size of an encoded tile. The changelog calls it "rate allocation via `max_bytes` truncation".

## Governing decisions
**None.**

## Design model
Read from the source only.
- `TcdParams.max_bytes`, when set, truncates the assembled tile body to that many bytes (`Vec::truncate`). Nothing else happens: no pass is dropped by distortion, no layer is formed, no header is rewritten.
- The public `encode` always passes `None`; the cap is reachable only by building `TcdParams` and calling `tcd` or `j2k` directly.
- The headers of the tile body are not updated after the cut, so they still declare the original block count and lengths.

## Code
- `src/tcd.rs — TcdParams::max_bytes`, the "Rate allocation" step at the end of `encode_tile`
- Tests: `tests/phase8_tcd.rs` (the `max_bytes` cases)

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-body-format](tile-body-format.md) — a cut inside the header table makes the tile fail with the truncated-header error; a cut inside the data makes the decoder slice past the end.
- [error-model](error-model.md) — that slice is one of the unchecked sites.
- [block-coding](block-coding.md) — real rate control drops trailing passes per block, which needs the per-pass byte offsets `encode_cblk` returns; without termination they all equal the final length.

## Known holes / open
- A tile encoded with a cap is never decoded by a test: `tests/phase8_tcd.rs — rate_allocation` asserts only that the output is no longer than the cap and shorter than the uncapped one. By reading, a truncated body cannot decode.
- Rate-distortion optimisation, as `roadmap.md` Step 8.2 lists it, is not built.
