# Security policy

## Reporting a vulnerability

Please do not open a public issue. Use
[private vulnerability reporting](https://github.com/7HR4IZ3/passkey-qr/security/advisories/new)
on GitHub instead, and include the steps to reproduce the problem.

This is a personal project, so there is no guaranteed response time.

## Supported versions

Only the latest version gets fixes.

## Scope

Of particular interest:

- a site that can use another site's passkeys
- a request shown under the wrong site address
- use of the helper by anything other than the extension
- secrets or account data in logs or on disk

[How it works](docs/how-it-works.md#security) lists the protections and their limits.
Problems in [libwebauthn](https://github.com/linux-credentials/libwebauthn) itself are
best reported there. The included copy of `pxp` is modified, so report those here.
