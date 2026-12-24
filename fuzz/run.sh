#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 3 ]; then
  echo "usage: fuzz/run.sh <assembled|bytes|features> <seconds> <processes>" >&2
  exit 2
fi
target=$1 seconds=$2 processes=$3
cd "$(dirname "$0")/.."

case $target in
  assembled) max_len=160 ;;
  bytes) max_len=20000 ;;
  features) max_len=200 ;;
  *)
    echo "no target $target" >&2
    exit 2
    ;;
esac

corpus=fuzz/corpus/$target
artifacts=fuzz/artifacts/$target
mkdir -p "$corpus" "$artifacts"
if [ -n "$(ls "$artifacts")" ]; then
  echo "$artifacts holds inputs of an earlier run: move them first" >&2
  exit 2
fi

max_carried=500
find "$corpus" -type f | shuf | tail -n +$((max_carried + 1)) | xargs -r -d '\n' rm --
if [ "$target" = bytes ]; then
  cp tests/fixtures/*.j2k tests/fixtures/*.jp2 "$corpus"
fi

host=$(rustc -vV | sed -n 's/^host: //p')
cargo fuzz build --sanitizer none --target "$host" "$target"
cargo build --release --manifest-path fuzz/Cargo.toml --example time

status=0
"fuzz/target/$host/release/$target" "$corpus" \
  -artifact_prefix="$artifacts/" -fork="$processes" -max_total_time="$seconds" \
  -max_len="$max_len" -len_control=0 -timeout=2 -rss_limit_mb=512 \
  -ignore_timeouts=1 -ignore_ooms=0 -ignore_crashes=0 || status=$?

shopt -s nullglob
found=("$artifacts"/crash-* "$artifacts"/oom-*)
if [ ${#found[@]} -gt 0 ]; then
  printf 'FAILED on %s\n' "${found[@]}" >&2
  exit 1
fi

libfuzzer_timeout_status=70
if [ "$status" -ne 0 ] && [ "$status" -ne "$libfuzzer_timeout_status" ]; then
  echo "the fuzzer ended with $status and left no input" >&2
  exit 1
fi

timeouts=("$artifacts"/timeout-*)
if [ ${#timeouts[@]} -gt 0 ]; then
  fuzz/target/release/examples/time "$target" "${timeouts[@]}"
fi
