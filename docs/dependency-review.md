# Dependency review (2026-12-07)

`npm audit` reported vulnerable development-test dependencies in the initial
Vitest 3 tree (`vitest` upgraded to `5.1.0`) and later `ws` (`GHSA-37g9-w4hg-h9qr`,
fixed via `npm audit fix`). Full `npm audit --prefix frontend` now reports zero
known vulnerabilities at check time.

In the 2026-12-07 Cargo review:
- Upgraded `sqlx` (`0.8.6` -> `0.9.1`), updating `libsqlite3-sys` (`0.30.1` ->
  `0.40.0`, resolving `RUSTSEC-2026-0459`) and removing the previously unused
  optional `rsa 0.9.10` (`RUSTSEC-2023-0071`) entry from `Cargo.lock`.
- Updated `url` (`2.5.8` -> `2.5.9`, resolving `RUSTSEC-2026-0592`).
- Updated `serde_json` (`1.0.154` -> `1.0.157`, resolving `RUSTSEC-2026-0649`
  and `RUSTSEC-2026-0650`) and `pin-project-lite` (`0.2.17` -> `0.2.19`).

RustSec reported unmaintained zvariant/zbus_names crates in the original zbus 5
tree. The code uses zbus 6.2.1, its integrated wire types and only required
client/Tokio features. No unmaintained-crate warnings remain in this tree.

`scripts/check-dependencies.sh` uses `grep -qE` with a here-string (avoiding
non-POSIX `rg` and `SIGPIPE` under `pipefail`), asserts `rsa` and `sqlx-mysql`
remain absent from `cargo tree --workspace --locked --target all`, and runs
unfiltered `cargo audit` with zero exclusions.

In 0.7.0, the frontend added `@xterm/xterm` and `@xterm/addon-fit` (MIT-licensed,
zero transitive dependencies, lazy-loaded only on `/terminal`) for the restricted
browser PTY terminal; the Rust workspace added zero new crates (POSIX PTY syscalls
use the existing `libc` and `tokio::io::unix::AsyncFd`). `npm audit --prefix frontend`
reports zero known vulnerabilities.

Primary references: [RustSec advisory database](https://rustsec.org/advisories/),
[zbus 6 documentation](https://docs.rs/zbus/6.2.1/zbus/),
[Vitest migration guide](https://vitest.dev/guide/migration/).

Audit results describe the databases at run time, not a guarantee against future
advisories. Dependency scanning does not replace an application security review.
