# LinuxPilot

Native, self-hosted Linux server administration, built with Rust and React.
LinuxPilot manages the machine it runs on. It needs no cloud service, Docker
runtime, AI, or language model.

**Development release:** monitoring, authentication, OS inspection and confined
text-file workflows work today. Privileged administration is policy-gated and
has not yet been validated in disposable distribution integration tests. This is
not a complete production release. See [implementation status](IMPLEMENTATION_STATUS.md)
and the [checkable plan](IMPLEMENTATION_PLAN.md) before installation.

![Real dashboard captured by Playwright on a development Linux host](docs/screenshots/overview.png)

## Implemented capabilities

- Initial administrator setup with a private one-time token; Argon2id passwords.
- Revocable sessions, CSRF and Origin checks, permission enforcement and audit.
- Live CPU, per-core usage, memory, swap, disk, throughput, uptime and sensors;
  one collector, authenticated WebSocket updates, SQLite history and charts.
- Real local Linux account/group inventory, process details, D-Bus systemd units
  and dependencies, bounded system journal queries and JSON export.
- Network interfaces/routes/DNS/listeners, block-device trees and installed dpkg
  package search. Selected SSH directives, UFW status and Docker inventory when
  available to the OS identity. No mock production data.
- A capability-confined text file manager with atomic writes, directory creation,
  metadata and a permission editor. No arbitrary filesystem root access.
- Application account roles, session revocation, monitoring preferences, theme,
  searchable/sortable/paginated tables and responsive navigation.
- Separate privileged helper with peer-credential checks and root-owned grants;
  typed account/group/service/process/mode operations. Disabled by installation.

Terminal, firewall/network/SSH changes, package transactions, disk mutation, ACLs,
advanced account changes and scheduled-job changes remain unavailable. Each
corresponding interface explains its actual capability limits.

## Run from source

Use a current stable Rust toolchain, Node.js 24, npm and a Linux host. Development
was verified on x86_64 Linux Mint 22.3 (Ubuntu base), with Rust 1.99 and Node 24.
Debian/Ubuntu and compatible Raspberry Pi OS are the initial targets; fresh-system
installation and ARM64 runtime verification remain pending.

```sh
npm ci --prefix frontend
npm run build --prefix frontend
cargo run --bin linuxpilot
```

Run as your normal **unprivileged** user. Open **http://127.0.0.1:8080**.
Read `var/setup-token` locally and use it to create the first application account.
There is no default password. `var/` contains private local development data.
The initial file root is `var/files/`.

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
  Policy[Root-owned per-actor policy] --> Helper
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
sudo scripts/install.sh target/packages/linuxpilot_0.1.1_amd64.deb
```

The API binds to loopback and runs as `linuxpilot`. The installer never enables
the privileged helper. After creating your first application administrator,
an OS administrator can authorize supported root operations:

```sh
sudo linuxpilot-authorize
```

This selects the sole enabled application administrator. Use `--user NAME` when
there are multiple administrators, `--service nginx.service` to explicitly allow
a service, `--dry-run` to review, and `--revoke --user NAME` to revoke OS grants.
Root operations run in the separate helper; the HTTP server stays unprivileged. See [installation](docs/installation.md),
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
npm run test:e2e
```

Tests use isolated application databases and file roots. They do not create host
users, change groups, signal host services, edit SSH/firewalls or touch disks.
The helper is absent from browser tests; denied privileged operations are tested.
See [testing](docs/testing.md) for remaining privileged coverage.

## Documentation

[API](docs/api.md) · [Security](SECURITY.md) · [Dependency review](docs/dependency-review.md) · [Troubleshooting](docs/troubleshooting.md)
· [Contributing](CONTRIBUTING.md) · [License](LICENSE)

## Roadmap

Finish privileged integration fixtures and distribution packaging validation,
then account/authorized-key lifecycle, ACL/ownership operations and durable jobs.
Add APT previews and recovery, connectivity rollback for network/firewall/SSH,
restricted scheduling, explicit Docker capabilities, and finally a restricted PTY
terminal. The exact remaining work lives in `IMPLEMENTATION_STATUS.md`.

Licensed under MIT. No releases or external support channels are implied by this
source repository.
