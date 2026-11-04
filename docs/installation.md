# Installation and remote access

Initial target systems are Debian/Ubuntu with systemd on amd64/arm64 and compatible
Raspberry Pi OS. A native amd64 package is built during local validation; fresh
VM installation and ARM64 validation must be completed before claiming support
for specific distribution releases. The development host is an Ubuntu-derived
Linux Mint system. Do not install on a production server yet.

Build and inspect a package using README instructions. Inspect with
`dpkg-deb --info FILE.deb` and `dpkg-deb --contents FILE.deb`. Installation requires
an OS administrator; running the web application as root is rejected.

```sh
sudo scripts/install.sh /absolute/path/to/linuxpilot_0.1.0_amd64.deb
sudo cat /var/lib/linuxpilot/setup-token
```

Open http://127.0.0.1:8080 and create the first administrator. The token is removed
on successful setup. It is never embedded in web assets or printed by the API.

Installed layout:

| Path | Purpose |
| --- | --- |
| `/usr/bin/linuxpilot` | Unprivileged API |
| `/usr/libexec/linuxpilot/linuxpilot-helper` | Optional privileged helper |
| `/usr/share/linuxpilot/web` | Static frontend |
| `/etc/linuxpilot/linuxpilot.toml` | Server configuration |
| `/etc/linuxpilot/helper.toml` | Root-owned independent grants (0600) |
| `/var/lib/linuxpilot` | Private state (0700) |
| `/srv/linuxpilot/files` | Managed file root |
| `/run/linuxpilot/helper.sock` | Optional IPC socket |

Logs go to journald (`journalctl -u linuxpilot`), rather than a separate log file.
The `linuxpilot` identity has no login shell and is not added to sudo, docker,
adm or systemd-journal. Read visibility follows those OS restrictions.

## Remote access

For private temporary access:

```sh
ssh -L 8080:127.0.0.1:8080 your-server
```

Then browse to http://127.0.0.1:8080 locally. For a TLS reverse proxy, set
`public_origin = "https://admin.example.net"` and `secure_cookies = true`; keep the
backend on loopback. Terminate TLS with a certificate you control, restrict access
by VPN/firewall and forward WebSocket upgrades. Example nginx location inside
your existing TLS server:

```nginx
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
}
```

LinuxPilot does not trust forwarded client-IP headers. Rate limits behind a local
proxy are shared by its direct peer IP. Configure edge rate limits as needed.

## Enable administrative operations

Read the security model first. Obtain an application account's stable actor UUID
from Settings. An OS administrator edits `/etc/linuxpilot/helper.toml`, retaining
root ownership and mode 0600, grants only required operation permissions, and
allows exact service unit names. No web interface can change that policy.

```sh
sudo systemctl enable --now linuxpilot-helper.service
```

Policy is reloaded before every request. Removing grants denies subsequent
requests immediately. Never point helper/file roots at `/`, `/etc`, executable
paths, the database directory itself, or another sensitive tree. Keep a separate
recovery connection. Do not enable unverified adapters on a production system.

## Uninstall

Package removal stops/disables both services. State, managed files, the generated
helper policy and dedicated service identity are retained, including on purge.
They are administrator data. Inspect and back them up before manually removing
`/srv/linuxpilot/files`, `/var/lib/linuxpilot`, `/etc/linuxpilot/helper.toml`, or the service account.
No uninstall hook deletes OS users, groups or files created through the helper.
