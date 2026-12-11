# Contributing

Read the implementation status, architecture and security model first. LinuxPilot
is security-sensitive infrastructure software with deliberately incomplete
capabilities. Contributions must not turn a disabled operation into an insecure
shortcut.

Use the [development guide](docs/development.md) and [test guide](docs/testing.md).
Work in complete slices: typed contract, backend permission, helper policy when
needed, OS adapter, accessible UI, meaningful tests and accurate documentation.
Root operations must stay behind the helper's administrative session check. No
arbitrary root commands, shell interpolation, unrestricted sudo rules or browser Docker socket.

Run formatting, Clippy, Rust tests, `npm run lint` (TypeScript and ESLint),
frontend component tests and the production build. Run the browser workflow for integration changes. Test OS mutation only
inside an explicitly configured disposable VM/container; never on a developer's
host. Explain the trigger, changed behavior, tests and remaining limitations in
pull requests. Update IMPLEMENTATION_STATUS.md and the plan after major changes.
Every release needs a matching entry at the top of `packaging/debian/changelog`.
A new runtime dependency must use a licence that
`scripts/generate-third-party-notices.py` accepts; package builds fail otherwise.
Do not commit runtime databases, tokens, passwords or private keys.

Code is MIT licensed; contributions are submitted under the same license.
See SECURITY.md for responsible handling of vulnerabilities.
