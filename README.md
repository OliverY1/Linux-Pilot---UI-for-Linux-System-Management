# LinuxPilot

Native, self-hosted Linux server administration, built with Rust and React.
LinuxPilot manages the machine it runs on. It needs no cloud service, Docker
runtime, AI, or language model.

**Development release:** monitoring, OS inspection, confined text-file & home-directory workflows,
APT package and repository management, rollback-guarded UFW firewall, OpenSSH server, and runtime
network configuration, opt-in Docker inspection/control, typed systemd scheduled
user jobs, SMART storage/mount administration, and a restricted non-root browser PTY terminal work today. People sign in with Linux accounts, as in cockpit.
0.11.0 adds real-time job progress WebSocket streaming (`/ws/jobs`), SHA-256 hash-chained audit integrity verification (`/audit/verify`), NDJSON audit exports, and optional append-only JSONL / `/dev/log` syslog audit sinks; 0.10.0 adds rollback-guarded runtime network configuration (interfaces, MTU, IPv4/IPv6 addresses, and static routes with loopback protection and automatic dead-man's-switch rollback); 0.9.0 adds TOTP two-factor sign-in with QR provisioning and single-use recovery codes; 0.8.0 adds OpenAPI 3.1 schema generation and configuration backup/restore validation; 0.7.0 adds the restricted browser PTY terminal (native Rust POSIX PTY, OS identity mapping, idle timeouts, xterm.js UI); 0.6.0 adds SMART disk health telemetry, `/etc/fstab` & mount administration, and APT repository diagnostics/toggling; 0.5.0 adds helper-backed Docker inspection/control and typed non-root systemd
scheduled tasks; 0.3.0 was verified in the browser (including real package
installs and removals) on Debian 12 (arm64), and sign-in was also verified on
Debian 13 (amd64).
Most privileged administration has not yet been validated in disposable
distribution integration tests. This is
not a complete production release. See [implementation status](IMPLEMENTATION_STATUS.md)
and the [checkable plan](IMPLEMENTATION_PLAN.md) before installation.

![LinuxPilot 0.9.0 Overview with administrative access, captured by Playwright on a real Linux Mint 22.3 host](docs/screenshots/overview.png)

## Implemented capabilities

- Sign in with your Linux account through PAM. Everyone gets limited, read-only
  access; members of `sudo` can turn on administrative access with their
  password, as in cockpit.
- Revocable sessions, CSRF and Origin checks, permission enforcement, real-time
  job progress WebSocket streaming (`/ws/jobs`), SHA-256 hash-chained audit
  integrity verification (`/audit/verify`, `/audit/export`), and optional
  append-only JSONL / `/dev/log` syslog external audit sinks.
- Live CPU, per-core usage, memory, swap, disk, throughput, uptime and sensors;
  one collector, authenticated WebSocket updates, SQLite history and charts.
- Real local Linux account/group inventory, process details, D-Bus systemd units
  and dependencies, bounded system journal queries and JSON export.
- Network interfaces/routes/DNS/listeners and block-device trees. No mock
  production data.
- Helper-backed Docker inspection and opt-in container control: administrators
  can inspect containers, images, volumes, networks and bounded container logs
  without adding the API user to the `docker` group; setting
  `docker_management = true` in `/etc/linuxpilot/helper.toml` unlocks start,
  stop, restart, pause, unpause and non-forced container removal.
- Typed Scheduled Tasks (`systemd` timers): inspect system and managed timers
  with schedules, next/last run times and log links; create, edit, enable,
  disable, trigger and delete hardened `linuxpilot-job-*` user timers running
  as non-root accounts with `NoNewPrivileges=yes` and `systemd-analyze calendar`
  validation.
- Rollback-guarded runtime network management: inspect live `iproute2`
  interfaces, MTU, IPv4/IPv6 addresses, routing tables, DNS, listening sockets,
  and detected persistent backend (`netplan`, `NetworkManager`,
  `systemd-networkd`, `ifupdown`); toggle interface link state, adjust MTU,
  add/remove addresses, and add/delete static routes with loopback/link-local
  protection and automatic timed rollback (`linuxpilot-rollback-network.timer`).
- Rollback-guarded UFW firewall management: read live rules, default policies,
  IPv6 and logging state through the helper; add/delete typed rules, update
  defaults/logging, and enable/disable UFW. Every change starts a transient
  systemd rollback timer (30–300 s, default 60 s) that restores the pre-change
  UFW snapshot automatically unless confirmed.
- Rollback-guarded OpenSSH server management: inspect effective `sshd -T`
  configuration and systemd service/`ssh.socket` activation; manage typed
  overrides in `/etc/ssh/sshd_config.d/00-linuxpilot.conf` (validated with
  `sshd -t` before reloading) with lockout guards and automatic timed rollback.
- Package management with APT: refresh package lists, see pending and security
  updates, upgrade, install, remove and purge packages, and finish an interrupted
  dpkg run. Every transaction is previewed; the helper refuses one that would
  remove a protected package or anything that was not in the preview. It runs
  as a transient systemd unit with live output, and survives LinuxPilot upgrading
  and restarting itself. A restart-required notice follows kernel and library
  updates.
- A keyboard-first [file manager](docs/file-manager.md) for the managed file area,
  with Columns, Icons and List views, fuzzy filtering, a preview pane, drag and
  drop, copy/cut/paste, uploads, a text editor with conflict detection and mode,
  owner and ACL editors. Its design follows [Strata](https://github.com/lgse/strata).
  Every path is confined to one directory; there is no general root file access.
- Session revocation, monitoring preferences, theme, searchable/sortable/paginated
  tables and responsive navigation.
- Separate privileged helper with peer-credential checks that runs sign-in and a
  fixed set of typed account/group/service/process/file-permission operations,
  each checked against a live administrative session.

Persistent network profile authoring, recursive ACLs and home
directory moves remain unavailable. Each corresponding interface explains its
actual capability limits.

## Run from source

LinuxPilot targets Debian (and Ubuntu and Raspberry Pi OS) with systemd. Use a
current stable Rust toolchain, Node.js 24, npm and `libpam0g-dev`. Fresh-system
installation and ARM64 runtime verification remain pending.

```sh
npm ci --prefix frontend
npm run build --prefix frontend
cargo build --workspace
```

Sign-in needs the privileged helper running as root next to the API, which runs
as your normal **unprivileged** user. The [developer guide](docs/development.md)
has the exact commands. There are no default passwords: you sign in with your
Linux account. `var/` contains private local development data.

For frontend hot reload, use the configuration in the [developer guide](docs/development.md).
The production frontend is served by the Rust executable from disk; no Node
process is required at runtime.

## Architecture and stack

```mermaid
flowchart LR
  Browser[React browser UI] -->|HTTP + authenticated WebSocket| API[Unprivileged Axum API]
  API --> DB[(SQLite)]
  API --> Read[sysinfo / system D-Bus / bounded OS queries]
  API -->|protected Unix socket| Helper[Privileged typed helper]
  Helper --> PAM[PAM sign-in and sudo group check]
  Policy[Root-owned policy] --> Helper
  Helper --> OS[Explicitly permitted OS operations]
```

Rust, Axum, Tokio, Serde, SQLx/SQLite, sysinfo, zbus and tracing power the server.
React, strict TypeScript, Vite, Tailwind, locally owned shadcn-style components,
Radix dialogs, React Router, TanStack Query, Recharts and Lucide power the UI.
See [architecture](docs/architecture.md) and [security model](docs/security-model.md).

## Packages and installation

```sh
cargo build --release --workspace --locked
npm run build --prefix frontend
scripts/build-deb.sh
```

This creates a native `.deb` under `target/packages/`. The script requires
`dpkg-dev` and computes libc dependencies from the binaries. Build natively on the
oldest distribution you intend to support. CI defines native amd64/arm64 jobs;
that configuration is not evidence of a completed ARM64 release.

Review the package and status before installing:

```sh
sudo scripts/install.sh target/packages/linuxpilot_0.9.0_amd64.deb
```

The API binds to loopback and runs as `linuxpilot`; the helper runs as root and
checks sign-ins. Open the page and sign in with a Linux account. Members of `sudo`
click **Limited access** in the top bar to turn on administrative access; add an
account with `sudo adduser NAME sudo`. Services that administrators may control
are listed in `/etc/linuxpilot/helper.toml`. See [installation](docs/installation.md),
[configuration](docs/configuration.md) and [upgrades](docs/releasing.md).
For remote access, use an SSH tunnel, VPN or TLS reverse proxy. Never expose the
HTTP port directly on an untrusted network.

## Development and verification

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
npm test --prefix frontend
npm run build --prefix frontend
cargo build --workspace --locked
cd frontend
npx playwright install chromium
LINUXPILOT_E2E_SYSTEM=1 npm run test:e2e   # in a VM or on CI
```

Unit and API tests use isolated databases and file roots and do not change the
host. The browser workflow signs in with real accounts: it needs
`LINUXPILOT_E2E_SYSTEM=1` and passwordless sudo, creates two test accounts and
runs the helper as root, then removes them. Run it in a VM or on CI.
See [testing](docs/testing.md) for remaining privileged coverage.

## Documentation

[API](docs/api.md) · [File manager](docs/file-manager.md) · [Security](SECURITY.md) · [Dependency review](docs/dependency-review.md) · [Troubleshooting](docs/troubleshooting.md)
· [Contributing](CONTRIBUTING.md) · [License](LICENSE)

## Acknowledgements

The file manager's interaction design (Miller columns, keyboard navigation,
fuzzy filtering and the preview pane) follows [Strata](https://github.com/lgse/strata)
by LGSE Ltd., an MIT-licensed file manager for Linux desktops. LinuxPilot shares
no code with it.

## Roadmap

Finish privileged integration fixtures and distribution packaging validation,
then account/authorized-key lifecycle, ACL/ownership operations and durable jobs.
Add APT previews and recovery, connectivity rollback for network/firewall/SSH,
restricted scheduling, explicit Docker capabilities, and finally a restricted PTY
terminal. The exact remaining work lives in `IMPLEMENTATION_STATUS.md`.

Licensed under MIT. No releases or external support channels are implied by this
source repository.
