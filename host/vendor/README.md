# Vendored crate

`pxp` 0.1.0 is the FIDO hybrid (QR code) protocol crate that `libwebauthn` uses,
copied from crates.io. License: LGPL-2.1-or-later (`pxp/COPYING`).

Changes:

- `src/ble.rs` is rewritten on `bluer`: an LE-only scan that also reads the first
  advertisement of a new device. The file header explains why.
- `src/advertisement.rs`: `await_advertisement` uses the new scan.
- `Cargo.toml` turns on bluer's `bluetoothd` feature.
- Tests only: `src/virtual_phone.rs` plays the phone's side of the protocol. The
  `virtual-phone` feature (`Cargo.toml`, `src/lib.rs`, and `connection` in
  `src/qr_code_device.rs`) uses it in place of Bluetooth and the relay server. It
  is off in normal builds, and `install.sh` refuses a build that has it on.

To check, `diff -r` this folder against the crate from
<https://static.crates.io/crates/pxp/pxp-0.1.0.crate>.
