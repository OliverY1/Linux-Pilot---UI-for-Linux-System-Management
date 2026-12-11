# Dependency review (2026-12-07, updated 2026-12-11)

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

## 2026-12-11 review

- `serde`, `serde_core` and `serde_derive` 1.0.229 had been yanked; `cargo update`
  moved them to 1.0.230. `scripts/check-dependencies.sh` now runs
  `cargo audit --deny yanked`, so a yanked crate fails the check.
- The backend's `rand 0.8` was only used to fill token and TOTP secret bytes from
  the operating system. It was replaced by a direct `getrandom 0.4` call, which
  removed `rand`, `rand_chacha`, `rand_core 0.6` and `getrandom 0.2` from the tree.
- `sha2` 0.10 -> 0.11 and `toml` 0.9 -> 1 in the backend and helper, which removed
  the duplicate `sha2 0.10` and `winnow 0.7`. The remaining duplicate versions
  (`cargo tree -d`) come from `axum`, `tungstenite`, `sqlx` and `zbus` and need
  upstream releases to go away.
- Frontend: `lucide-react` 0.468 -> 1.90, `vite` 7 -> 8, `@vitejs/plugin-react`
  5 -> 6, `jsdom` 27 -> 31 and `@testing-library/jest-dom` 6 -> 8; ESLint 10 with
  `typescript-eslint` 8 and `eslint-plugin-react-hooks` 7 was added. TypeScript
  stays on 5.9 until `typescript-eslint` supports 7, and `@types/node` stays on
  24 to match the Node 24 the project requires (`engines` in `package.json`).
- `npm audit --prefix frontend`: zero known vulnerabilities. `cargo machete`: no
  unused dependencies.
- Package builds now ship `THIRD-PARTY-NOTICES` with the licence text of every
  shipped crate and npm package (MIT and Apache-2.0 require it). The generator
  refuses licences outside a reviewed allowlist; all shipped packages are on it.

Primary references: [RustSec advisory database](https://rustsec.org/advisories/),
[zbus 6 documentation](https://docs.rs/zbus/6.2.1/zbus/),
[Vitest migration guide](https://vitest.dev/guide/migration/).

Audit results describe the databases at run time, not a guarantee against future
advisories. Dependency scanning does not replace an application security review.
