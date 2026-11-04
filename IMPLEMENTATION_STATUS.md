# Implementation status

LinuxPilot 0.1.1 is an **incomplete, security-sensitive development release**.
It does not yet satisfy the full product definition of done. Updated 2026-11-04.

## Completed and verified

- Native Rust workspace; unprivileged Axum API and compiled React SPA; SQLite
  schema with embedded, versioned/checksummed SQLx migrations.
- Initial administrator setup requiring a private one-time local token;
  Argon2id passwords; login/logout; hashed session tokens; 12-hour expiration.
- Backend granular role checks, Origin and CSRF checks, HttpOnly SameSite cookies,
  configurable Secure cookies, rate limits, security headers, session revocation.
- Application account creation/access changes with self-modification and last
  administrator protection. Account changes revoke target sessions.
- One shared real sysinfo collector, bounded metrics broadcast, authenticated
  WebSocket, permission/session revalidation, historical SQLite samples/retention.
- CPU/core, RAM, swap, network throughput, disk, uptime, load, processes and
  available hardware temperatures; actual historical charts, no synthetic points.
- Responsive React shell, all 19 destinations, accessible dialogs, theme,
  typed API client, permission-aware actions, searchable/sortable/paginated tables,
  clear empty/error/unavailable states, success notifications and real screenshots.
- Local passwd/group inspection; D-Bus loaded service/timer inventory and
  dependencies; bounded journal filters/export; iproute2 network, lsblk storage,
  installed dpkg package search and selected main-file SSH directives.
- Capability-confined file listing, regular UTF-8 reading/atomic writing up to
  1 MiB, directory creation, text download, mode/UID/GID inspection and mode editor.
- Persistent monitoring settings, own session inventory/revocation, audit events,
  deterministic explained security guidance and privileged-account inventory.
- Independent helper authorization/validation: peer uid, root-owned per-actor
  grants, safe policy ancestors, root-parented managed root, exact service allowlist,
  bounded messages and serialized operations. Installation grants nothing.
- Helper chmod tested against owned temporary files; symlinks and multiple hard
  links rejected. pidfd signal worker tested only against its own fixture child.
- MIT license, architecture/API/security/developer/install/configuration/testing/
  troubleshooting/release/dependency documentation; systemd/deb/CI sources.

## Local OS authorization tooling added

- `scripts/authorize-admin.py`, packaged as `/usr/sbin/linuxpilot-authorize`, lets
  an OS administrator grant/revoke supported helper operations for an application
  administrator. It does not change login usernames or run the HTTP server as root.
- Root-only policy updates validate identity/role, ownership, file-root ancestors,
  service allowlists and typed permission names. Other actors' grants are retained;
  private recovery copies and rollback on failed helper activation are provided.
- SQLite metadata reads run in a separate process under the service uid/gid with
  no supplementary groups. Password hashes, sessions and setup tokens are not read.
- Ten safe Python tests passed using temporary files/DBs and mocked systemctl;
  real root activation still requires local sudo authentication and an existing
  application administrator. Neither condition was available for agent activation.
- The earlier suggested `root` login-name change was reverted after clarification:
  the requested behavior is privileged system administration, not an account rename.

## Partially implemented / not root-integration verified

- Account creation, password lock/unlock/reset, regular group creation/membership,
  service lifecycle and chmod are connected from UI through typed IPC to fixed
  OS adapters. Privileged external commands have **not** been executed in tests.
- Process signal dispatch pins PID/start time and drops to target uid for delivery;
  root helper uid-dropping path still needs disposable integration verification.
- File permission UI is connected, but a helper grant is required for actual
  privileged use; no production fixture claims are made.
- UFW status and Docker container inventory work only if installed/readable by
  the API's OS identity. No docker or journal group membership is installed.
- SSH directives are not effective configuration; timer inventory is loaded units
  only. Missing components/access produce explicit unavailable states.
- Native amd64 .deb build and metadata/content inspection passed. systemd units
  passed syntax/dependency validation using temporary copies pointing to existing
  binaries. No package installation, upgrade, or service activation was performed.
- CI declares amd64/arm64 native build jobs; CI has not been run on GitHub.

## Missing functionality

- OS user deletion/profile/home/shell/expiration changes and authorized keys;
  group deletion/rename; editable/custom roles; application password recovery,
  password-change UI, MFA and step-up authorization.
- File move/copy/delete, binary upload/download, ownership and POSIX ACL mutation,
  recursive changes, validated sudo policies, versioning/edit conflict detection.
