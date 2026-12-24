# Troubleshooting

Start with this command. It shows whether the helper runs and Bluetooth is on:

```sh
~/.local/share/passkey-qr/passkey-qr-host --check
```

## The browser shows its own prompt instead of a QR code

- Reload the page. Pages that were open during the installation do not use the
  extension yet.
- Run `./install.sh` again. The extension steps aside if the helper is missing.
- The sign-in box may be embedded from another site. Click in it once, then try again.
- The site may only accept security keys for this step, which the browser handles.

## Zen says the add-on could not be verified

Set `xpinstall.signatures.required` to `false` in `about:config`, then install the file
again. Regular Firefox ignores this setting; see [Firefox](../README.md#firefox).

## The site does not offer passkeys

- Run the command above. Sites are only told about the phone if the helper is installed
  and the computer has Bluetooth.
- Look for "Use another device", "Use a phone or tablet" or "Security key".
- Some sites do not offer passkeys on Linux or in Firefox at all.

## The phone scans the code, but nothing happens

- Turn on Bluetooth and internet on the phone, and keep it next to the computer.
- Turn Bluetooth off and on again on both devices.
- A network that blocks `cable.ua5v.com` (Google) or `cable.auth.com` (Apple) also
  blocks the connection. Try another network.
- Cancel and start again. A code works once, for up to five minutes.

## The site reports an error after you confirmed on the phone

Update to the latest version and reload the page; 1.0.0 failed this way on GitHub. If
it still happens, please [open an issue](https://github.com/7HR4IZ3/passkey-qr/issues/new/choose)
and name the site.

## "The phone has no passkey for this site"

The passkey may be in another account or password app on the phone, or the site may
only have a password so far. Create a passkey in the site's security settings first.

## Getting a log

Quit the browser completely, then start it from a terminal:

```sh
PASSKEY_QR_LOG=debug zen-browser
```

> [!CAUTION]
> Logs can contain account names and site addresses. Read them before you share them.

Errors in the extension itself are in the Browser Console (<kbd>Ctrl</kbd>
<kbd>Shift</kbd> <kbd>J</kbd>).
