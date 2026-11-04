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

## Authentication

`GET /auth/status` returns `setup_required`. `POST /auth/setup` takes `username`,
`password`, `setup_token`; `POST /auth/login` takes `username`, `password`.
Include `Content-Type: application/json` and the exact configured `Origin`.
A successful response sets an HttpOnly SameSite=Strict session cookie.
`GET /auth/me` returns `id`, `username`, `role`, `permissions`, `csrf`.
Use that token as `X-CSRF-Token` on subsequent mutations, including logout.
`POST /auth/logout` revokes the current session and clears its cookie.
Tokens/passwords must never appear in URLs or application logs. An incorrect
bootstrap token returns `invalid_setup_token` (403), separately from RBAC denial.
Leading/trailing copied whitespace is ignored for setup tokens only.

## Read routes

| GET path | Required permission | Response |
| --- | --- | --- |
| /system | system.read | Latest metrics plus application version |
| /metrics | system.read | Latest Metrics or null |
| /metrics/history | system.read | Latest 360 persisted samples, oldest first |
| /processes | processes.read | Shared collector's process list |
| /users | users.read | Local passwd inventory without hashes |
| /groups | groups.read | Local group inventory without password fields |
| /services | services.read | Loaded service and timer units via D-Bus |
| /services/{name} | services.read | Dependencies and unit file state |
| /logs | logs.read | Up to 200 visible journal entries |
| /network | network.read | iproute2 interfaces/routes, DNS, listeners |
| /firewall | security.read | UFW status, where readable |
| /storage | storage.read | lsblk tree, swap, RAID information |
| /packages?q= | packages.read | Installed dpkg packages, up to 500 matches |
| /ssh | ssh.read | Selected main-file sshd directives, not effective config |
| /docker | docker.read | Local engine container inventory, where accessible |
| /scheduler | scheduler.read | Loaded systemd timers |
| /security/overview | security.read | Explained deterministic findings, UID 0 accounts |
| /files?path=. | files.read | Up to 2000 managed-root entries and metadata |
| /files/content?path=relative | files.read | UTF-8 text up to 1 MiB |
| /settings | system.read | Configuration and effective monitoring preferences |
| /accounts | accounts.manage | Application accounts, excluding hashes |
| /sessions | authenticated | Own active session dates, excluding secrets |
| /audit | audit.read | Latest 200 audit records |
| /capabilities | authenticated | Permissions, actor UUID, disabled capabilities |

Log query options: `unit=ssh.service`, `priority=0..7` (that severity and above),
`since=2026-11-04 12:00:00`, `boot=true`. URL-encode values. Journal access is
restricted to what the API OS identity may read. Current log paging is a bounded
recent selection; cursors/full-history pagination remain unimplemented.

## Application mutations

| Method/path | Permission | Body |
| --- | --- | --- |
| PUT /settings | settings.manage | sample_seconds (2..60), retention_days (1..30) |
| POST /accounts | accounts.manage | username, password (12..256 bytes), role |
| PUT /accounts/{id} | accounts.manage | role, disabled |
| DELETE /sessions | authenticated | None; revoke all own sessions |
| POST /files/directory | files.write | path |
| PUT /files/content | files.write | path, content, confirmed:true |

Roles: viewer, operator, user_manager, administrator. Accounts cannot change
their own role/disable themselves. Changes revoke target sessions; the last active
administrator is protected. Custom role editing is not implemented.

## Privileged operations

`POST /operations` accepts `{ "operation": <typed operation>, "confirmed": true }`.
It requires both the listed web permission and a matching root-owned actor grant.
The helper may reject a target independently. The file path is relative to its
policy's `file_root`. No arbitrary command field exists.

| operation discriminator | Fields | Permission |
| --- | --- | --- |
| create_user | username | users.create |
| lock_user | username, locked:boolean | users.modify |
| set_password | username, password | users.modify |
| create_group | name | groups.manage |
| group_member | group, username, add:boolean | groups.manage |
| service | name, action | services.manage |
| signal | pid, start_time, signal | processes.manage |
| chmod | path, mode (integer) | permissions.manage |

Service actions: start, stop, restart, reload, enable, disable; names must end in
`.service` and be in the OS allowlist. Signals: terminate, kill, hangup. Process
start_time is the epoch-seconds value from `/processes`, not an arbitrary PID.
Mode is a JSON integer (e.g. 416 decimal equals octal 0640); special/world-write
bits are prohibited. No recursive chmod exists.

Success returns `result: {ok:true,code:"completed",message:"Operation completed"}`.
Timeout results are uncertain: inspect OS state and audit before retrying.

## WebSocket

`/ws/metrics` requires a valid session cookie, `system.read`, and exact browser
Origin. Each message is the same Metrics object as `/metrics`. Revocation or
permission loss closes the stream within five seconds. Maximum 32 live streams;
clients should fall back to polling and reconnect with backoff.
Live log, terminal and job-progress WebSockets are not implemented.

## Contracts

Shared helper contracts/validation live in `shared/src/lib.rs`; browser types are
in `frontend/src/types/api.ts`. Metrics use byte counts, percentages and Unix
seconds; journal source timestamps are microsecond strings. OpenAPI/type code
generation is pending and should be added before a stable external API release.
