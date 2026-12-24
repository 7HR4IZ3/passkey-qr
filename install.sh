#!/bin/bash
# Builds the helper, registers it with Zen and Firefox for this user, and
# packages the extension. Needs no root. Run ./uninstall.sh to undo.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
. ./paths.sh

command -v cargo >/dev/null || { echo "cargo (Rust 1.88 or later) is not on PATH." >&2; exit 1; }

echo "Building the helper..."
cargo build --release --locked --manifest-path host/Cargo.toml --jobs "${JOBS:-6}"

BUILT=host/target/release/passkey-qr-host
if "$BUILT" --version | grep -q "test build"; then
  echo "Refusing to install a test build." >&2
  exit 1
fi
mkdir -p "$(dirname "$HELPER")"
install -m 755 "$BUILT" "$HELPER"

mkdir -p "$(dirname "$MANIFEST")"
cat > "$MANIFEST" <<JSON
{
  "name": "$HOST_NAME",
  "description": "Lets the Passkey QR extension reach a phone",
  "path": "$HELPER",
  "type": "stdio",
  "allowed_extensions": ["$EXTENSION_ID"]
}
JSON
echo "Installed $HELPER"
echo "Registered in $MANIFEST"

./package.sh
"$HELPER" --check || echo "Bluetooth must be on before you use a passkey."
echo "Now install $PWD/dist/passkey-qr.xpi in your browser; see README.md."
