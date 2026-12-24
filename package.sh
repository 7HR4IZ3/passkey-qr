#!/bin/bash
# Packs the extension into dist/passkey-qr.xpi.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
mkdir -p dist
rm -f dist/passkey-qr.xpi
(cd extension && python3 -I -m zipfile -c ../dist/passkey-qr.xpi *)
echo "Packed dist/passkey-qr.xpi"
