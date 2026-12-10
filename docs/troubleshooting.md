# Troubleshooting

**API refuses root:** expected. Run as the normal development user or installed
`linuxpilot` system identity. Only the separate helper requires root.

**“The LinuxPilot helper service is not running”:** sign-in needs the helper.
Check `systemctl status linuxpilot-helper` and `journalctl -u linuxpilot-helper`.
It refuses to start when `/etc/linuxpilot/helper.toml` is not root-owned with mode
0600, when `api_uid` does not match the `linuxpilot` account, or when a parent of
`file_root` is writable by someone other than root. Its socket must match
`helper_socket` in the API configuration.

**Sign-in fails with the right password:** only regular accounts (UID 1000 or
higher with a login shell from `/etc/shells`) can sign in; root and service
accounts are always refused, with the same message as a wrong password. Check
`journalctl -u linuxpilot-helper` for the reason, and that `/etc/pam.d/linuxpilot`
exists. After 10 failures within 5 minutes an account name is paused until 5
minutes after its first failure;
`pam_faillock` may also have locked the account (`faillock --user NAME`).
An expired password must be changed over SSH or at the console first.

**“Administrative access” cannot be turned on:** the account must be in `sudo`
(or another group in `admin_groups`). Add it with `sudo adduser NAME sudo`; no new
sign-in is needed. Administrative access ends when the API or helper restarts;
turn it on again from the top bar.

**CSRF/Origin failures:** use the exact configured `public_origin`, including
scheme/hostname/port. A frontend dev server needs its own origin in the API
configuration. Sign-in also requires Origin. After session revocation,
sign in again; never disable the guard to work around proxy configuration.

**Secure cookie is not sent:** use HTTPS when secure_cookies=true. TLS terminates
at a trusted reverse proxy, while the API remains on loopback.

**Privileged operation denied:** the helper checks every operation itself. Service
control works only for units listed in `services` in the helper policy, and
account and group changes refuse root, system and service accounts and privileged
groups. The helper's journal names the reason. Do not add `linuxpilot` to sudo or
docker to work around the boundary.

**Package buttons are greyed out:** package changes need administrative access, a
running helper and `package_management = true` in the helper policy (the default).

**A package transaction is refused before it starts:** the helper plans it again
and names the reason. "would also remove … not in the preview" means the plan
changed since the preview, for example after the package lists were refreshed:
preview it again. Protected packages (LinuxPilot, APT, dpkg, systemd, sudo, PAM,
OpenSSH server and `protected_packages`) are never removed. "Another package
transaction is still running" refers to a `linuxpilot-apt-*` unit:
`systemctl list-units 'linuxpilot-apt-*'`.

**A package transaction failed:** its output is on the job and in the journal:
`journalctl -u linuxpilot-apt-<id>`. `Could not get lock` means another APT or
dpkg process (often `unattended-upgrades`) held the lock for five minutes; try
again later. If the page reports an interrupted installation, use **Finish it
now**, which runs `dpkg --configure -a`.

**A package job ended with `transaction_lost`:** systemd no longer knew the unit,
usually because the server restarted during the transaction. Check what happened
in `/var/log/apt/history.log` and `/var/log/dpkg.log`, and finish an interrupted
run from the Packages page.

**Network/systemd/journal data unavailable:** verify the OS tools/system D-Bus
exist and the API identity has appropriate read permission. Empty journals can
mean no visible entries, not zero system events. The application does not add
broad journal groups automatically. The scheduler lists only loaded timer units.

**SSH/Docker/UFW unavailable:** those components may not be installed or may deny
OS read access. A clear unavailable state is expected. Docker control is disabled;
adding the service account to the docker group would grant host-level authority.

**Files inaccessible:** paths must be relative to file_root; symlinks cannot escape
it. Only regular UTF-8 files up to 1 MiB can be edited. The installed systemd
sandbox permits writes in the application state tree and `/srv/linuxpilot/files`. Saving keeps a
file's mode, owner, group and ACL. A file owned by another account can only be saved
if it grants the `linuxpilot` account write access; otherwise the save is refused
(`not_writable`). This is not a general root file editor.

**Charts initially empty:** CPU/network deltas require one sample interval before
the first reading. History accumulates from real samples, never synthetic points.
A blocked WebSocket falls back to five-second polling. Check proxy Upgrade headers.

**SQLite or disk pressure:** inspect journal errors, free disk space and retention
settings. History API output is capped, but retained samples still use disk.
Audit retention is fixed at 90 days. Never copy a live WAL database without a
consistent backup procedure. See release guide.

**Forgot a password:** LinuxPilot uses Linux passwords. Reset it as for any other
account (`sudo passwd NAME` over SSH or at the console), or from the Users page
with another administrator's account.

**Package cannot install on an older distribution:** libc dependency bounds come
from the actual build. Build on the oldest target distro instead of overriding
dpkg's dependency checks. ARM64 requires native or explicitly cross-validated builds.
