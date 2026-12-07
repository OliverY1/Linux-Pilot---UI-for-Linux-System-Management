# Testing

The default suite is safe for a development host and never invokes privileged
mutations. App fixtures use fresh temporary SQLite databases and isolated file
roots. Runtime data from Playwright is confined to the ignored `var/e2e` directory.
Browser setup removes only that test directory; do not store other data there.

- `cargo test --workspace`: account setup/login/logout/password rotation, migrations,
  backend RBAC, CSRF/Origin, expiry/revocation, login limiting, shared real collector,
  audit redaction, durable `operation_jobs` recording, traversal/symlink/FIFO handling,
  file conflict detection/copy/move/delete/upload/download, helper policy/argument
  validation, and Unix socket IPC round-trips.
- `python3 -m unittest discover -s tests -p 'test_*.py'`: local authorization CLI
  role/identity checks, service injection rejection, policy serialization and
  preservation, privilege dropping for metadata reads, private atomic writes,
  failed-activation rollback, revocation, unsafe-file rejection, plus Rust/TypeScript/
  helper-CLI/docs API contract parity verification. Only temporary fixtures are
  changed; systemctl calls are mocked.
- `npm test --prefix frontend`: API error/security contract, navigation, table
  search/sort, form constraints, permission-aware rendering and mode notation.
- `npm run test:e2e --prefix frontend`: one real-server Chromium workflow covering
  setup, login/logout, actual WebSocket frames/metrics, OS inventory navigation,
  confined file write/read, permission UI, denied helper operations, application
  account creation, viewer authorization failure, preferences and mobile layout.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.
- `npm run build --prefix frontend`: strict TypeScript plus optimized Vite build.

Build debug binaries and frontend assets before browser tests. Install the locked
Playwright browser (`cd frontend && npx playwright install chromium`). The test
server binds only `127.0.0.1:8085`; that port must be free. The helper socket points
to an absent test-only path. Browser traces may contain test credentials; treat
artifacts as sensitive and do not publish traces from real administrator sessions.
Screenshots contain real host identifiers/metrics. Review them before sharing.

## Privileged coverage still required

Policy/command-spec tests do not prove useradd, PAM, systemd or chmod behavior in
an installed deployment. The following are release blockers, not passing tests:

1. Create fresh disposable Debian/Ubuntu VMs with a console/recovery snapshot.
2. Install the built package; verify uid, permissions, sandbox and setup token.
3. Confirm all web-admin privileged requests fail without an OS grant.
4. Enable grants for a test UUID and explicit disposable service unit/file root.
5. Create only fixture users/groups, exercise lock/unlock/password/membership;
   verify privileged-group/account protections and command failure behavior.
6. Control only a fixture service, signal only fixture processes, test mode changes
   against owned files and symlink/hardlink replacement races.
7. Revoke OS grants and web sessions separately; confirm immediate denial.
8. Test fresh install, restart, upgrade, backup/restore, removal and purge on amd64
   and arm64, including Raspberry Pi OS where system services are compatible.

Do not run these against a real host or existing OS identities. No environment
flag in the current suite silently enables host mutation. `scripts/disposable-privileged-test.sh`
provides an explicit opt-in harness that refuses execution unless run as root inside
a disposable VM with `LINUXPILOT_DISPOSABLE_VM_TEST=YES_DISPOSABLE` and
`--confirm-disposable-host`.
