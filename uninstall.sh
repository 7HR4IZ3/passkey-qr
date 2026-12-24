#!/bin/bash
# Removes the helper and its registration. Remove the extension in the browser.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
. ./paths.sh
rm -fv "$MANIFEST" "$HELPER"
# Only if nothing else is in them.
rmdir "$(dirname "$HELPER")" "$(dirname "$MANIFEST")" "$HOME/.mozilla" 2>/dev/null || true
