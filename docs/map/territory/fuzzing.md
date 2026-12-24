# fuzzing

## What it is
The `fuzz/` crate and the workflow that runs it every day: a search for inputs of a shape nobody has thought of that make a decode panic, run out of memory, do more work than [bounded-work](../invariant/bounded-work.md) allows, or take over a second.

## Governing decisions
All of the maintainer's, 2026-12-23, #30 but where another is named:
- Two targets, mutated bytes and assembled codestreams, and a third, `features`, for what the assembled one leaves out, rather than more choices in that one: more to choose from thins out its search (#31). Each is run for 10 minutes a day on Linux and by hand, and not on a push or a pull request.
- Each decode has a limit of 4 MB. A timeout fails a run only when the input takes more than 1 second in a plain release build.
- A failing run uploads its input as an artifact and opens no issue.
- Once its cause is fixed, an input is kept as a test that builds it in code, or, where that is hard, as a file in a folder of its own that one test replays, not in `tests/fixtures/`. The replay test and its folder do not exist: no input has been found yet, and the first one makes them.

## Design model
- `bytes` mutates the `.j2k` and `.jp2` files of `tests/fixtures/`. `assembled` reads up to 160 bytes as choices and writes a J2K codestream from them (`assembled::codestream`): the counts of components, layers, resolutions, tiles and tile-parts, the size of a tile in code-blocks, the sub-sampling, a POC in the main header and in each tile-part, and runs of packet bytes. Counts are drawn by their number of bits, so that several are often large at once.
- What `assembled` writes is well formed but for its packet bytes, which the choices give: of 4 000 random inputs none was refused by a check of the headers (2026-12-23). Tiles and tile-parts that do not fit 2 MiB are not declared.
- `features` reads up to 200 bytes as choices and writes what `assembled` leaves out (`features::codestream`): COC, QCC and RGN for a run of components, in the main header, in each tile or in both, in index order or not; packet headers in the tile data, in PPM or in PPT, cut into segments of a chosen length and written in index order or not; SOP, EPH, precinct sizes, code-block styles, the 9/7 transform and the component transform; and up to 255 tile-parts, since the work over the PPM entries and the PPT segments of a tile grows with them. The counts, the POCs and the packet runs are drawn as `assembled` draws them (`choices::Choices`), and both write through `codestream::Codestream`.
- Its packets are either runs of one header byte, as in `assembled`, or, where a tile has few enough, packets that include every code-block, with coded bytes taken from the choices. The latter follow the tile's own packet order and geometry, so that in a codestream of one tile they decode: of 264 in a sample, 204 did and 60 went past the limit (2026-12-24). Tiles after the first repeat its bytes, which fit only where their geometry is the same.
- The volume of those packets is capped (`MAX_CODED_LEN`, `MAX_CODED_SAMPLE_PASSES`). Without the caps a 10-minute run on `master` had 21 timeouts, none over 207 ms in a release build, and got through 52 206 inputs in 3 processes: the time went into writing headers bit by bit, up to 91 ms for one input, and into coding passes without data. With them a minute of 6 processes got through 19 001 inputs and `assembled` 15 541 (2026-12-24).
- Of 4 000 codestreams that `features` made from random choices, 696 decode without an error, 2 468 go past the 4 MB limit and none is refused by a check of the headers (2026-12-24; `assembled`: 915 and 2 309 of 4 000). Of the 4 000, by feature:

| Holds | Codestreams | Decode |
|---|---|---|
| COC | 1 766 | 340 |
| QCC | 2 309 | 470 |
| RGN | 1 703 | 356 |
| PPM | 730 | 161 |
| PPM out of index order | 298 | 36 |
| PPT | 675 | 123 |
| PPT out of index order | 227 | 34 |
| SOP allowed / written | 1 132 / 383 | 243 / 85 |
| EPH | 1 106 | 206 |
| precinct sizes | 2 232 | 398 |
| a code-block style | 2 247 | 428 |
| the 9/7 transform | 2 611 | 393 |
| the component transform | 417 | 25 |

- Three choices of the assembler decide what it reaches, each measured on the old versions, 10 minutes a run (2026-12-23). A run of packet bytes is by default as long as the tile has packets when each resolution has one precinct, and half of the inputs have one component: without them the slowest input of #21's cause took 0.7 to 0.9 s on a machine at rest. At a cap of 512 or 768 KiB instead of 2 MiB the slowest of #22's took 0.9 to 1.0 s, since that work grows with the POCs that fit.
- Every target goes through `justjp2_fuzz::decode`. It asserts that the work counted is at most 20 steps for each byte of input or charge, plus 2 for each bit of the input. The invariant bounds work by a constant it does not give; 20 is above the most a sound decode is known to reach, 4.55 steps a byte measured and about 18 derived ([packet-order](packet-order.md)). At first it was 2, and a sound input of 39 bytes, found by a reviewer and not by the fuzzer, went past it at 4.51. A decode of the 4 MB limit and 2 MiB of input counts at most some 160 million steps within the bound, so a smaller excess is not reported, whatever it costs, unless it takes over a second. The most among the inputs kept from 10 minutes on `master` was 1.45 (2026-12-23).
- `Budget::work` exists outside the unit tests only under `cfg(fuzzing)`, which cargo-fuzz sets, so the public API does not have it. `Cargo.toml` registers the name; without that, clippy's `-D warnings` fails in CI.
- `fuzz/run.sh <target> <seconds> <processes>` is what the workflow runs, and runs the same by hand on Linux with cargo-fuzz and a nightly toolchain (`RUSTUP_TOOLCHAIN=nightly`). It builds with no sanitizer, since the crate has no `unsafe`, and gives each process 512 MiB, where a sound one uses about 40.
- The fuzzing build stops an input after 2 s. `fuzz/examples/time.rs` then decodes each such input in a plain release build, and times those over 1 second again, up to five times 15 s apart, and takes the fastest: one input took from 0.4 to 3.2 s from run to run on a machine other work was using. It gives up on a decode at 20 s. To time an uploaded input: `cargo run --release --manifest-path fuzz/Cargo.toml --example time -- <target> <file>`.
- The corpus is carried from day to day in the Actions cache, at most 500 files of it, picked at random. The fuzzer reads the whole corpus before it searches, and that counts toward the 10 minutes: 1 529 files of `assembled` took about 2 minutes, and 500 took 10 to 40 s (WSL, 2026-12-23).

## Code
- `fuzz/src/lib.rs — decode`, `assert_work_is_bounded`; `fuzz/src/assembled.rs — codestream`; `fuzz/src/features.rs — codestream`; `fuzz/src/packets.rs — Packets`, `Contribution`, the packets `features` writes
- `fuzz/src/choices.rs — Choices`; `fuzz/src/codestream.rs — Codestream`, `Split`, what the two assembling targets share
- `fuzz/fuzz_targets/bytes.rs`, `fuzz/fuzz_targets/assembled.rs`, `fuzz/fuzz_targets/features.rs`, `fuzz/examples/time.rs`, `fuzz/run.sh`
- `.github/workflows/fuzz.yml`
- `src/budget.rs — Budget::work`

## Reference behaviour
On the old versions of this crate: `assembled`, 10 minutes from an empty corpus with 3 processes on each version, in WSL on a 16-thread machine, 2026-12-23. The slowest inputs of each run were then timed on all four versions, the fastest of up to five times; an input's cause is the fix after which it is fast.

| Cause | Found on | Slowest there | With the cause fixed | Inputs over 1 second in the run |
|---|---|---|---|---|
| #20 | before #20 (`d61ac90~1`) | over 20 s | 3 ms | 26 |
| #21 | #20 fixed (`d61ac90`) | 6 340 ms | 1 ms | 10 |
| #22 | #21 fixed too (`1a9d3d5`) | 5 727 ms, 2 470 ms in the run | 11 ms | 1 |

One run does not always find each cause. Repeated once the same day with the committed harness, the last two versions at once with 3 processes each, timed as the fastest of three: the run on `d61ac90` found #21's cause again (4 181 ms, 5 ms with it fixed) and #22's in inputs of 1 267 to 2 684 ms on `1a9d3d5`, at most 8 ms on `master`; the run on `1a9d3d5` itself found nothing over 1 second, its slowest being 275 ms.

On `master` (14fd526) `assembled` and `bytes` ran 10 minutes with no failure and no timeout; the slowest input kept took 129 ms.

Each kind of failure was watched on a copy of `master` with a defect put in: without the box length check `bytes` found a panic, with `t2::read_bodies` visiting every code-block of an empty packet `assembled` found work past the bound in 16 s, at 62 steps a byte, and with the limit never refusing `assembled` ran out of memory.

No version with a slow loop over COC, RGN, PPM or PPT is known, so `features` was watched on copies of `master` (344067e) with one put in (#31): 10 minutes from an empty corpus with 3 processes, two runs at a time, in WSL on the same machine, 2026-12-24. Found is an input over 1 second in the run that is also over 1 second at rest; each was then timed at rest, up to five times in the copy and once on `master`. The first find is counted from the run's first corpus file.

| Defect | Runs that found it | First find | At rest, in the copy | On `master` |
|---|---|---|---|---|
| COC: the list kept is sorted again after each COC | 2 of 2 | 270 s, 194 s | 1 889 to 4 719 ms | 2 to 6 ms |
| RGN: the same, after each RGN | 2 of 2 | 550 s, 108 s | 1 204 to 2 405 ms | 2 to 9 ms |
| PPM: each tile-part's entry looked for from the first entry | 2 of 2 | 116 s, 63 s | 2 067 ms to over 20 s | 3 to 34 ms |
| PPT: the tile's joined headers read again after each segment | 2 of 2 | 290 s, 249 s | 1 102 to 4 757 ms | 0 to 1 ms |
| COC: each one compared with every one kept | 0 of 1 | | 212 ms, in the run | |
| RGN: the same | 0 of 1 | | 600 ms | 5 ms |

The last two show what the 1 second bar lets through: at 16 384 components a header, a comparison with every one kept costs too little to pass it. The run on RGN did report an input, since the machine was in use when it was timed.

On `master` `features` ran 10 minutes with no failure and 3 timeouts, the slowest 70 ms in a release build at rest; the most work among the inputs kept was 0.71 steps a byte.

Of libFuzzer as libfuzzer-sys 0.4.13 carries it, read from its source and run, 2026-12-23:
- Its timeout handler runs in a signal and calls `malloc`. Where the signal comes while the decode holds `malloc`'s lock, the process waits for itself for ever, and the run with it. It happened once in the first three 10-minute runs. A target that only allocates hung in 4 of 6 tries, and in none of 6 with an allocator of its own for the Rust side, which is why `fuzz/src/lib.rs` sets `dlmalloc` as theirs in the fuzzing build.
- With `-fork`, the exit code is the last child's: 70 where that child timed out, though timeouts are ignored, and 0 where an input of the corpus crashes while the corpus is read. `run.sh` therefore goes by the files left in `fuzz/artifacts/`, and by the code only where there are none.

## Cross-cutting invariants
- [bounded-work](../invariant/bounded-work.md) — the bound the targets assert.
- [input-bounded-sizes](../invariant/input-bounded-sizes.md) — what running out of memory at a limit of 4 MB would break.

## Blast radius
- [allocation-limit](allocation-limit.md) — the targets call `j2k_decode_with_budget` and `jp2_decode_with_budget` with a `Budget` of their own; renaming either breaks `fuzz/`, which no push or pull request builds.
- [codestream-framing](codestream-framing.md) — `assembled` and `features` write SIZ, COD, QCD and SOT through `marker::write_*`; COC, QCC, RGN, POC, PPM and PPT are laid out in `fuzz/` itself.
- [packet-order](packet-order.md), [tile-pipeline](tile-pipeline.md), [tag-tree](tag-tree.md), [bit-io](bit-io.md), [block-coding](block-coding.md), [quantization](quantization.md) — `features` makes its packets with `PacketOrder`, `tcd`'s rectangles, `TgtTree::encode`, `BioWriter`, `CblkStyle::terminates_after`, `StepSize` and `derive_step_sizes`. A defect in one of these is then in the codestream too, and does not show as a packet the decoder refuses.
- [reference-comparison](reference-comparison.md) — the fixtures are where `bytes` starts.
- [ci](ci.md) — the workflow.

## Known holes / open
- The timing above and the 1 second bar were not tried on a GitHub runner.
- Decoded samples are not checked: a wrong image passes.
- Work is asserted only in the stages that count it; a slow loop elsewhere shows only as a timeout.
- Neither assembling target writes JP2 boxes, a vertical sub-sampling or offset, or a precision other than 8 bits, and tiles are written one after another. `bytes` reaches those the fixtures have, but found no slow input in 15 minutes on the version before #20 (#30's comment).
- No target decodes at a reduced resolution or a region.
- GitHub disables a scheduled workflow of a public repository after 60 days without activity in it, and may delay or drop a run under load (its documentation, 2026-12-23).
- The nightly toolchain, cargo-fuzz, libfuzzer-sys and dlmalloc are pinned; nothing moves them.
