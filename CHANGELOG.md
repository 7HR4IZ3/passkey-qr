# Changelog

## 1.1.0 – 2026-12-24

Works with more sites:

- Sites that hide passkeys without a built-in reader now offer them.
- Sign-in boxes embedded from another site work after a click in them.
- Unusual request options are read like the browser reads them, and no longer fail.
- Time limits set by the site no longer end a request early.
- Requests that only a security key can answer go straight to the browser.

On Hyprland, the window now floats from the moment it opens. Replace the old snippet with
the new `contrib/hyprland.lua`.

## 1.0.1 – 2026-12-24

First public version.

- Fixed: signing in to GitHub failed with "Authentication failed" after confirming on
  the phone. Sites can now replace `toJSON()` on the credential.
- Added: Hyprland config that makes the window float.

## 1.0.0 – 2026-12-24

- Sign in with, and save, passkeys on a phone by scanning a QR code.
