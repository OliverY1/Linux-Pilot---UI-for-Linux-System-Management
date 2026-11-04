# Troubleshooting

**API refuses root:** expected. Run as the normal development user or installed
`linuxpilot` system identity. Only the separate helper requires root.

**Setup token not visible:** it is stored at `data_dir/setup-token`, mode 0600.
Read it locally under the correct identity. Successful setup removes it. Restart
reuses a private existing token when no account exists. Do not print it into logs.

**“You do not have permission for this operation” during initial setup:** older
builds use this generic error for a mismatched setup token. The installed system
service uses `/var/lib/linuxpilot/setup-token`, independently of `var/setup-token`
in a source checkout and `var/e2e/data/setup-token` in tests. Read the installed
one locally with `sudo awk '1' /var/lib/linuxpilot/setup-token`; the newline helps
avoid accidentally copying your shell prompt. Paste only the token into the token
field, and choose an application username/password separately. Do not delete or
replace the token file; the running service keeps the token loaded in memory.
New builds report `invalid_setup_token` and trim copied surrounding whitespace.

**CSRF/Origin failures:** use the exact configured `public_origin`, including
scheme/hostname/port. A frontend dev server needs its own origin in the API
configuration. Login and setup also require Origin. After session revocation,
sign in again; never disable the guard to work around proxy configuration.

**Secure cookie is not sent:** use HTTPS when secure_cookies=true. TLS terminates
at a trusted reverse proxy, while the API remains on loopback.

**Privileged helper unavailable/denied:** the service is intentionally disabled
and grants empty after installation. Check `systemctl status linuxpilot-helper`,
its journal, API uid, socket mode, root-owned policy mode 0600, actor UUID,
operation permission and exact service allowlist. Web Administrator is insufficient.
After initial application setup, use `sudo linuxpilot-authorize --dry-run` and
then `sudo linuxpilot-authorize` (or `sudo python3 scripts/authorize-admin.py`
from the source checkout). This requires local sudo authentication; do not share
your sudo password through a browser or chat. If no account exists, finish the
setup page first. Service targets require explicit `--service NAME.service`.
Do not add linuxpilot to sudo or docker to bypass the boundary.

**Network/systemd/journal data unavailable:** verify the OS tools/system D-Bus
exist and the API identity has appropriate read permission. Empty journals can
mean no visible entries, not zero system events. The application does not add
broad journal groups automatically. The scheduler lists only loaded timer units.

**SSH/Docker/UFW unavailable:** those components may not be installed or may deny
OS read access. A clear unavailable state is expected. Docker control is disabled;
adding the service account to the docker group would grant host-level authority.

**Files inaccessible:** paths must be relative to file_root; symlinks cannot escape
it. Only regular UTF-8 files up to 1 MiB can be edited. The installed systemd
sandbox permits writes in the application state tree and `/srv/linuxpilot/files`. Atomic writes replace
ownership/mode with private API-owned files. This is not a general root file editor.

**Charts initially empty:** CPU/network deltas require one sample interval before
the first reading. History accumulates from real samples, never synthetic points.
A blocked WebSocket falls back to five-second polling. Check proxy Upgrade headers.

**SQLite or disk pressure:** inspect journal errors, free disk space and retention
settings. History API output is capped, but retained samples still use disk.
Audit retention is fixed at 90 days. Never copy a live WAL database without a
consistent backup procedure. See release guide.

**Forgot administrator password:** recovery UI/CLI is not implemented. Restore a
known protected backup offline or follow a reviewed maintainer recovery procedure.
Deleting the database erases application identities/history and is not a routine
password-reset mechanism.

**Package cannot install on an older distribution:** libc dependency bounds come
from the actual build. Build on the oldest target distro instead of overriding
dpkg's dependency checks. ARM64 requires native or explicitly cross-validated builds.
