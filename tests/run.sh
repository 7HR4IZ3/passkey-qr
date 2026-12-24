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
# Two browsers, each with half of the tests.
SHARD=0/2 node run.mjs "$@" & first=$!
SHARD=1/2 node run.mjs "$@" & second=$!
status=0
wait $first || status=1
wait $second || status=1
exit $status
