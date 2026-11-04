# Configuration

Load TOML using `linuxpilot --config /path/to/file.toml`. Without a file, local
development defaults apply. Unknown options and invalid bounds fail startup.
Installed defaults are in `packaging/linuxpilot.toml`.

| Option | Development default | Meaning |
| --- | --- | --- |
| bind | 127.0.0.1:8080 | Listener address; default is loopback |
| public_origin | http://127.0.0.1:8080 | Exact browser origin, without trailing slash |
| secure_cookies | false | Require HTTPS cookies; true with a TLS proxy |
| data_dir | var | Private DB and initial setup token |
| web_dir | frontend/dist | Built frontend assets |
| file_root | var/files | Only file tree accessible through the file manager |
| helper_socket | /run/linuxpilot/helper.sock | Local privileged IPC |
| sample_seconds | 3 | Shared sampling interval, 2–60 seconds |
| retention_days | 7 | Metrics retention, 1–30 days |

Sampling and retention saved in Settings persist in SQLite and override TOML on
subsequent starts. Audit retention is currently fixed at 90 days. Cleanup runs
approximately every 20 samples; expired sessions are rejected immediately,
regardless of cleanup timing. Historical API responses contain the latest 360
samples, while older samples remain stored until retention cleanup.

Non-loopback binding requires secure cookies and an HTTPS public origin. The API
does not implement TLS itself; terminate TLS through a reverse proxy or use a
VPN/tunnel. The configured Origin is checked on all mutations and WebSocket
upgrades. `localhost` and `127.0.0.1` are different origins.

Changing listener/file roots/security settings requires an API restart. Its
systemd unit permits writes in `/var/lib/linuxpilot` and `/srv/linuxpilot/files`; custom roots need a
reviewed systemd override. Keep the data directory private and the static assets
root-owned in installed deployments.

The helper policy is a separate, root-owned file. `api_uid` is the dedicated
service's numeric uid. `services` is an exact unit allowlist. Each `[[grants]]`
entry contains an `actor` application UUID and explicit `permissions`. See the
example shipped in `/usr/share/linuxpilot/helper.toml.example`. Web roles never
replace these OS-level grants.

The installed helper root is `/srv/linuxpilot/files`. Its parent `/srv/linuxpilot`
is root-owned, so the API cannot substitute that root directory. Helper startup
and each request reject symlink roots and writable/non-root-owned ancestors.
