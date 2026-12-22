# thegraph

## What this project is

A pure Rust JPEG 2000 (JP2/J2K) encoder and decoder, published as the `justjp2` crate.

## References

| Source | Informs | Reached by | Binding |
|---|---|---|---|
| ITU-T T.800 (ISO/IEC 15444-1) | how it works | the 11/2015 text at the git-ignored `vendor/t800.pdf`, raw: `T-REC-T.800-201511-S!!PDF-E` from the edition's page at itu.int, which ITU served on 2026-12-22 to a request with a browser's User-Agent, that page's cookies and that page as Referer; the 06/2019 edition would not download (2026-12-02) | binding |
| OpenJPEG | how another decoder renders a codestream: its decoded output may be compared with ours; where the two differ, T.800 decides | its binary only; no run, worker or review that writes or reviews decoder code reads its source. Two tasks read it, each in a session that writes and reviews no decoder code: the provenance comparison (#29), and making the fixtures again (`tests/fixtures/README.md` gives the address and the commit) (maintainer, 2026-12-22) | not binding |
