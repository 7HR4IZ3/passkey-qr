#!/bin/bash
# Unit tests, then the browser tests against a helper with a simulated phone.
set -euo pipefail
PATH="$PATH:$HOME/.bun/bin"
cd "$(dirname "$(readlink -f "$0")")/.."
jobs=${JOBS:-6}
cargo test --release --locked --manifest-path host/Cargo.toml --jobs "$jobs"
cargo build --release --locked --features virtual-phone --manifest-path host/Cargo.toml --jobs "$jobs"
mkdir -p host/target/test
cp host/target/release/passkey-qr-host host/target/test/
./package.sh
cd tests/e2e
[ -d node_modules ] || bun install --frozen-lockfile
# Two browsers, each with half of the tests. SHARDS=1 runs them all in one, for a little over half the memory.
shards=${SHARDS:-2}
pids=()
for ((i = 0; i < shards; i++)); do
  SHARD=$i/$shards node run.mjs "$@" & pids+=($!)
done
status=0
for pid in "${pids[@]}"; do
  wait "$pid" || status=1
done
exit $status
