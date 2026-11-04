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
sudo scripts/install.sh /absolute/path/to/linuxpilot_0.1.1_amd64.deb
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

Read the security model first. Create an application administrator through the
initial setup page, using the installed token at `/var/lib/linuxpilot/setup-token`.
No OS account needs to be named root. Then run locally on the server:

```sh
sudo linuxpilot-authorize --dry-run
sudo linuxpilot-authorize
```

The command selects the sole enabled application administrator; with multiple
administrators, specify `--user NAME`. It grants only the implemented typed helper
permissions: user creation/password operations, regular groups, file mode changes,
process signals and service management. Target restrictions continue to apply.
It cannot enable unimplemented package/firewall/network/terminal functionality.

Service control additionally requires explicit unit names:

```sh
sudo linuxpilot-authorize --user admin --service nginx.service
```

Repeat `--service` for each permitted unit. This allowlist is shared by all
actors granted `services.manage`; adding a unit makes it available to each of
those actors. The command updates root-owned grants and
starts/enables only `linuxpilot-helper.service`; it does not start/stop the listed
application services. Existing grants for other actors are retained. A private
backup of the previous policy is created; a helper activation failure restores
the old policy. Account reads run as the unprivileged service identity, so this
tool does not leave root-owned SQLite WAL/SHM files behind.

To revoke an account's OS permissions, including a disabled/demoted account:

```sh
sudo linuxpilot-authorize --user admin --revoke
```

The helper reloads the policy for every request; no restart is required to revoke.
Only an OS administrator can run this command. The browser cannot grant itself
OS permissions. Python 3.11+ is required and declared by the package.

When working directly from this source checkout against an existing installation,
the same tool is available without installing the new package:

```sh
sudo python3 scripts/authorize-admin.py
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
