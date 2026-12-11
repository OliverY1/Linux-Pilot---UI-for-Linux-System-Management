# Configuration

Load TOML using `linuxpilot --config /path/to/file.toml`. Without a file, local
development defaults apply. Unknown options and invalid bounds fail startup.
Installed defaults are in `packaging/linuxpilot.toml`.

| Option | Development default | Meaning |
| --- | --- | --- |
| bind | 127.0.0.1:8080 | Listener address; default is loopback |
| public_origin | http://127.0.0.1:8080 | Exact browser origin, without trailing slash |
| secure_cookies | false | Require HTTPS cookies; true with a TLS proxy |
| data_dir | var | Private database |
| web_dir | frontend/dist | Built frontend assets |
| file_root | var/files | Only file tree accessible through the file manager |
| helper_socket | /run/linuxpilot/helper.sock | Helper socket; sign-in needs the helper |
| sample_seconds | 3 | Shared sampling interval, 2–60 seconds |
| retention_days | 7 | Metrics retention, 1–30 days |
| audit_sink_path | unset | Optional absolute regular-file path (never a symlink) to mirror hash-chained audit events as append-only JSON Lines; under `ProtectSystem=strict`, `/var/lib/linuxpilot/audit.jsonl` works without unit changes (other directories require a `ReadWritePaths` systemd drop-in) |
| audit_syslog | false | When `true`, mirror chained audit events to `/dev/log` (`AUTHPRIV\|INFO`, non-blocking best-effort) |
| trusted_proxies | [] | Optional list of up to 32 reverse-proxy IP addresses or CIDR ranges (wildcards like `0.0.0.0/0` and `::/0` are refused) permitted to supply `X-Forwarded-For` for per-client rate limiting. When empty (default), all proxy forwarding headers are ignored |
| log_format | text | Server log format: `text` (human-readable) or `json` (structured JSON Lines for SIEM/journald ingestion) |

CLI inspection and backup commands:
- `linuxpilot --version`, `linuxpilot --check-config [--config FILE]`, `linuxpilot --print-openapi`
- `linuxpilot backup [--config FILE] --output PATH`
- `linuxpilot restore [--config FILE] --input PATH (--verify-only | --apply)`
- `linuxpilot-helper --version`, `linuxpilot-helper --check-policy [FILE]`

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

The helper policy is a separate, root-owned file (`/etc/linuxpilot/helper.toml`,
mode 0600), read again for every request:

| Option | Default | Meaning |
| --- | --- | --- |
| api_uid | (required) | Numeric uid of the API; every other peer is refused |
| file_root | (required) | Area for privileged mode, owner and ACL changes |
| services | [] | Exact systemd units administrators may control |
| admin_groups | ["sudo"] | Groups whose members may turn on administrative access; the first one is used by the Users page |
| disallowed_users | ["root"] | Accounts that may never sign in, in addition to non-root system accounts (UID below 1000) which are always refused |
| allow_root_login | false | Opt-in direct `root` (UID 0) sign-in via PAM with administrative access for root-only hosts (overrides `disallowed_users` for `root` only; non-root system accounts remain refused). Security page displays a warning when enabled |
| allow_root_terminal | false | Independent opt-in permitting `root` to open `/ws/terminal` browser PTY sessions when both `allow_root_login` and `terminal_enabled` are `true` |
| socket | /run/linuxpilot/helper.sock | Must match the API's `helper_socket` |
| package_management | true | Whether administrators may refresh, upgrade, install and remove APT packages, manage `apt-mark` package holds, toggle third-party APT sources, and configure `/etc/apt/apt.conf.d/99linuxpilot-unattended-upgrades` |
| firewall_management | true | Whether administrators may change UFW firewall rules, defaults, logging and state |
| ssh_management | true | Whether administrators may change managed OpenSSH overrides in `/etc/ssh/sshd_config.d/00-linuxpilot.conf` |
| network_management | true | Whether administrators may apply rollback-guarded runtime `iproute2` interface, MTU, address, and route changes and author persistent `netplan`/`systemd-networkd`/`ifupdown`/`NetworkManager` `99-linuxpilot-*` drop-ins on the Network page |
| docker_management | false | Opt-in Docker container lifecycle control (`start`, `stop`, `restart`, `pause`, `unpause`, non-forced `rm`). Off by default because Docker access is root-equivalent |
| scheduler_management | true | Whether administrators may create, edit, enable, disable, trigger or delete LinuxPilot-managed systemd timers (`linuxpilot-job-*`) |
| storage_management | true | Whether administrators may mount, unmount, remount read-only, or TRIM non-protected filesystems |
| terminal_enabled | true | Whether administrators may open an interactive browser PTY terminal running as their signed-in non-root Linux account |
| terminal_idle_seconds | 900 | Idle timeout for browser terminal sessions in seconds (60–3600) |
| protected_packages | [] | Packages no transaction may remove, in addition to the built-in list (LinuxPilot, APT, dpkg, libc, systemd, sudo, PAM, OpenSSH server and others) |

The example is shipped as `/usr/share/linuxpilot/helper.toml.example`.
`[[grants]]` tables from 0.1 releases are ignored with a warning in the journal.
Sign-in uses the PAM service `/etc/pam.d/linuxpilot`, which includes Debian's
`common-auth` and `common-account`, so password policy, `pam_faillock` and
directory accounts through sssd apply as they do for SSH.

The installed helper root is `/srv/linuxpilot/files`. Its parent `/srv/linuxpilot`
is root-owned, so the API cannot substitute that root directory. Helper startup
and each request reject symlink roots and writable/non-root-owned ancestors.
