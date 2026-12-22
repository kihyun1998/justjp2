# crate-packaging

## What it is
What is published as the `justjp2` crate and what it says about itself: the manifest, the README, the changelog and the licence files.

## Governing decisions
**None.**

## Design model
Read from the files named under *Code*.
- `Cargo.toml`: version 0.2.0 (maintainer, 2026-12-07: breaking, so 0.2.0 and not 0.1.2; tagged `v0.2.0` at a0fc206 and published by the release workflow on 2026-12-07), edition 2021, `rust-version` 1.80, licence `MIT OR Apache-2.0`, dependency `bitflags` 2, no features, no build script. `vendor/` and `tests/` are excluded from the package, so the published crate carries no tests (maintainer, 2026-12-07: they read fixtures that were never packaged); they run in the repository and in CI.
- Every module is `pub mod` in `lib.rs`, so each internal function and struct is public API under semantic versioning.
- The changelog follows Keep a Changelog and links compare URLs for `v0.1.0` and `v0.1.1`; the local repository has no tags (`git tag`, 2026-12-02).
- Licence texts: `LICENSE` (Apache-2.0), `LICENSE-MIT`, `LICENSE.md` stating the dual licence, and `LICENSE-OPENJPEG`, OpenJPEG's licence file whole (BSD 2-Clause), for the code that follows its source: #23 lists the modules, and its `jp2` entry was not in 0.2.0. #26 removed the code of its `quantize` and MQ encoder entries. #27 wrote again from T.800 the MQ decoder's initialisation, byte input and raw bits, `t2::read_num_passes`, and in `t1` the coding passes, the loop over them and the reconstruction. #28 wrote the `jp2` entry, the channel reordering, again from T.800 I.5.3.6.
- 0.2.1 is the code of 0.2.0 with this notice, prepared on the branch `release-0.2.1` from the tag `v0.2.0` with the licence `(MIT OR Apache-2.0) AND BSD-2-Clause` (maintainer, 2026-12-22; #24).
- 0.1.0 is on crates.io: justpdf's lock files resolve it from the registry (read at justpdf `f3fb0b7`, 2026-12-02). kihyun1998/justpdf#230 (2026-10-06) names 0.1.1 as the latest.
- 0.1.0 and 0.1.1 decode no standard file. Both were yanked on 2026-12-07, after 0.2.0 was published and justpdf moved to it (kihyun1998/justpdf 2114e11), as the maintainer had decided; yanking first would have left a new `justjp2 = "0.1"` requirement with nothing to resolve to. crates.io lists both as yanked (read 2026-12-07).

## Code
- `Cargo.toml`, `Cargo.lock`, `README.md`, `CHANGELOG.md`, `LICENSE`, `LICENSE-MIT`, `LICENSE-OPENJPEG`, `LICENSE.md`
- `src/lib.rs` — the `pub mod` list

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [public-api](public-api.md) — the README's Quick Start and API section restate signatures and defaults by hand.
- [tile-body-format](tile-body-format.md) — the changelog of 0.1.0 ("Full JPEG 2000 Part 1 encode/decode") describes a conforming codec; the published versions are not one. Tracked: #1. Since #3 the README's Status section and the changelog's Unreleased section say what `decode` reads and that `encode` is withdrawn.
- [ci](ci.md) — `rust-version` is tested there and nowhere else.
- [reference-comparison](reference-comparison.md) — the fixture comparisons run only from the repository; the package carries neither them nor the fixtures.

## Known holes / open
- The manifest, the README and `LICENSE.md` do not name OpenJPEG's licence, though code that follows its source is here. The README is settled after the rewrite. Tracked: #29.
- justpdf ships a wasm binding that depends on this crate (kihyun1998/justpdf#230, 2026-10-06); `rayon` was dropped (maintainer, 2026-12-07), and nothing this crate depends on now starts threads.
- Making every module private would be a breaking change by the letter; who besides justpdf depends on the internals is unknown.
- `roadmap.md` marked all twelve phases done and was deleted after `c407601` (`git show c407601:roadmap.md`). It was a plan written before the code and updated by hand; several notes here record where it and the code differ.
