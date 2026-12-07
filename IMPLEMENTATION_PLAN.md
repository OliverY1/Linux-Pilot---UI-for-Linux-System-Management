# LinuxPilot implementation plan

A checked item means the described slice is implemented and verified; it does not
mean all requirements in that product phase are finished. Exact coverage and
limitations are in IMPLEMENTATION_STATUS.md.

- [x] Inspect workspace; choose native, single-host modular-monolith architecture.
- [x] Rust workspace, Axum, SQLite migrations, configuration, errors and logging.
- [x] Secure initial setup, sessions, CSRF/Origin, role enforcement and audit.
- [x] React shell, design components, 19 navigation destinations and typed client.
- [x] Shared real monitoring, persisted history, metrics WebSocket and charts.
- [x] Local users/groups/processes/systemd/journal/network/storage/package inventory.
- [x] Confined file text workflows and graphical permission inspection/editor.
- [x] Helper IPC, independent root-owned grants, safe target validation and tests.
- [x] Local root-only grant/revoke CLI with role validation, policy locking and rollback tests.
- [x] Application accounts, sessions, monitoring preferences and security guidance.
- [x] Component/API/security/browser tests, helper IPC tests, and native amd64 package build.
- [x] systemd definitions, installation/upgrade scripts, documentation and CI sources.
- [ ] Disposable privileged mutation and fresh-package integration tests (opt-in harness added; VM execution pending).
- [ ] Native ARM64/Raspberry Pi OS verification and supported-distribution matrix.
- [ ] Complete Linux account/key/group lifecycle and ACL/ownership operations (modify/expiry/delete/SSH keys, group rename/delete, and per-file `chown`/`set_acl` added; home-dir move and recursive ACLs pending).
- [x] Durable operation job ledger, background worker recovery, live journal logs, cursor pagination, and APT simulation preview/classification.
- [ ] OpenAPI schema generation and privileged APT transaction execution/recovery.
- [ ] Rollback-based firewall, network and SSH configuration.
- [ ] Storage administration, complete Docker and typed scheduled jobs.
- [ ] Restricted OS identity and PTY terminal lifecycle.
- [ ] Configurable roles, password recovery/MFA/step-up, backup/restore UI.
- [ ] Independent security review, signed releases and final production validation.
