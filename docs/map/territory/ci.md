# ci

## What it is
The GitHub Actions workflow that checks every push and pull request to `master`.

## Governing decisions
**None.**

## Design model
Read from `.github/workflows/ci.yml`.
- Four jobs: `check` (`cargo check --all-features`), `test` (`cargo test --all-features` on Linux, Windows and macOS, each with stable and 1.80.0), `fmt` (`cargo fmt --all -- --check`), `clippy` (`cargo clippy --all-features -- -D warnings`).
- `--all-features` is a no-op: `Cargo.toml` defines no features.
- The checkout does not fetch submodules, so `vendor/openjpeg` is empty in CI.
- There is no publish, release or tag job; publishing to crates.io is done by hand.

## Code
- `.github/workflows/ci.yml`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [crate-packaging](crate-packaging.md) — the 1.80.0 matrix entry is the only thing holding `rust-version` true; the two must change together.
- [reference-comparison](reference-comparison.md) — the `test` job runs the fixture comparisons, so a green one says the single-tile reversible fixtures decode to OpenJPEG's output and the irreversible ones to within its bound.

## Known holes / open
- The workflow has never passed. Both runs on record (2026-03-20, the latest at `c407601`) failed in `fmt` and `clippy`; `check` and all six `test` jobs succeeded (`gh run list`, `gh run view`, 2026-12-02).
- Locally at `c407601` with rustc 1.91.1 (2026-12-02): `cargo fmt --check` reports 90 diffs and `cargo clippy -- -D warnings` stops with 57 errors.
- Nothing runs the tests from the packaged crate (`cargo package` / `cargo publish --dry-run`).