- Journal cursor pagination/live WebSocket; asynchronous operation jobs/progress.
- Network configuration and connection rollback; firewall and SSH changes.
- Available/security update classification; previewed/recoverable APT mutations.
- SMART, mounts/fsck/LVM/RAID administration; Docker lifecycle/resources/logs/images.
- Scheduled-job CRUD/history/next execution; restricted PTY web terminal.
- Backup/restore UI and automation; signed releases/automatic updater.
- Generated OpenAPI/TypeScript contracts; current contracts are hand maintained.
- Fresh Debian/Ubuntu and ARM64/Raspberry Pi OS installation/integration matrix.

## Tests and checks performed

- `cargo fmt --all --check`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `cargo test --workspace --locked`: **18 passed** (9 API/integration, 9 unit).
- `cargo build --workspace --locked` and release workspace build: passed.
- Frontend strict TypeScript/Vite build: passed, lazy chart chunk, no size warning.
- Vitest 5.1: **8 passed** across component/form/navigation/API contract tests.
- Prettier check and TypeScript lint: passed.
- Playwright Chromium: real-server workflow passed, including setup/login/logout,
  real metrics WebSocket frames, file write/read, mode editor, OS inventory,
  application account creation, settings, viewer 403, denied helper and mobile UI.
- Shell syntax validation passed; real-host systemd service actions were not run.
- Full `npm audit`: zero known reported vulnerabilities at check time.
- Dependency review upgraded Vitest and zbus. Raw `cargo audit` retains one finding
  in **unused, uncompiled SQLx optional MySQL RSA dependency**. Guarded audit policy
  passes only while RSA/MySQL remain absent from all active target trees; see
  `docs/dependency-review.md`. The unfiltered lockfile scan is not claimed clean.
- No real host users/groups/firewall/SSH/disks/services were modified. Tests signal
  only a spawned owned sleep fixture and change modes only in temporary file roots.

## Initial-setup diagnostic improvement

- Confirmed that the old development token is rejected by the installed system
  service with the reported generic permission error; the two installations have
  separate bootstrap tokens. No real account was created by that diagnostic.
- Version 0.1.1 contains the setup diagnostic/whitespace fix and local root-grant
  tooling. It has a new package version so package managers recognize the update.
- Setup failures now use `invalid_setup_token`, record a secret-free audit event,
  and trim only the bootstrap token's surrounding copied whitespace. Password
  whitespace is preserved. Newly created token files include a terminal newline.
- The setup form distinguishes package/source token locations and Linux passwords.
  Backend and component regression coverage checks these behaviors. Deployment of
  the installed root-owned binaries/assets still requires local sudo authentication.

## Known limitations and security assumptions

- No independent audit or production readiness claim. Keep access private.
- API compromise can exercise installed helper grants by impersonating application
  actors. These grants limit operations; they do not establish end-user presence.
- Debian uid/gid and known privileged-group heuristics are not complete NSS/sudo
  policy analysis. Custom privilege arrangements require OS-administrator review.
- OS tools/PAM/NSS are trusted dependencies. Password memory is not guaranteed
  zeroized. Passwords/tokens/file contents are excluded from audit logs.
- File writes replace ownership/mode with private API-owned files; no rollback or
  optimistic concurrency check. Managed roots must exclude secrets and executables.
- Journal/process visibility is OS-limited. Some hardware data are unavailable.
- Rate limiting uses direct peer IP; reverse proxy users share its bucket.
- Audit lives in the mutable application DB and expires after 90 days. It is not
  tamper-proof. Backups contain password hashes/session material and need protection.
- Installed managed files use `/srv/linuxpilot/files`, under a root-owned parent.
  Helper policy rejects symlink roots and writable/non-root-owned ancestors.
- The native package currently requires glibc >=2.39 (derived from this build);
  older distributions require building on their own compatible toolchain/OS.

## Exact next tasks

1. Run disposable amd64/arm64 Debian/Ubuntu VM install/upgrade/remove/purge tests;
   verify dedicated identities, sandbox, setup token, data preservation and backups.
2. Add an explicit opt-in disposable privileged integration harness. Exercise
   authorized/denied helper accounts, known privileged memberships, service allowlist,
   uid-dropped process signals, filesystem race guards and OS command failures.
3. Complete authorized keys/account lifecycle, ownership and ACL adapters with
   target restrictions, typed preview/confirmation and tests before enabling them.
4. Add durable operation jobs and APT transaction previews/recovery.
5. Implement timed rollback and recovery confirmation for firewall/network/SSH.
6. Finish typed user scheduling and Docker capability policy; implement terminal
   only after restricted OS identity mapping and session lifecycle tests exist.
7. Add configurable roles, password recovery/MFA/step-up, generated contracts,
   configuration backup/restore, external audit sink and signed release tooling.
