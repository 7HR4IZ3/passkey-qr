# Shared by install.sh and uninstall.sh.
HOST_NAME=passkey_qr
EXTENSION_ID=passkey-qr@local
HELPER="${XDG_DATA_HOME:-$HOME/.local/share}/passkey-qr/passkey-qr-host"

# Zen and Firefox look here even when their profiles are under ~/.config.
MANIFEST="$HOME/.mozilla/native-messaging-hosts/$HOST_NAME.json"
