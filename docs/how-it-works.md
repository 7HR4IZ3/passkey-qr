# How it works

Passkey QR has two parts, because an extension cannot use Bluetooth:

- **`extension/`** catches passkey requests in the browser and shows the window.
- **`host/`** is a small native helper in Rust that talks to the phone. The browser
  starts it for each request, and it exits afterwards. Nothing runs in between.

## A sign-in, step by step

```mermaid
sequenceDiagram
    participant S as Website
    participant E as Extension
    participant H as Helper
    participant P as Phone
    S->>E: navigator.credentials.get()
    E->>H: request + the site's real address
    H->>H: may this site use these passkeys?
    H-->>E: QR code
    E-->>P: scanned from the screen
    P->>H: Bluetooth signal: "I am nearby"
    H->>P: encrypted connection through a relay
    P->>P: fingerprint, face or PIN
    P->>H: signed answer
    H->>E: signed answer
    E->>S: credential
```

The relay belongs to the phone's maker (`cable.ua5v.com` for Google,
`cable.auth.com` for Apple). It passes on encrypted data that it cannot read. The keys
come from the QR code and the Bluetooth signal, so someone who only photographs the
code cannot use it from afar.

## The extension

| File | Runs in | Does |
| --- | --- | --- |
| `page.js` | the page | Replaces `navigator.credentials.get()` and `create()`, converts data |
| `bridge.js` | isolated from the page | Decides whether the request can be handled |
| `background.js` | the extension | Runs one request at a time: helper, window, answer |
| `dialog.*` | its own window | Shows the QR code and the progress |

A request goes to the browser's own implementation if:

- it is not for a passkey, or it is a "conditional" request for autofill
- the site only accepts security keys
- it comes from a hidden page, or from an embedded frame that the user has not clicked
- the helper is not installed
- the user chooses "Use a security key instead"

### Working with many sites

- **Options are read like the browser reads them.** Unknown settings are ignored, and
  the tests compare the outcome of unusual requests with the browser's own.
- **Time limits set by the site are ignored.** Many are too short for reaching for a
  phone. The helper stops after five minutes instead.
- **The phone counts as a built-in reader.** Many sites ask for one with
  `isUserVerifyingPlatformAuthenticatorAvailable()` and hide passkeys otherwise. The
  answer is only changed if the helper is installed and the computer has Bluetooth. The
  credential itself still says `cross-platform`.

## Messages between extension and helper

They use [native messaging](https://developer.mozilla.org/docs/Mozilla/Add-ons/WebExtensions/Native_messaging):
JSON with a length prefix. The extension sends one request. Closing the connection
cancels it.

| Direction | Message | Meaning |
| --- | --- | --- |
| → helper | `{type: "get" \| "create", origin, topOrigin?, publicKey}` | The request, with binary data as base64url. `topOrigin` is the page around an embedded frame |
| → helper | `{type: "ping"}` | Answered with `{type: "pong", version, bluetooth}` |
| ← helper | `{type: "qr", size, modules}` | The code to show, one `0` or `1` per square |
| ← helper | `{type: "status", state}` | `connecting` or `connected` |
| ← helper | `{type: "result", credential}` | Success |
| ← helper | `{type: "error", name, message}` | Refused; the site gets this error |
| ← helper | `{type: "failed", code, message}` | Shown to the user, who can try again |

## Security

- **The site cannot lie about its address.** The browser reports it to
  `background.js`; whatever the page claims is ignored.
- **A site can only use its own passkeys.** The helper checks the requested domain
  against that address and the [Public Suffix List](https://publicsuffix.org). It also
  supports [related origins](https://www.w3.org/TR/webauthn-3/#sctn-related-origins),
  for which it asks the other domain over HTTPS.
- **Embedded frames are shown as such.** A sign-in box from another site can only open
  the window after the user has clicked or typed in it. The window names both sites, and
  the signed answer tells the server that the request was embedded.
- **The phone must be nearby.** The connection needs a value that the phone sends over
  Bluetooth.
- **The helper only serves this extension.** The browser starts it for the extension ID
  `passkey-qr@local` and no other.
- **No passkey data is stored.** Keys are made for one request, and logging is off by
  default. The helper only writes the time of the last window to
  `$XDG_RUNTIME_DIR/passkey-qr-window`, for window managers.

What it does not protect against: other software running as your user, another
extension that can change the same pages, and a phone or browser that is itself
compromised.
