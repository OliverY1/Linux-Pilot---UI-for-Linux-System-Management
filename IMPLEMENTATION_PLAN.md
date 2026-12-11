# LinuxPilot implementation plan

A checked item means the described slice is implemented and verified; it does not
mean all requirements in that product phase are finished. Exact coverage and
limitations are in IMPLEMENTATION_STATUS.md.

- [x] Inspect workspace; choose native, single-host modular-monolith architecture.
- [x] Rust workspace, Axum, SQLite migrations, configuration, errors and logging.
- [x] Sessions, CSRF/Origin, permission enforcement and audit.
- [x] React shell, design components, 19 navigation destinations and typed client.
- [x] Shared real monitoring, persisted history, metrics WebSocket and charts.
- [x] Local users/groups/processes/systemd/journal/network/storage/package inventory.
- [x] Confined file text workflows and graphical permission inspection/editor.
- [x] Helper IPC, root-owned policy, safe target validation and tests.
- [ ] Linux account sign-in through PAM with cockpit-style limited/administrative access (0.2.0: built and tested on Debian 13 amd64 and Debian 12 arm64; Ubuntu and upgrade tests pending).
- [x] Sessions, monitoring preferences and security guidance.
- [x] Component/API/security/browser tests, helper IPC tests, and native amd64 package build.
- [x] systemd definitions, installation/upgrade scripts, documentation and CI sources.
- [ ] Disposable privileged mutation and fresh-package integration tests (opt-in harness added; VM execution pending).
- [ ] Native ARM64/Raspberry Pi OS verification and supported-distribution matrix.
- [ ] Complete Linux account/key/group lifecycle and ACL/ownership operations (modify/expiry/delete/SSH keys, group rename/delete, per-file `chown`/`set_acl`, and 0.14.0 bounded recursive `chmod`/`chown`/`set_acl` + `managed`-scope file revisions added; home-dir move pending).
- [x] Durable operation job ledger, background worker recovery, live journal logs, cursor pagination, and APT simulation preview/classification.
- [x] Privileged APT transactions (refresh, upgrade, install, remove, purge, dpkg repair) with re-planned removal checks, transient systemd units, job recovery, held packages (`0.12.0`: `apt-mark`), and `unattended-upgrades` configuration (`0.12.0`: `99linuxpilot-unattended-upgrades`).
- [x] OpenAPI schema and TypeScript contract generation (`0.8.0`: `GET /api/v1/openapi.json`; `0.16.0`: full typed schemas exported to `docs/openapi.json` and generated to `frontend/src/types/generated.ts` via `scripts/generate-contracts.py --check`).
- [x] Rollback-based firewall, network and SSH configuration (0.4.0: UFW firewall and OpenSSH drop-in; 0.10.0: runtime `iproute2` network rollback; 0.13.0: persistent `netplan`/`systemd-networkd`/`ifupdown` drop-in authoring; 0.16.0: persistent `NetworkManager` `.nmconnection` drop-in authoring with preview & timed rollback).
- [x] Storage administration, complete Docker and typed scheduled jobs (0.5.0: Docker & systemd scheduled jobs; 0.6.0: SMART disk health, `/etc/fstab` & active mount inspection, and safe mount/unmount/remount-ro/TRIM actions).
- [x] Restricted OS identity and PTY terminal lifecycle (0.7.0: native Rust POSIX PTY engine in `privileged-helper`, `/ws/terminal` WebSocket bridge with 5s session revalidation, configurable idle timeout, max 4 sessions, and lazy-loaded xterm.js UI).
- [x] Second-factor sign-in, backup/restore UI (`0.8.0`: configuration export/validate/restore UI; `0.9.0`: RFC 6238 TOTP two-factor sign-in, QR setup, replay protection, and 8 single-use recovery codes).
- [ ] Independent security review, signed releases and final production validation.
