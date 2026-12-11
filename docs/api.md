# API v1

All paths are under `/api/v1`. Successful responses are JSON objects/arrays or
nullable metrics before the first sample. Errors use:

```json
{"error":{"code":"permission_denied","message":"You do not have permission for this operation"}}
```

Typical status codes: 400 invalid input, 401 unauthenticated, 403 CSRF/permission/
helper denial, 404 unknown API, 409 OS conflict, 429 rate limit, 501 unavailable
adapter/tool. Internal database/OS details are logged server-side, not returned.
Malformed JSON and queries are normalized into the error envelope. Framework
method/upgrade errors may still use framework responses.

## API v1 stability and contract generation

- The canonical OpenAPI 3.1.0 specification is served at `GET /api/v1/openapi.json`, emitted by `linuxpilot --print-openapi`, and committed at `docs/openapi.json`.
- Frontend contract types (`frontend/src/types/generated.ts`, re-exported by `frontend/src/types/api.ts`) are generated deterministically by `python3 scripts/generate-contracts.py` and verified for zero drift in CI (`python3 scripts/generate-contracts.py --check`) and `tests/test_contracts.py`.
- Within the `v1` API surface, additive response fields and new optional request fields are backwards-compatible; breaking endpoint or payload changes require a new API version prefix.

## Health probe

| Method/path | Auth | Result |
| --- | --- | --- |
| GET /healthz | None | Root-level unauthenticated readiness probe (`{"status":"ok","version":"..."}`, `Cache-Control: no-store`); never exposes host or helper secrets |

## Authentication

LinuxPilot has no accounts of its own. People sign in with their Linux account,
and the privileged helper checks the password through PAM (`/etc/pam.d/linuxpilot`).
Non-root system accounts (UID 1–999) and accounts without a login shell are
refused with the same `authentication_failed` error as a wrong password. Direct
`root` sign-in is enabled by default (`allow_root_login = true` in
`/etc/linuxpilot/helper.toml`, with `allow_root_terminal = false` by default).

A session starts with **limited access**: read-only views of the system. A member
of an administrator group (`sudo` by default, see `admin_groups` in the helper
policy) can turn on **administrative access** by entering their password again,
like `sudo` or cockpit. The helper then issues a token that the API keeps in memory
only and revalidates every 30 seconds; removing someone from `sudo` ends their
administrative access within that time. Root operations are refused without it.

| Method/path | Body | Result |
| --- | --- | --- |
| GET /auth/status | None | `authentication: "linux"`, `helper_available` |
| POST /auth/login | username, password, administrative?, totp_code? | Session cookie; `csrf`, `administrator` (returns `totp_required` / `invalid_totp` when 2FA is active) |
| GET /auth/me | None | username, uid, can_administer, administrator, permissions, csrf |
| POST /auth/administrative | password | `administrator: true`; turns on administrative access |
| DELETE /auth/administrative | None | `administrator: false`; returns to limited access |
| POST /auth/logout | None | Ends the session and its administrative access |
| GET /auth/2fa | None | Two-factor TOTP status (`enabled`, `pending`, `recovery_codes_remaining`, `verified_at`) |
| POST /auth/2fa/setup | `{}` | Generates a pending TOTP secret and `otpauth_uri` |
| POST /auth/2fa/confirm | code | Verifies initial 6-digit TOTP code, enables 2FA, returns 8 recovery codes |
| POST /auth/2fa/disable | password, code | Verifies Linux password + TOTP/recovery code and disables 2FA (shares 8/min rate limit) |
| POST /auth/2fa/recovery-codes | code | Verifies current TOTP code and replaces all 8 single-use recovery codes |

Include `Content-Type: application/json` and the exact configured `Origin`.
The session cookie is HttpOnly and SameSite=Strict. Use the `csrf` value as
`X-CSRF-Token` on every later mutation, including logout. Passwords and tokens
must never appear in URLs or logs.

