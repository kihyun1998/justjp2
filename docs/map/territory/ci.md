# ci

## What it is
The GitHub Actions workflows: the one that checks every push and pull request to `master`, the one that publishes the crate when a version tag is pushed, and the one that fuzzes the decoder every day.

## Governing decisions
- Publishing goes through crates.io trusted publishing on a `v*` tag push, in a GitHub environment `release` that only `v*` tags may deploy to (maintainer, 2026-12-02). The environment and its tag rule live in the repository's GitHub settings, not in the tree.

## Design model
Read from the three files under *Code*.
- CI has four jobs: `check` (`cargo check --all-features`), `test` (`cargo test --all-features` on Linux, Windows and macOS, each with stable and 1.80.0), `fmt` (`cargo fmt --all -- --check`), `clippy` (`cargo clippy --all-features -- -D warnings`).
- `--all-features` is a no-op: `Cargo.toml` defines no features.
- Release: on a `v*` tag, one job in environment `release` with `id-token: write` stops unless the tag is `v` plus the `Cargo.toml` version, runs `cargo test --all-features` on stable, then takes a token from `rust-lang/crates-io-auth-action@v1` (30 minutes, revoked when the job ends, per the crates.io trusted publishing docs) and runs `cargo publish`. It does not wait for CI and does not run `fmt` or `clippy`.
- Fuzz: every day at 18:23 UTC and on `workflow_dispatch`, one job for each target of [fuzzing](fuzzing.md) on a pinned nightly and cargo-fuzz, with read access to the repository only. The step that fuzzes and times what it found has 30 minutes of its own: a step's timeout is a failure, so the inputs are still uploaded, where a job's would cancel them. The corpus is saved to the cache whether or not the run passed.
- crates.io accepts the token only where the crate's trusted publisher names owner `kihyun1998`, repository `justjp2`, workflow `release.yml` and environment `release`; renaming the file or the environment breaks publishing until that entry is changed on crates.io.

## Code
- `.github/workflows/ci.yml`
- `.github/workflows/release.yml`
- `.github/workflows/fuzz.yml`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [fuzzing](fuzzing.md) — what `fuzz.yml` runs, `fuzz/run.sh`; the push workflow does not build `fuzz/`.
- [crate-packaging](crate-packaging.md) — the 1.80.0 matrix entry is the only thing holding `rust-version` true; the two must change together.
- [reference-comparison](reference-comparison.md) — the `test` job runs the fixture comparisons, so a green one says the single-tile reversible fixtures decode to OpenJPEG's output and the irreversible ones to within its bound.

## Known holes / open
- Until 2026-12-07 the workflow had never passed: every run failed in `fmt` and `clippy`, while `check` and the six `test` jobs passed (the last such run at `c7a2c05`). The crate was formatted and its 19 clippy errors fixed then (maintainer, 2026-12-07); locally `cargo fmt --all -- --check` and `cargo clippy --all-features -- -D warnings` pass, and the tests pass on stable and on 1.80.0. Only the library is linted: the job passes no `--all-targets`.
- Nothing runs the tests from the packaged crate; `cargo publish` in the release job only builds it. `cargo publish --dry-run` at `a66b3c1` packaged 91 files and built them (2026-12-02).
- The release workflow first ran on `v0.2.0` (run 47754483305, 2026-12-07): every step passed and crates.io lists 0.2.0. So the trusted publisher entry existed then; whether it still does is not visible from the repository.
