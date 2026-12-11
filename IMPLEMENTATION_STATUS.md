# Implementation status

LinuxPilot 0.11.1 is an **incomplete, security-sensitive development release**.
It does not yet satisfy the full product definition of done. Updated 2026-12-11.

> **0.11.1 fixes SQLite `SQLITE_BUSY_SNAPSHOT` audit write races, QR format-bit ordering, and 2FA/WS hardening**
> across versions 0.8.0–0.11.0: switches write transactions to `BEGIN IMMEDIATE`,
> fixes ISO/IEC 18004 Figure 19 format bits in `frontend/src/lib/qr.ts`, adds a
> dedicated `10/min` OTP rate limit and deleted-user session/2FA cleanup,
> tightens `/ws/jobs?job_id=...` revalidation, formats `audit_sink` cleanly on
> Settings, and adds carrier retries on physical NIC network rollback.

> **0.11.0 adds Real-Time Job WebSocket Streaming, Tamper-Evident SHA-256 Hash-Chained Audit Logging & External Audit Sinks**
> via `GET /api/v1/ws/jobs` (live operation job transitions and streaming APT
> transaction output with automatic polling fallback), SQLite migration
> `0006_audit_chain.sql` (canonical SHA-256 hash chain anchored across 90-day
> prefix retention pruning), `GET /api/v1/audit/verify`, chronological NDJSON
> `GET /api/v1/audit/export`, and optional external append-only JSONL
> (`audit_sink_path`, `O_NOFOLLOW`) and `/dev/log` syslog (`audit_syslog`) sinks
> — all implemented with zero new Rust crates or npm packages.

> **0.10.0 adds Rollback-Guarded Runtime Network Configuration**
> implemented in Rust (`privileged-helper/src/network.rs`, zero new crates) on
> top of the dead-man's-switch rollback engine (`RollbackDomain::Network`,
> `linuxpilot-rollback-network.timer`). Administrators can bring non-loopback
> interfaces up/down, adjust MTU (576–9000), add/remove IPv4/IPv6 CIDR
> addresses, and add/delete static IPv4/IPv6 routes with strict Rust validation,
> loopback/link-local/kernel-route protection, automatic pre-change snapshot
> restoration on timeout or explicit revert, and persistent backend detection
> (`netplan`, `NetworkManager`, `systemd-networkd`, `ifupdown`) on the dedicated
> Network page (`frontend/src/features/network.tsx`).

> **0.9.0 adds RFC 6238 TOTP Two-Factor Sign-In & Single-Use Recovery Codes**
> implemented natively in Rust (`backend/src/auth/totp.rs`, zero new Rust crates)
> and SQLite migration `0005_totp_2fa.sql`, with deterministic SVG QR code
> provisioning (`frontend/src/lib/qr.ts`, zero new npm packages), atomic
> step-replay protection, automatic helper admin-token revocation on 2FA refusal,
> and 8 single-use `XXXX-XXXX` recovery codes managed on the Settings page.

> **0.8.0 adds OpenAPI 3.1 Specification & Configuration Backup / Restore Validation**
> via `GET /api/v1/openapi.json`, upgraded `schema_version: 2` configuration exports,
> `POST /api/v1/settings/validate` (strict schema/secret rejection and diff preview),
> and confirmed `POST /api/v1/settings/restore` on the Settings page.

> **0.7.1 fixes CI E2E runner reliability, Overview filesystem filtering, and expands E2E coverage**
> across Firewall, SSH, Docker, Scheduled Tasks, and live PTY Terminal sessions
> (non-root execution, disconnect, and limited-access refusal). Overview now
> filters out zero-byte, Docker `overlay`, and `/snap` loop mounts.

> **0.7.0 adds a Restricted Browser PTY Terminal with OS Identity Mapping & Idle Timeouts**
> implemented natively in Rust (`privileged-helper/src/terminal.rs` using POSIX
> `posix_openpt`/`grantpt`/`unlockpt`/`ptsname_r`/`AsyncFd`, zero new Rust crates)
> and lazy-loaded `@xterm/xterm` on `/terminal`. Sessions require active
> administrative access (`terminal.access`), drop privileges pre-exec strictly to
> the signed-in non-root Linux account (never root), enforce a configurable idle
> timeout (default 15 minutes, 60–3600 s) and max 4 concurrent sessions, and
> audit session open/close without logging keystrokes or terminal output.