Sign-in errors: `authentication_failed` (401), `totp_required` (401; 2FA is enabled for this Linux account and `totp_code` was omitted), `invalid_totp` (401; invalid or replayed authenticator/recovery code), `password_expired` (403; change the
password over SSH or at the console), `account_unavailable` (403; the password was
right but PAM's account checks refused, for example an expired or locked account),
`authentication_unsupported` (403; PAM asked for more than one secret, such as a
one-time code, which the web sign-in cannot answer), `too_many_attempts` (429), `rate_limited`
(429; login and `POST /auth/administrative` share 8 attempts per minute per client
address), `helper_unavailable` (503; the helper service is not running).
Turning on administrative access can also return `not_administrator` (403).
Routes that need administrative access return `administrative_access_required`
(403) during limited access; `admin_session_invalid` (403) means the helper no
longer accepts the session's administrative token and the client should refresh
`/auth/me`.

Permissions with limited access: `system.read`, `processes.read`, `users.read`,
`groups.read`, `services.read`, `network.read`, `storage.read`, `packages.read`,
`ssh.read`, `scheduler.read`, `security.read`. Administrative access adds
`logs.read`, `files.read`, `files.write`, `permissions.read`, `permissions.manage`,
`docker.read`, `docker.manage`, `scheduler.manage`, `storage.manage`, `terminal.access`, `audit.read`, `settings.manage`, `processes.manage`,
`services.manage`, `packages.manage`, `firewall.manage`, `ssh.manage`,
`users.create`, `users.modify`, `users.delete`, `groups.manage`.

## Read routes

| GET path | Required permission | Response |
| --- | --- | --- |
| /system | system.read | Latest metrics plus application version |
| /metrics | system.read | Latest Metrics or null |
| /metrics/history | system.read | Latest 360 persisted samples, oldest first |
| /processes | processes.read | Shared collector's process list |
| /users | users.read | Local passwd inventory without hashes, with an `administrator` flag |
| /users/{username}/ssh-keys | users.modify | Authorized keys for a regular user via helper |
| /groups | groups.read | Local group inventory without password fields |
| /services | services.read | Loaded service and timer units via D-Bus |
| /services/{name} | services.read | Dependencies and unit file state |
| /logs | logs.read | Up to 200 visible journal entries with cursors |
| /network | network.read | Helper-backed iproute2 interfaces (with loopback protection), IPv4/IPv6 routes, structured DNS, listeners, detected persistence backend, management flag, and any pending timed rollback (falls back to unprivileged read-only inspection if helper is offline) |
| /network/profiles | network.read | LinuxPilot-managed `99-linuxpilot-*` persistent network drop-ins, detected backend, `writable_persistence`, `unsupported_reason`, `helper_available`, `management`, and pending `network_profile` rollback (with offline fallback) |
| /firewall | security.read | Structured UFW status, defaults, logging, numbered rules (or staged rules when inactive), management flag, and any pending timed rollback |
| /storage | storage.read | Block device tree (`lsblk`), SMART disk health (when `smartmontools` is installed), `/etc/fstab` entries, active mounts, swap devices, `/proc/mdstat` RAID state and `management` flag |
| /packages?q= | packages.read | Installed dpkg packages, up to 500 matches |
| /packages/updates | packages.read | Pending updates from an APT simulation with their security class, `lists_updated` (Unix time of the newest package list), `reboot_required` and `reboot_packages`, `interrupted` (an unfinished dpkg run), `error` (why APT could not simulate, or null) and `management` (whether the helper policy allows package transactions) |
| /packages/holds | packages.read | Held Debian packages reported by `/usr/bin/apt-mark showhold` (`holds`, `installed`, `management`) |
| /packages/unattended-upgrades | packages.read | Automatic `unattended-upgrades` configuration parsed from `20auto-upgrades`, `50unattended-upgrades`, and `99linuxpilot-unattended-upgrades`, `apt-daily-upgrade.timer` state, `installed`, `managed_file`, `managed_exists`, `effective_summary`, `management`, and `reason` |
| /packages/sources | packages.read | Configured APT repositories from `/etc/apt/sources.list` and `/etc/apt/sources.list.d/*.{list,sources}` (`file`, `format`, `enabled`, `protected`, `uris`, `suites`, `components`, `signed_by`, `keyring_exists`, `management`) |
| /packages/{name} | packages.read | Package metadata from dpkg-query -s |
| /ssh | ssh.read | Effective OpenSSH settings (`sshd -T`), systemd service/socket activation state, managed drop-in overrides (`00-linuxpilot.conf`), management flag, and any pending timed rollback |
| /docker | docker.read | Helper-backed Docker engine inventory (version, containers, images, volumes, networks, opt-in `management` flag) |
| /docker/containers/{id}/logs | docker.read | Bounded stdout/stderr logs for one container (`?tail=1..500`, default 200, capped at 32 KiB) |
| /scheduler | scheduler.read | Systemd timer inventory (schedule, next/last run, target unit, enabled state) and LinuxPilot-managed job metadata |
| /terminal/status | system.read | Whether interactive browser terminal sessions are enabled (`enabled`), idle timeout (`idle_seconds`), and `helper_available` |
| /security/overview | security.read | Explained deterministic findings, UID 0 accounts |
| /files?path=.&scope=managed | files.read | Up to 2000 entries with name, directory, symlink, size, mode, uid, gid and `modified` (Unix seconds). `scope` is `managed` (default, server `file_root`), `home` (signed-in regular user's Linux home directory via privilege-dropped helper worker), or `root` (system root `/` — strictly restricted to authenticated `root` UID 0 sessions) |
| /files/content?path=relative&scope=managed | files.read | UTF-8 text up to 1 MiB and SHA-256 digest |
| /files/download?path=relative&scope=managed | files.read | Raw confined regular file download up to 4 MiB |
| /files/acl?path=relative | files.read | Regular single-link file or confined directory POSIX ACL entries via getfacl (`scope=managed` only) |
| /files/revisions?path=relative&dir=relative&scope=managed | files.read | List up to 50 stored `managed`-scope file revisions (`id`, `path`, `sha256`, `size`, `actor`, `action`, `created_at`) for a file (`path`) or folder (`dir`, including deleted files). Rejects `scope=home` and `scope=root` |
| /files/revisions/{id} | files.read | Detailed metadata and content (`is_utf8`, `content` UTF-8 string or `null` for binary) for one stored file revision |
| /settings | system.read | Configuration and effective monitoring preferences |
| /settings/export | settings.manage + audit.read | Sanitized configuration backup JSON bundle (`schema_version: 2`, preferences, configuration, helper policy) |
| /openapi.json | system.read | OpenAPI 3.1.0 specification covering all `/api/v1` endpoints |
| /sessions | authenticated | Own sessions with `current` and `administrative` flags |
| /audit | audit.read | Latest 200 hash-chained audit records (including `prev_hash` and `entry_hash`) |
| /audit/verify | audit.read | Verify SHA-256 audit hash-chain continuity across all retained entries and report external sink status |
| /audit/export | audit.read | Download up to 10,000 chronological hash-chained audit events as JSON Lines (`application/x-ndjson`) |
| /jobs | audit.read | Latest 100 durable privileged operation jobs |
| /jobs/{id} | owner or audit.read | Status and result metadata for one job; package transactions add `transaction` (its systemd unit) and `output` (the last 16 KiB) |
| /capabilities | authenticated | Permissions, username, administrator flags, disabled capabilities |

Log query options: `unit=ssh.service`, `priority=0..7` (that severity and above),
`since=2026-11-04 12:00:00`, `boot=true`, `cursor=<journal_cursor>`. URL-encode
values. Journal access is restricted to what the API OS identity may read. Responses
return newest-first pages with `next_cursor` and `has_more` for older-entry paging.

## Application mutations

| Method/path | Permission | Body |
| --- | --- | --- |
| PUT /settings | settings.manage | sample_seconds (2..60), retention_days (1..30) |
| POST /settings/validate | settings.manage | Exported JSON backup bundle; returns preference diff and read-only host warnings without mutating state |
| POST /settings/restore | settings.manage | `backup` bundle and `confirmed: true`; restores validated monitoring preferences atomically and audits `settings.restore` |
| DELETE /sessions | authenticated | None; end all own sessions and their administrative access |
| POST /files/directory | files.write | path |
| PUT /files/content | files.write | path, content, confirmed:true, expected_sha256?, create_only?. An existing file keeps its permission bits, owner, group and access ACL |
| POST /files/rename | files.write | from, to, confirmed:true |
| POST /files/copy | files.write | from, to, confirmed:true |
| POST /files/delete | files.write | path, confirmed:true |
| POST /files/upload | files.write | Query `path`, `confirmed=true`, `overwrite?`; raw body <= 1 MiB. In `managed` scope, `overwrite=true` snapshots the replaced regular file (`<= 1 MiB`) into revision history |
| POST /files/revisions/{id}/restore | files.write | `confirmed:true`, `expected_sha256?`. Restores a stored `managed`-scope revision atomically (refuses existing directories or symlinks) and snapshots the prior disk file if `<= 1 MiB` |
| POST /network/profiles/preview | network.read | `profile` (`NetworkProfileSpec`), `delete?`, `backend?`. Validates and renders a `99-linuxpilot-<iface>.*` drop-in, compares against any existing helper-read drop-in (`previous`, `changed`), and reports `ifupdown` collision warnings |
| POST /packages/preview | packages.read | action (`upgrade`, `install`, `remove` or `purge`), packages. A dry run (`apt-get -s`): `install_or_upgrade`, `remove`, `protected` (protected packages it would remove), `summary`, `output` |

Passwords are changed with the `set_password` operation or on the server itself.

## Privileged operations

`POST /operations` accepts `{ "operation": <typed operation>, "confirmed": true }`
and executes synchronously. `POST /operations/async` accepts the same payload,
queues the operation into the bounded background worker (`202 Accepted` with
`job_id`), and updates `operation_jobs` (`GET /jobs/{id}`).
Both require administrative access. The API sends the session's administrative
token with the operation; the helper checks that the token is live and that its
user is still in an administrator group before it runs anything, and again when a
queued job starts. The helper may reject a target independently. The file path is relative to its
policy's `file_root`. No arbitrary command field exists.

| operation discriminator | Fields | Permission |
| --- | --- | --- |
| create_user | username | users.create |
| lock_user | username, locked:boolean | users.modify |
| modify_user | username, shell?, comment? | users.modify |
| set_user_expiry | username, expire_date? | users.modify |
| delete_user | username, remove_home:boolean | users.delete |
| set_password | username, password | users.modify |
| list_ssh_keys | username | users.modify |
| add_ssh_key | username, public_key | users.modify |
| remove_ssh_key | username, public_key | users.modify |
| create_group | name | groups.manage |
| rename_group | name, new_name | groups.manage |
| delete_group | name | groups.manage |
| group_member | group, username, add:boolean | groups.manage |
| set_administrator | username, enabled:boolean | users.modify |
| service | name, action | services.manage |
| signal | pid, start_time, signal | processes.manage |
| chmod | path, mode (integer), recursive?:boolean | permissions.manage |
| chown | path, uid, gid, recursive?:boolean | permissions.manage |
| set_acl | path, entries, recursive?:boolean | permissions.manage |
| packages | action, packages, allow_removals | packages.manage |
| set_package_hold | package, hold:boolean | packages.manage |
| configure_unattended_upgrades | config (`enabled`, `origins_mode`, `auto_reboot`, `auto_reboot_time?`, `remove_unused_dependencies`, `remove_unused_kernel_packages`, `autoclean_interval_days`) | packages.manage |
| set_apt_source | file, enabled:boolean | packages.manage |
| storage_mount | target (clean absolute mount path), action (`mount` \| `unmount` \| `remount_ro` \| `fstrim`) | storage.manage |
| firewall | change, rollback_seconds? | firewall.manage |
| ssh_config | settings, rollback_seconds? | ssh.manage |
| network | change, rollback_seconds? | network.manage |
| network_profile | profile (`interface`, `dhcp4`, `dhcp6`, `addresses`, `gateway4?`, `gateway6?`, `nameservers`, `search_domains`, `mtu?`), delete?:boolean, rollback_seconds? | network.manage |
| confirm_rollback | domain (`firewall` \| `ssh` \| `network` \| `network_profile`), id | firewall.manage / ssh.manage / network.manage |
| revert_rollback | domain (`firewall` \| `ssh` \| `network` \| `network_profile`), id | firewall.manage / ssh.manage / network.manage |
| docker_container | container (12–64 hex ID), action (`start` \| `stop` \| `restart` \| `pause` \| `unpause` \| `remove`) | docker.manage |
| docker_logs | container (12–64 hex ID), tail (1..500) | docker.read |
| scheduler_upsert | job (`name`, `description`, `user`, `on_calendar`, `command`, `args`, `working_dir?`, `persistent`, `enabled`) | scheduler.manage |
| scheduler_action | name, action (`enable` \| `disable` \| `run_now` \| `delete`) | scheduler.manage |

`set_administrator` adds or removes a regular account from the first
administrator group with `gpasswd`. People cannot remove their own rights, and
`group_member` and the group operations refuse administrator groups, so this is the
only way to change who can turn on administrative access.

Service actions: start, stop, restart, reload, enable, disable; names must end in
`.service` and be in the OS allowlist. Signals: terminate, kill, hangup. Process
start_time is the epoch-seconds value from `/processes`, not an arbitrary PID.
Mode is a JSON integer (e.g. 416 decimal equals octal 0640); special/world-write
bits are prohibited. Setting `recursive: true` on `chmod`, `chown`, or `set_acl`
(default `false`) performs a step-by-step `O_NOFOLLOW` pre-flight walk from
`file_root` bounded to at most 2,000 entries and depth 32, aborting before any
mutation if a symlink, hardlink (`nlink > 1`), special file, or setuid/setgid
entry is encountered. On directories, recursive `chmod` derives `+x` wherever
read is granted (`(mode & 0o444) >> 2`), and recursive `set_acl` grants
`execute: true` to directory ACL entries that have `read: true` while applying
exact permissions to files.

For `set_package_hold` (`apt-mark hold|unhold -- <package>`) and
`configure_unattended_upgrades` (writing
`/etc/apt/apt.conf.d/99linuxpilot-unattended-upgrades` with `#clear` origin
directives and verifying `/usr/bin/apt-config dump --no-empty`), both operations
require `package_management = true` in `/etc/linuxpilot/helper.toml`.

### Package transactions

`packages` runs one APT transaction. `action` is `refresh` (`apt-get update`),
`upgrade` (`apt-get upgrade`, which never removes or adds packages), `install`,
`remove`, `purge` or `repair` (`dpkg --configure -a`). `install`, `remove` and
`purge` take 1 to 20 Debian package names, optionally architecture-qualified
(`libc6:arm64`); the other actions take none. `allow_removals` lists the packages
the administrator saw being removed in `POST /packages/preview`.

The helper simulates the transaction again and refuses it, changing nothing, if
it would remove a protected package or any package that is neither named (for
`remove` and `purge`) nor in `allow_removals`. It then starts the transaction as
the transient systemd unit `linuxpilot-apt-<16 hex digits>.service` and answers
at once; the result's `data` holds `transaction`, `removals` and `changes`. Use
`POST /operations/async`: the job stays `running` (code `started`) and the API
follows the unit, storing its output, until it ends as `succeeded` (`completed`)
or `failed` (`transaction_failed`, `transaction_lost` when systemd no longer knows
the unit, or `helper_unavailable`). The unit does not depend on the API or the
helper, so a transaction that upgrades LinuxPilot keeps running while both
restart, and the API follows it again when it is back. Only one transaction runs
at a time.

### Timed rollback for firewall, SSH, and network changes

`firewall`, `ssh_config`, `network`, and `network_profile` snapshot the previous configuration to
`/run/linuxpilot-rollback/<domain>.json` (root-owned `0700` directory, mode `0600`), apply the
validated change, and schedule a transient systemd timer
(`linuxpilot-rollback-firewall.timer`, `linuxpilot-rollback-ssh.timer`,
`linuxpilot-rollback-network.timer`, or `linuxpilot-rollback-network-profile.timer`,
default 60 seconds, configurable 30–300 seconds). Only one unconfirmed change may be pending per domain at a time.

- Call `confirm_rollback` with the returned `id` before the deadline to keep
  the change and cancel the timer.
- Call `revert_rollback` to restore the previous state immediately.
- If the timer expires without confirmation, systemd invokes
  `linuxpilot-helper --rollback <domain> <id>` in a root unit to restore the
  exact snapshot automatically.

For `network` (`network.manage`, controlled by `network_management = true` in
`/etc/linuxpilot/helper.toml`), typed actions (`set_link_state`, `set_mtu`,
`add_address`, `delete_address`, `add_route`, `delete_route`) apply immediately
to the live kernel stack via `iproute2` without overwriting persistent netplan,
NetworkManager, systemd-networkd, or ifupdown profiles across reboots. Loopback
(`lo`), link-local `fe80::`, and kernel routes are protected, and the rollback
snapshot restores the exact administrative link state, MTU, non-link-local IPv4/IPv6
addresses, and non-kernel routes on the affected interface.

For `network_profile` (`network.manage`, controlled by `network_management = true`),
LinuxPilot authors or deletes only `99-linuxpilot-<iface>.*` drop-ins under
`/etc/netplan` (mode `0600`), `/etc/systemd/network` (mode `0644`), or
`/etc/network/interfaces.d` (mode `0644`, rejecting `.` in interface names and
refusing interfaces already defined in `/etc/network/interfaces`). Validation
(`netplan generate`) and live apply/restore run via transient
`systemd-run --wait --pipe --quiet` units outside the helper sandbox; if
validation or apply fails, the previous drop-in is restored immediately without
arming a rollback timer. NetworkManager hosts remain read-only for persistent
profiles.

For `ssh_config`, LinuxPilot writes only
`/etc/ssh/sshd_config.d/00-linuxpilot.conf` (never editing
`/etc/ssh/sshd_config`), validates the complete configuration with `sshd -t`
before reloading, and refuses listening-port overrides on hosts using systemd
socket activation (`ssh.socket`, standard on Ubuntu 24.04+).

Success returns `result: {ok:true,code:"completed",message:"Operation completed"}`.
Timeout results are uncertain: inspect OS state and audit before retrying.

## WebSocket

`/ws/metrics` requires a valid session cookie, `system.read`, and exact browser
Origin. Each message is the same Metrics object as `/metrics`. Revocation or
permission loss closes the stream within five seconds. Maximum 32 live streams;
clients should fall back to polling and reconnect with backoff.
`/ws/logs` requires a valid session cookie, `logs.read`, and exact browser Origin,
with optional `unit`, `priority`, and `boot` filters. It streams new `journalctl -f`
entries, revalidates sessions every five seconds, and enforces 16 live slots.
`/ws/terminal` requires a valid session cookie, `terminal.access` (administrative
access), a live helper administrator token, and exact browser Origin, with optional
`cols` (20–300) and `rows` (5–120). The helper opens a POSIX PTY running strictly
as the signed-in non-root Linux user (never root), enforces up to 4 concurrent
sessions and a configurable idle timeout (default 15 minutes), revalidates session
and administrative access every five seconds, and bridges framed JSON
`input`/`resize`/`output`/`exit` messages. Session open and close are audited
without logging keystrokes or terminal output.
`/ws/jobs` requires a valid session cookie and exact browser Origin, with an
optional `job_id` query parameter. Without `job_id` it requires `audit.read`
and pushes an initial `snapshot` frame followed by real-time `job` frames on
every privileged operation state change. With `job_id`, the job owner or an
administrator with `audit.read` receives live status transitions and streaming
package transaction output. Enforces 16 live slots and five-second session
revalidation; clients fall back to polling `/jobs` or `/jobs/{id}` if closed.

## Contracts

Shared helper contracts/validation live in `shared/src/lib.rs`; browser types are
in `frontend/src/types/api.ts`. Metrics use byte counts, percentages and Unix
seconds; journal source timestamps are microsecond strings. `GET /api/v1/openapi.json`
serves the OpenAPI 3.1.0 specification for all API v1 routes, checked against
`backend/src/app.rs` in `tests/test_contracts.py`.
