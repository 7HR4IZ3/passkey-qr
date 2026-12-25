# Contributing

Bug reports and pull requests are welcome. For larger changes, please open an issue
first. Report security problems privately, as described in [SECURITY.md](SECURITY.md).

[How it works](docs/how-it-works.md) is a good place to start reading.

## Where things are

| Path | What |
| --- | --- |
| `extension/` | The browser extension: plain JavaScript, no build step |
| `host/src/` | The native helper, in Rust |
| `host/vendor/pxp/` | Modified copy of the protocol library; [what changed](host/vendor/README.md) |
| `host/data/` | Public Suffix List |
| `tests/` | Browser tests and the script that runs all tests |
| `contrib/` | Optional window manager config |

## Try a change

- **Extension:** run `./package.sh` and install `dist/passkey-qr.xpi` again, or load
  `extension/manifest.json` from `about:debugging`.
- **Helper:** run `./install.sh`. The next request uses the new version.

Reload open pages after updating the extension.

## Test

```sh
tests/run.sh
```

This runs the unit tests, then drives a separate Zen profile through registering,
signing in, cancelling and errors. It needs [Bun](https://bun.sh), Node.js and
`zen-browser`.

The tests simulate the phone. **They do not cover Bluetooth or the relay**, so please
try changes to those parts with a real phone on <https://webauthn.io>.

Useful options:

| Command | Effect |
| --- | --- |
| `tests/run.sh cancels` | Only browser tests with "cancels" in their name |
| `SHOTS=/tmp tests/run.sh` | Saves screenshots of the window |
| `JOBS=2 tests/run.sh` | Uses fewer compiler processes |
| `SHARDS=1 tests/run.sh` | Runs the browser tests in one browser, for less memory |

## Pull requests

- Keep each one to a single topic, and say how you tested it.
- Add a test for a fixed bug if the simulated phone can show it.
- Add user-visible changes to [CHANGELOG.md](CHANGELOG.md).
- List changes to the vendored library in [`host/vendor/README.md`](host/vendor/README.md).

Contributions are licensed under [LGPL-2.1-or-later](LICENSE), like the project.