> **0.6.0 adds Storage Administration, SMART Disk Health & APT Repository Management**
> for general Debian (12/13) and Ubuntu (22.04/24.04+) servers. The Storage page
> now presents hierarchical block devices, SMART health telemetry (`smartctl` when
> `smartmontools` is installed, graceful unavailable notice otherwise), `/etc/fstab`
> & active mount tables, swap/RAID panels, and confirmed `mount`, `unmount`,
> `remount_ro` and `fstrim` actions executed via short-lived `systemd-run` units
> while protecting core OS mount points. Packages adds APT repository inventory
> and third-party `.list`/`.sources` toggling alongside `NO_PUBKEY` failure
> diagnostics.

> **0.5.0 adds helper-backed Docker management and typed systemd Scheduled Tasks**
> for general Debian (12/13) and Ubuntu (22.04/24.04+) servers. Docker container
> lifecycle control is opt-in (`docker_management = false` by default), while
> read-only Docker inventory and bounded container logs work out of the box for
> administrators. Scheduled user jobs (`linuxpilot-job-*`) run as regular
> non-root accounts with `NoNewPrivileges=yes`, empty capabilities and
> `systemd-analyze calendar` validation. See
> [Docker and scheduled tasks (0.5.0)](#docker-and-scheduled-tasks-050).

> **0.4.0 adds rollback-guarded UFW firewall and OpenSSH server management**
> along with the calmer, neutral web interface restyle. Both UFW and OpenSSH
> adapters target general Debian (12/13) and Ubuntu (22.04/24.04+) servers,
> including clean unavailable states when `ufw` or `openssh-server` is not
> installed and Ubuntu 24.04+ `ssh.socket` activation detection. See
> [Firewall and SSH management (0.4.0)](#firewall-and-ssh-management-040).
> Disposable VM integration tests covering real UFW and OpenSSH rollbacks on
> fresh Debian/Ubuntu servers remain pending.

> **0.3.0 adds APT package management** and was verified on Debian 12
> (bookworm, arm64, Raspberry Pi) on 2026-12-10, including an upgrade from 0.2.0
> and real install and remove transactions through the browser. See
> [Package management](#package-management-030). 0.2.0 (Linux account sign-in)
> was verified on Debian 13 amd64 and Debian 12 arm64; see
> [Linux account sign-in](#linux-account-sign-in-020). Ubuntu, upgrades from
> 0.1.x and removal/purge are still untested.

## Completed and verified

- Native Rust workspace; unprivileged Axum API and compiled React SPA; SQLite
  schema with embedded, versioned/checksummed SQLx migrations.
- Hashed session tokens with 12-hour expiration, Origin and CSRF checks, HttpOnly
  SameSite cookies, configurable Secure cookies, rate limits, security headers and
  session revocation (verified in 0.1.1; sign-in itself changed in 0.2.0).
- One shared real sysinfo collector, bounded metrics broadcast, authenticated
  WebSocket, permission/session revalidation, historical SQLite samples/retention,
  and `/etc/passwd` UID-to-username mapping on process snapshots.
- CPU/core, RAM, swap, network throughput, disk, uptime, load, processes and
  available hardware temperatures; actual historical charts, no synthetic points.
- Responsive React shell, all 19 destinations, accessible dialogs, theme,
  typed API client, permission-aware actions, searchable/sortable/paginated tables,
  clear empty/error/unavailable states, success notifications and real screenshots.
- Local passwd/group inspection; D-Bus loaded service/timer inventory, structured
  unit dependency views, and deep-links to unit logs; journal cursor pagination
  (`next_cursor`) and bounded live `/ws/logs` streaming; iproute2 network, lsblk
  storage, installed dpkg package search/metadata (`dpkg-query -s`), unprivileged
  `apt-get -s` update classification and transaction previews (upgrade, install,
  remove, purge), and selected
  main-file SSH directives.
- File manager (0.2.0): Columns/Icons/List views, keyboard navigation, type-ahead,
  fuzzy filter, preview pane (text and images), context menus, copy/cut/paste,
  drag-and-drop moves and uploads, pinned folders, a text editor with Ctrl+S and
  conflict reload, and the existing mode/owner/ACL editors. Design after Strata;
  no Strata code. Covered by Vitest component tests and by the browser workflow
  against an installed server (create, edit, reopen, copy/paste, delete, folders,
  filter, Columns/List views, preview, mode and ACL dialogs).
- Capability-confined file listing, regular UTF-8 reading/atomic writing up to
  1 MiB with SHA-256 edit conflict detection, directory creation, rename/move,
  copy, delete (files/symlinks/empty dirs), raw upload/download, `getfacl` ACL
  inspection, mode/UID/GID inspection, and mode/ownership/ACL editors.
- Persistent monitoring settings, sanitized configuration JSON
  export (`GET /settings/export`), own session inventory (`current` indicator) and
  revocation, audit events, durable `operation_jobs` ledger (`GET /jobs`,
  `GET /jobs/{id}`) with bounded background worker (`POST /operations/async`) and
  startup crash recovery, deterministic explained security guidance and
  privileged-account inventory.
- Helper validation: peer uid, safe policy ancestors, root-parented managed root,
  exact service allowlist, bounded messages, serialized operations, and Unix socket
  IPC integration tests (0.1.1; authorization changed in 0.2.0).
- Helper `chmod`, `chown`, `set_acl` (via pinned `/proc/self/fd` descriptors), and
  regular-user `.ssh/authorized_keys` lifecycle tested against owned temporary
  fixtures; symlinks and multiple hard links rejected. pidfd signal worker tested
  against its own fixture child. Explicit opt-in disposable VM integration harness
  added at `scripts/disposable-privileged-test.sh` (refuses execution without
  explicit opt-in and root).
- MIT license, architecture/API/security/developer/install/configuration/testing/
  troubleshooting/release/dependency documentation; systemd/deb/CI sources.

## Docker and scheduled tasks (0.5.0)

- Helper-backed Docker module (`privileged-helper/src/docker.rs`):
  - `GET /api/v1/docker` (`docker.read`, administrative access only) inspects
    engine version, containers, images, volumes and networks over
    `unix:///var/run/docker.sock` without placing `linuxpilot` in the `docker`
    group, returning clean unavailable states when Docker is absent or stopped.
  - `GET /api/v1/docker/containers/{id}/logs` (`docker.read`, live admin token)
    returns bounded stdout/stderr logs (`tail=1..500`, capped at 32 KiB).
  - Typed `docker_container` operation (`docker.manage`): `start`, `stop`,
    `restart`, `pause`, `unpause` and non-forced `remove`. Disabled by default
    (`docker_management = false` in `/etc/linuxpilot/helper.toml`) because
    Docker daemon control is root-equivalent.
- Helper-backed systemd Scheduled Tasks module (`privileged-helper/src/scheduler.rs`):
  - `GET /api/v1/scheduler` inspects all systemd timers via `systemctl show`
    (compatible with systemd >= 249 on Ubuntu 22.04+ and Debian 12/13),
    reporting schedules, next/last triggers, target units, persistence and
    managed job metadata.
  - Typed `scheduler_upsert` and `scheduler_action` operations
    (`scheduler.manage`, `scheduler_management = true` by default): create,
    edit, enable, disable, trigger (`run_now`) and delete
    `linuxpilot-job-<name>.{timer,service}` units only. Jobs run as existing
    regular non-root Linux users (UID 1000–65533) with `NoNewPrivileges=yes`,
    empty `CapabilityBoundingSet=`, `PrivateTmp=yes`, no shell, no `%`
    specifiers, and `systemd-analyze calendar` validation.
- Dedicated Docker and Scheduled Tasks pages with tabbed inventory, bounded
  container log viewer, timer filters, schedule presets and direct Logs links.

## Firewall and SSH management (0.4.0)

- Timed dead-man's-switch rollback engine (`privileged-helper/src/rollback.rs`):
  snapshots pre-change state to `/run/linuxpilot-rollback/<domain>.json` (root
  `0700`/`0600`) and schedules a transient systemd timer
  (`linuxpilot-rollback-firewall.timer` / `linuxpilot-rollback-ssh.timer`,
  30–300 s, default 60 s) invoking `linuxpilot-helper --rollback <domain> <id>`
  in a fresh root unit outside the helper sandbox. Confirmation removes the
  snapshot before stopping the timer; explicit revert restores immediately.
- Typed `firewall` operation (`firewall.manage`, administrative access only):
  enable/disable UFW, set incoming/outgoing default policies, set logging level,
  add typed allow/deny/reject/limit rules (validated port or `start:end` range,
  protocol, optional IPv4/IPv6/CIDR source, safe comment), and delete numbered
  rules. Read-only `GET /firewall` inspects live UFW status, defaults, logging,
  IPv6, numbered rules and staged rules (when inactive) through the helper under
  `LC_ALL=C LANG=C`, and returns a clean unavailable state when `ufw` is not
  installed. Controlled by `firewall_management` in `/etc/linuxpilot/helper.toml`
  (default `true`). `linuxpilot-helper.service` adds `CAP_NET_ADMIN CAP_NET_RAW`.
- Typed `ssh_config` operation (`ssh.manage`, administrative access only):
  inspects effective `sshd -T` settings, systemd `ssh.service`/`sshd.service`/
  `ssh.socket` state, `Include /etc/ssh/sshd_config.d/*.conf` support and
  `Match` blocks through the helper; writes managed overrides atomically to
  `/etc/ssh/sshd_config.d/00-linuxpilot.conf` (taking precedence over
  `50-cloud-init.conf` and later drop-ins), validates with `sshd -t` before
  reloading, refuses lockout combinations (both password and pubkey auth off,
  empty passwords on) and listening-port overrides on Ubuntu 24.04+ `ssh.socket`
  hosts, and guards every change with timed rollback. Controlled by
  `ssh_management` in `/etc/linuxpilot/helper.toml` (default `true`).
- Dedicated Firewall and SSH pages with shared live countdown rollback banner
  (Confirm changes / Revert now), SSH-rule warning before enabling UFW, and
  `sshd -t` directive previews, styled in the neutral post-0.3.0 UI.
- Separated **Overview** and **Monitoring** into distinct pages: Overview is a
  lightweight operational health snapshot (attention banners, compact usage
  strip, system identity, systemd/updates/UFW/OpenSSH health summary and
  filesystems — without loading chart libraries), while Monitoring focuses on
  live historical telemetry (selectable sample window, CPU & memory history
  with avg/peak stats, network throughput history, load average history,
  per-core CPU grid, hardware temperatures and network interface totals).

Not yet run: real UFW rule mutations and OpenSSH daemon reloads/rollbacks inside
disposable Debian 12/13 and Ubuntu 22.04/24.04 VMs; refreshed 0.4.0 screenshots.

## Package management (0.3.0)

- Typed `packages` operation (`packages.manage`, administrative access only):
  `refresh` (`apt-get update`), `upgrade` (`apt-get upgrade`), `install`,
  `remove`, `purge` (1–20 validated names) and `repair` (`dpkg --configure -a`).
  No APT options, `.deb` paths, repositories or downgrades can be requested.
- The helper plans every transaction again and refuses it if it would remove a
  protected package (`PROTECTED_PACKAGES` plus the policy's
  `protected_packages`) or anything not in the confirmed preview
  (`allow_removals`). Plans without removals run with `--no-remove`.
- Transactions run as transient units (`linuxpilot-apt-<id>.service`) through
  `systemd-run`, outside the helper's sandbox, one at a time. The API follows
  each one, stores its output on the job (migration `0004`), unloads the unit
  when the result is stored, and follows running transactions again after a
  restart, so LinuxPilot can upgrade itself.
- `/packages/updates` reports pending and security updates, when the package
  lists were refreshed, whether a restart is required (and for which packages),
  interrupted dpkg runs and whether the helper policy allows package changes
  (`package_management`, on by default).
- New Packages page: preview with installs, upgrades and removals, protected
  removals blocked, live output, and a repair action for interrupted runs.
- Saving or uploading over a file now keeps its mode, owner, group and access
  ACL (atomic replacement when the service owns it, in-place write otherwise).

Verified on Debian 12 (bookworm, arm64), Rust 1.100: `cargo fmt --check`,
Clippy with `-D warnings`, `cargo test --workspace` (58 tests, including the
transaction planning and refusal rules, command lines, unit state mapping, the
job resuming after a restart, and keeping a file's mode and ACL on save), Vitest
(33 tests), Prettier, TypeScript, the Python contract checks, the package build,
an upgrade of the installed 0.2.0 package to 0.3.0 (migration applied, both
services restarted), and the browser workflow against that installation with
two throwaway accounts and `LINUXPILOT_E2E_PACKAGE=hello`: the package was
installed and removed through the Packages page by real `linuxpilot-apt-*`
units, and no unit was left behind.

Not yet run: package transactions on amd64, Ubuntu and Debian 13; a full
`upgrade` on a test machine; an upgrade of LinuxPilot from an APT repository
(LinuxPilot is not published in one); the self-contained CI browser variant.

## Linux account sign-in (0.2.0)

Built and tested on Debian 13 (amd64) on 2026-12-10:

- Sign-in with Linux accounts through PAM (`/etc/pam.d/linuxpilot`), done by the
  helper in a short-lived child process. Regular accounts only (UID 1000–65533
  with a login shell); root and system accounts are refused like a wrong password.
- Limited access for everyone; administrative access for members of `sudo`
  (configurable `admin_groups`) after entering the password again, as in cockpit.
  The helper issues in-memory tokens and checks live group membership on every
  operation; the API revalidates every 30 seconds and keeps tokens in memory only.
- "Server administrator" switch on the Users page (`set_administrator`, via
  `gpasswd`); no self-removal; generic group operations refuse administrator
  groups, now including Ubuntu's `admin`.
- Queued jobs are authorized again when they start, not only when queued.
- Migration `0003_linux_accounts.sql` drops application accounts, roles and all
  sessions. The setup token, `PUT /auth/password`, `/accounts` and the
  `linuxpilot-authorize` CLI are removed; `[[grants]]` in the helper policy are
  ignored with a warning. The package now enables and starts the helper.
What ran, on Debian 13 with `libpam0g-dev` and Rust 1.100:

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` (47 tests, including the helper tests as root);
  `Cargo.lock` refreshed after removing `argon2`.
- Prettier, TypeScript, Vitest (28 tests), the Vite build and the Python contract
  checks.
- `scripts/build-deb.sh`, then installing and reinstalling the package with
  `apt-get`: both services start, the helper socket is `root:linuxpilot 0660`,
  the API listens on `127.0.0.1:8080` only.
- Refused sign-ins (wrong password, root, `nobody`, unknown user) all fail the
  same way after the same delay; a foreign `Origin` is refused.
- The browser workflow (`npm run test:e2e:remote`) with two throwaway accounts:
  limited access, administrative access for a `sudo` member, a real `gpasswd`
  administrator change and back, metrics, OS inventory, the file manager,
  permissions, settings and sign-out.

Bugs found and fixed by these runs: `.ssh` ownership failed as root (the
directory was opened `O_PATH`, so `fchown` returned `EBADF`); a fresh install did
not start the API; a click in the file list scrolled the page, so double clicks
missed and context menus closed at once.

On Debian 12 (bookworm, arm64, Raspberry Pi), with Rust 1.100: `cargo fmt
--check`, Clippy and `cargo test --workspace` as a regular user, the release
build, `scripts/build-deb.sh` (the package then needs glibc >= 2.34), a fresh
install that starts both services, and the refused-sign-in and Origin checks.
The browser workflow has not run on arm64.

Not yet run: `LINUXPILOT_E2E_SYSTEM=1 npm run test:e2e` (the self-contained CI
variant), the browser workflow on arm64, Ubuntu, upgrades from 0.1.x, removal
and purge.

## Partially implemented / not root-integration verified

- Account creation, shell/description update (`modify_user`), expiration
  (`set_user_expiry`), deletion (`delete_user` under `users.delete`), password
  lock/unlock/reset, regular-user SSH authorized key management, regular group
  creation/rename/deletion/membership, service lifecycle, `chmod`, `chown`, and
  `set_acl` are connected from UI through typed IPC to fixed OS adapters. Privileged
  external commands (`usermod`, `userdel`, `groupadd`, `groupmod`, `groupdel`,
  `gpasswd`, `systemctl`, `chpasswd`) have **not** been executed in unit/CI tests
  (requires running the opt-in harness inside a disposable VM).
- Process signal dispatch pins PID/start time and drops to target uid for delivery;
  root helper uid-dropping path still needs disposable integration verification.
- File permission UI is connected and requires administrative access; no
  production fixture claims are made.
- UFW status and Docker container inventory work only if installed/readable by
  the API's OS identity. No docker or journal group membership is installed.
- SSH directives are not effective configuration; timer inventory is loaded units
  only. Missing components/access produce explicit unavailable states.
- Native .deb builds were installed, reinstalled and upgraded on Debian 13 amd64
  (0.2.0) and Debian 12 arm64 (0.2.0, then 0.3.0); removal and purge were not run.
- CI declares amd64/arm64 native build jobs; CI has not been run on GitHub.

## Missing functionality

- OS user home-directory migration; second factors and one-time codes at sign-in.
- Recursive file/permission/ACL changes, validated sudo policies, and file
  revision history.
- Remote signed/immutable WORM audit collectors beyond local JSONL/syslog forwarding
  (0.11.0 adds SHA-256 hash-chained SQLite audit verification, JSONL file sink, and `/dev/log` syslog sink).
- Persistent netplan/NetworkManager/ifupdown profile authoring (0.10.0 provides
  rollback-guarded runtime `iproute2` interface/address/MTU/route management).
- Package rollback (Debian archives rarely keep older versions), held packages,
  repository management and unattended-upgrades configuration.
- SMART, mounts/fsck/LVM/RAID administration; Docker image pulls/compose/exec.
- Backup/restore UI and automation; signed releases/automatic updater.
- Generated OpenAPI/TypeScript contracts; current contracts are hand maintained.
- Fresh Debian/Ubuntu and ARM64/Raspberry Pi OS installation/integration matrix.

## Tests and checks performed (0.1.1)

- `cargo fmt --all --check`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `cargo test --workspace --locked`: **34 passed** (15 API/integration, 4 backend unit, 12 helper unit/IPC, 3 shared unit).
- `python3 -m unittest discover -s tests -p 'test_*.py'`: **13 passed** (10 CLI tests, 3 contract parity tests).
- `cargo build --workspace --locked`: passed.
- Frontend strict TypeScript/Vite build: passed, lazy chart chunk, no size warning.
- Vitest 5.1: **9 passed** across component/form/navigation/API contract tests.
- Prettier check and TypeScript lint: passed.
- Playwright Chromium: real-server workflow passed, including setup/login/logout,
  password rotation, real metrics WebSocket frames, file write/read/copy/delete,
  mode editor, OS inventory, application account creation, settings, viewer 403,
  denied helper and mobile UI.
- Shell syntax validation passed; real-host systemd service actions were not run.
- Dependency review upgraded Vitest (`5.1`), `ws` (`npm audit fix`), zbus (`6.2`),
  `sqlx` (`0.9.1`, updating `libsqlite3-sys` to `0.40.0` and removing unused `rsa`),
  `url` (`2.5.9`), `serde_json` (`1.0.157`), and `pin-project-lite` (`0.2.19`).
  Both `scripts/check-dependencies.sh` (unfiltered `cargo audit` + active-tree
  check) and `npm audit --prefix frontend` pass with zero reported advisories at
  check time; see `docs/dependency-review.md`.
- No real host users/groups/firewall/SSH/disks/services were modified. Tests signal
  only a spawned owned sleep fixture and change modes only in temporary file roots.

## Known limitations and security assumptions

- No independent audit or production readiness claim. Keep access private.
- API compromise exposes passwords as they are typed and the administrative tokens
  of sessions open at that moment. Without such a token it cannot run root
  operations.
- Debian uid/gid and known privileged-group heuristics are not complete NSS/sudo
  policy analysis. Custom privilege arrangements require OS-administrator review.
- OS tools/PAM/NSS are trusted dependencies. Password memory is not guaranteed
  zeroized. Passwords/tokens/file contents are excluded from audit logs.
- File writes replace ownership/mode with private API-owned files, which also
  drops modes, owners and ACLs set through the helper on the same file; SHA-256
  conflict detection catches concurrent edits, though no file revision rollback
  exists. Managed roots must exclude secrets and executables.
- Journal/process visibility is OS-limited. Some hardware data are unavailable.
- Rate limiting uses direct peer IP; reverse proxy users share its bucket.
- Audit lives in the mutable application DB and expires after 90 days. It is not
  tamper-proof. Backups contain session material and need protection.
- Installed managed files use `/srv/linuxpilot/files`, under a root-owned parent.
  Helper policy rejects symlink roots and writable/non-root-owned ancestors.
- The package's glibc requirement comes from the build host (2.39 when built on
  Debian 13, 2.34 on Debian 12); build on the oldest release you support.

## Exact next tasks

1. Run disposable amd64/arm64 Debian/Ubuntu VM upgrade/remove/purge tests; verify identities, sandbox,
   PAM sign-in, data preservation and backups.
2. Execute `scripts/disposable-privileged-test.sh` inside a disposable VM snapshot
   to verify root helper mutations, uid-dropped signals, and service allowlists.
3. Complete home-directory migration adapters and full configuration restore
   validation with tests before enabling them.
4. Run package transactions in disposable amd64 VMs (Debian 13, Ubuntu LTS),
   including a full upgrade and a LinuxPilot self-upgrade from a local APT
   repository.
5. Implement timed rollback and recovery confirmation for firewall/network/SSH.
6. Verify the restricted PTY browser terminal, Docker management, SMART/mount
   administration, and scheduled tasks inside disposable Debian/Ubuntu VMs.
7. Add second-factor sign-in, generated contracts,
   configuration backup/restore, external audit sink and signed release tooling.
