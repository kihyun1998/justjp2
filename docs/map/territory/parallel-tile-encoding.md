# parallel-tile-encoding

## What it is
Encoding the tiles of one image on several threads. The roadmap's Step 12.3 names it multithreading.

## Governing decisions
**None.**

## Design model
Read from the source only.
- Both encoders collect the tile rectangles, run `tcd::encode_tile` over them with rayon's `par_iter`, collect the results in order, and write them to the stream sequentially. An error in any tile fails the whole encode.
- It uses rayon's global thread pool; the crate exposes no thread-count or opt-out setting, and `rayon` is an unconditional dependency.
- Decoding is single-threaded: the tile loop in `j2k_decode_with_reduce` is sequential. Nothing inside a tile is parallel either (no per-code-block or per-row parallelism).
- With the public `encode`, there is always exactly one tile, so the parallel path does no parallel work there.

## Code
- `src/j2k.rs — j2k_encode`, `j2k_encode_tiled` (the `par_iter` blocks)
- `Cargo.toml` — the `rayon` dependency
- Tests: `tests/phase12_threads.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [tiling](tiling.md) — safe only while a tile's encode reads shared input and writes nothing shared.
- [tile-pipeline](tile-pipeline.md) — `encode_tile` must stay free of global state; a cache or a shared buffer added there becomes a data race or a lock here.
- [crate-packaging](crate-packaging.md) — `rayon` cannot be compiled out, which decides whether the crate builds for targets without threads.

## Known holes / open
- The roadmap lists parallel decoding, row/column-parallel DWT and per-code-block T1 under the same step and marks the step done; only parallel tile encoding exists.
- No feature flag guards `rayon`. justpdf ships a wasm binding that depends on this crate (kihyun1998/justpdf#230, 2026-10-06); whether rayon's pool works on that target was not checked.
