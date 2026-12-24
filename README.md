<div align="center">

<img src="extension/icons/icon.svg" width="72" alt="">

# Passkey QR

**Use the passkeys on your phone in Zen and Firefox on Linux.**

[Install](#install) · [How it works](docs/how-it-works.md) · [Troubleshooting](docs/troubleshooting.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/dialog-dark.png">
  <img src="docs/images/dialog-light.png" width="320" alt="A window titled “Sign in with your phone to example.com” with a QR code">
</picture>

</div>

When a site asks for a passkey, a window shows a QR code. Scan it with your phone,
confirm with your fingerprint, face or PIN, and you are signed in. Saving a new
passkey on the phone works the same way.

- **Your passkeys stay on the phone.** The computer only passes on the signed answer.
- **No account and no server of ours.** It uses the same standard as other browsers,
  FIDO hybrid transport.
- **Security keys keep working.** One click hands the request back to the browser.

> [!NOTE]
> This is a young personal project without an independent security review. Keep
> another way to sign in to important accounts.

## Requirements

- Linux with Bluetooth (BlueZ)
- Zen, or Firefox [with limits](#firefox)
- A phone that can use passkeys from a QR code, with Bluetooth and internet on
- To build: Rust 1.88 or later, a C compiler, pkg-config, Python 3 and the D-Bus
  headers

On Arch Linux: `sudo pacman -S --needed base-devel rust python bluez`

## Install

1. Build the helper and register it for your user. This needs no root.

   ```sh
   git clone https://github.com/7HR4IZ3/passkey-qr.git
   cd passkey-qr
   ./install.sh
   ```

2. In Zen, open `about:config` and set `xpinstall.signatures.required` to `false`.

   > [!WARNING]
   > The extension is not signed by Mozilla, so Zen refuses it otherwise. With this
   > setting, Zen accepts *any* unsigned extension. Only install ones you trust.

3. Open `about:addons`, click the gear, choose **Install Add-on From File**, and pick
   `dist/passkey-qr.xpi`.

4. Reload pages that were already open, then try it on <https://webauthn.io>.

**Update:** run `git pull && ./install.sh`, then repeat step 3.

**Uninstall:** run `./uninstall.sh`, remove the extension in `about:addons`, and set
`xpinstall.signatures.required` back to `true`.

### Firefox

Regular Firefox ignores that setting. You can load `extension/manifest.json` from
`about:debugging`, which lasts until Firefox restarts, or have the extension signed by
Mozilla under your own extension ID.

### Tiling window managers

The window may open as a tile. On Hyprland with a Lua config, add
[`contrib/hyprland.lua`](contrib/hyprland.lua) to your config to make it float. The file
also explains why a normal window rule is not enough.

## Limits

- The phone is not remembered: every sign-in needs a new scan.
- Passkeys on the phone are not suggested in autofill. Use the site's passkey button.
- To make sites offer passkeys, the extension reports your phone as a built-in reader.
  Some sites will therefore say "this device" when they mean the phone.
- A site can still refuse Linux, Firefox or phone passkeys for reasons of its own.

Something else not working? See [Troubleshooting](docs/troubleshooting.md).

## Security

[How it works](docs/how-it-works.md#security) explains what is checked and where.
Please report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## License

[LGPL-2.1-or-later](LICENSE), like the protocol libraries it builds on:
[libwebauthn](https://github.com/linux-credentials/libwebauthn) and `pxp`, of which
[a modified copy](host/vendor/README.md) is included. The
[Public Suffix List](https://publicsuffix.org) in `host/data` is under the MPL 2.0.
