# ci

## What it is
The GitHub Actions workflows: the one that checks every push and pull request to `master`, and the one that publishes the crate when a version tag is pushed.

## Governing decisions
- Publishing goes through crates.io trusted publishing on a `v*` tag push, in a GitHub environment `release` that only `v*` tags may deploy to (maintainer, 2026-12-02). The environment and its tag rule live in the repository's GitHub settings, not in the tree.

## Design model
Read from `.github/workflows/ci.yml` and `.github/workflows/release.yml`.
- CI has four jobs: `check` (`cargo check --all-features`), `test` (`cargo test --all-features` on Linux, Windows and macOS, each with stable and 1.80.0), `fmt` (`cargo fmt --all -- --check`), `clippy` (`cargo clippy --all-features -- -D warnings`).
- `--all-features` is a no-op: `Cargo.toml` defines no features.
- The checkout does not fetch submodules, so `vendor/openjpeg` is empty in CI.
- Release: on a `v*` tag, one job in environment `release` with `id-token: write` stops unless the tag is `v` plus the `Cargo.toml` version, runs `cargo test --all-features` on stable, then takes a token from `rust-lang/crates-io-auth-action@v1` (30 minutes, revoked when the job ends, per the crates.io trusted publishing docs) and runs `cargo publish`. It does not wait for CI and does not run `fmt` or `clippy`.
- crates.io accepts the token only where the crate's trusted publisher names owner `kihyun1998`, repository `justjp2`, workflow `release.yml` and environment `release`; renaming the file or the environment breaks publishing until that entry is changed on crates.io.

## Code
- `.github/workflows/ci.yml`
- `.github/workflows/release.yml`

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
- Nothing runs the tests from the packaged crate; `cargo publish` in the release job only builds it. `cargo publish --dry-run` at `a66b3c1` packaged 91 files and built them (2026-12-02).
- The release workflow has not run yet. Whether the trusted publisher entry exists on crates.io is not visible from the repository.
