# Security model and current limits

## Trust boundaries

The browser is untrusted. Every API handler obtains a live session and checks its
permission. Mutations additionally require the exact configured Origin and the
session's unpredictable CSRF token. Session secrets are random 256-bit values;
only SHA-256 digests are stored. Sessions last 12 hours and can be ended from
Settings. There are no default credentials and no application accounts.

### Signing in

People sign in with Linux accounts, as with cockpit. The API never reads
`/etc/shadow` and never checks a password itself: it passes the name and password
to the privileged helper, which first checks that the account may use LinuxPilot
(a local or NSS account with UID 1000–65533, or `root` (UID 0) unless
`allow_root_login = false` or `"root"` is added to `disallowed_users` in
`/etc/linuxpilot/helper.toml`, with a login shell listed in `/etc/shells`
that is not `nologin` or `false` and not in `disallowed_users`; non-root system
accounts UID 1–999 are always refused) and
then runs the `linuxpilot` PAM service (`auth` and
`account`) in a short-lived child process, like cockpit-session. The child has a
20-second deadline and answers exactly one hidden prompt with the password.
Ineligible accounts wait 2 seconds, about as long as `pam_unix` takes to refuse a
wrong password, and get the same
`authentication_failed` answer, so the sign-in page does not reveal which accounts
exist. The helper allows 10 failures per account name in 5 minutes; the API allows
8 password attempts per minute per client address on login and administrative
access together.

### Limited and administrative access

A session starts with limited access: read-only system views. Logs, files, audit,
settings and every root operation need administrative access. Only members of
`admin_groups` (`sudo` by default) can turn it on, and only by entering their
password again; the helper re-runs PAM and then issues a random 256-bit token,
which it keeps in memory for at most 12 hours. The API keeps the token in memory
only, next to the session, and asks the helper to revalidate it every 30 seconds.
The helper checks the token and the account's **live** group membership on every
operation, including queued jobs when they start. Signing out, returning to
limited access, ending all sessions, removing the account from `sudo` from the
browser, or restarting either service ends administrative access.

Administrative access therefore needs the same proof as `sudo`: membership of an
administrator group and the account's current password. Through LinuxPilot it
reaches only typed operations, which are a subset of what `sudo` already allows
that account. `set_administrator` is the only operation that changes who is an
administrator. Generic group operations refuse administrator groups (and every
other known privileged group, including Ubuntu's `admin`), nobody can remove their
own rights, and an administrator group cannot become an account's primary group.

### Process separation

The API process is unprivileged and has an empty systemd capability bounding set.
The helper is a distinct root process. The API checks that the socket peer is root
before sending any request, including passwords. The helper checks the kernel's
SO_PEERCRED against its configured API uid and refuses everything else. Its
policy and every parent directory must have safe ownership and modes, and the
socket is mode 0660 with the API's group. The policy no longer holds per-account
grants: `admin_groups` decides who can administer, and `services` still names the
only units that can be controlled. Both layers validate typed arguments. Commands
use fixed absolute executable paths and argument arrays, with no shell. Passwords
reach PAM and `chpasswd` through pipes, never argv, logs or audit records.

Regular-account operations protect uid/gid ranges, service identities and known
privileged memberships/groups. This is a Debian-local heuristic, not a complete
sudo/NSS/LDAP privilege analysis. Arbitrary sudo policies, alternate NSS sources,
custom privileged groups and local administrator conventions require review;
add site-specific administrator groups to `admin_groups`.
Group membership changes can grant access to files owned by a regular group;
administrators should keep that effect in mind.

Process signals pin identity with pidfd and verify the collector start time.
Root/system/API processes are excluded. Delivery is performed by a child that
drops to the target uid, so the kernel rechecks signal permission if the process
changes credentials after validation. pidfd availability is required.

## Package transactions

Installing, upgrading and removing packages is root-equivalent: maintainer
scripts run as root. LinuxPilot narrows how a transaction is chosen, not what an
installed package may do, so only install packages from sources you trust.

- The request is typed: an action and Debian package names, validated on both
  sides. There is no field for APT options, `.deb` paths, repositories or
  downgrades, and names follow `--` on the command line.
- The helper plans the transaction again with `apt-get -s` and refuses it,
  changing nothing, if it would remove a protected package or any package the
  administrator did not see in the preview (`allow_removals`). Protected are
  LinuxPilot, APT, dpkg, libc, systemd, D-Bus, sudo, PAM, `login`, `passwd`,
  OpenSSH server and the other packages in `PROTECTED_PACKAGES`, plus
  `protected_packages` from the helper policy. `apt-get` itself still refuses
  essential packages, as `--allow-remove-essential` is never passed.
- When the plan removes nothing, the transaction runs with `--no-remove`, so a
  plan that changes between preview and run cannot remove anything. A plan that
  does remove packages can change in that short window (for example when another
  tool refreshes the package lists); the helper re-plans immediately before it
  starts, and only one LinuxPilot transaction runs at a time.
- The helper's own service is sandboxed, so it does not run APT itself. It asks
  systemd to start one fixed command line as a transient unit,
  `linuxpilot-apt-<id>.service`, with `DEBIAN_FRONTEND=noninteractive` and
  dpkg's `--force-confdef --force-confold` (locally changed configuration files are
  kept). That unit runs as ordinary root, like `apt-get` from a root shell.
- Reading a transaction's state needs no administrative token, because it changes
  nothing and a transaction must stay visible when access ends. Ids are checked
  against `linuxpilot-apt-` and 16 hex digits; nothing else can be queried or
  unloaded.
- `package_management = false` in the helper policy turns all of this off.

There is no automatic rollback: Debian archives rarely keep older versions.
`/var/log/apt/history.log` and the job's stored output record what changed.

### Held packages and unattended-upgrades (0.12.0)

- **`set_package_hold`** (`packages.manage`, gated by `package_management = true`):
  validates `valid_package_name` and invokes `/usr/bin/apt-mark` with fixed
  argument vectors (`hold` or `unhold`, followed by `--` and the validated
  package name) under `env_clear()` and `LC_ALL=C`.
- **`configure_unattended_upgrades`** (`packages.manage`, gated by
  `package_management = true`): verifies `/usr/bin/unattended-upgrade` is
  present, snapshots any existing `/etc/apt/apt.conf.d/99linuxpilot-unattended-upgrades`,
  renders typed `apt.conf(5)` directives with explicit `#clear` origin
  resets (`#clear Unattended-Upgrade::Allowed-Origins;` and
  `#clear Unattended-Upgrade::Origins-Pattern;`) so `50unattended-upgrades`
  defaults are replaced rather than appended to, writes the drop-in atomically
  via `cap_std::fs::Dir` (`O_NOFOLLOW`, `0644` `root:root`, `sync_all`, atomic
  rename — never touching `20auto-upgrades` or `50unattended-upgrades`), and
  validates the effective APT tree using `/usr/bin/apt-config dump --no-empty`.
  If `apt-config` validation fails, the helper restores the previous drop-in
  state immediately.

## Firewall and SSH timed rollback

Connectivity-sensitive UFW and OpenSSH daemon changes use a dead-man's-switch
rollback so an administrator cannot permanently lock themselves out:

- Before applying a change, the helper snapshots the previous state to
  `/run/linuxpilot-rollback/<domain>.json` (root-owned `0700` directory, `0600`
  file): `/etc/ufw/ufw.conf`, `/etc/default/ufw`, `/etc/ufw/user.rules`,
  `/etc/ufw/user6.rules` and active state for UFW; `/etc/ssh/sshd_config.d/00-linuxpilot.conf`
  and service state for OpenSSH.
- OpenSSH changes are always validated with `sshd -t` before reloading; an
  invalid configuration is discarded immediately without touching the running
  daemon. On Ubuntu 24.04+ hosts using `ssh.socket` activation, listening-port
  overrides are refused rather than silently ignored. Disabling both password
  and public-key authentication, or enabling empty passwords, is rejected.
- After applying, the helper schedules a transient systemd timer
  (`linuxpilot-rollback-<domain>.timer`, 30–300 seconds, default 60). Because
  the timer runs under systemd outside `linuxpilot-helper.service`, automatic
  rollback still fires even if the API or helper restarts during the window.
- Confirming removes the snapshot before stopping the timer (preventing a race
  with an expiring timer) and verifies the 16-hex-digit rollback ID so a stale
  timer can never revert a newer confirmed change.
- `firewall_management = false`, `ssh_management = false`, and
  `network_management = false` in `/etc/linuxpilot/helper.toml` disable each
  capability independently.
- Runtime `iproute2` network mutations (`network.manage`) refuse modifying `lo`
  (loopback), link-local `fe80::` addresses, and kernel-managed routes, validate
  strict IP/CIDR/MTU bounds in Rust before invoking `/usr/sbin/ip`, and arm a
  transient `linuxpilot-rollback-network.timer` snapshot restoring administrative
  link state, MTU, addresses, and non-kernel routes automatically if unconfirmed.
- Persistent network profile authoring (`network_profile`, `network.manage`,
  gated by `network_management = true`) writes or deletes **only**
  LinuxPilot-owned drop-ins (`99-linuxpilot-<iface>.*`) under `/etc/netplan`
  (`0600`), `/etc/systemd/network` (`0644`), `/etc/network/interfaces.d`
  (`0644`), or `/etc/NetworkManager/system-connections` (`0600`, deterministic
  RFC 4122 UUIDv5, `autoconnect-priority=99`) using `O_NOFOLLOW` atomic writes,
  never modifying existing vendor or cloud-init files or
  `/etc/network/interfaces`. Interface names reject `lo`, `all`, `default`, and
  `..` (and `ifupdown` rejects `.` in interface names because `run-parts`
  ignores dotted filenames, as well as interfaces already defined in
  `/etc/network/interfaces`). Because `linuxpilot-helper.service` runs under
  `NoNewPrivileges=true` and `RestrictAddressFamilies=AF_UNIX AF_NETLINK`, live
  validation (`netplan generate`) and apply/restore commands (`netplan apply`,
  `networkctl reload`/`reconfigure`, `ifreload -a`/`ifdown`+`ifup`,
  `nmcli connection load`/`up`/`down`/`reload`) execute in short-lived transient
  root units via `/usr/bin/systemd-run --wait --pipe --quiet` in both `apply()`
  and `restore()`. Failed validation or apply immediately restores the previous
  drop-in without arming a timer; successful apply arms
  `RollbackDomain::NetworkProfile` (`linuxpilot-rollback-network-profile.timer`),
  whose `restore()` re-validates `valid_network_interface` and enforces exact
  equality with `expected_dropin_path(backend, interface)`. Unknown backends
  remain read-only.
- The helper unit includes `CAP_NET_ADMIN` and `CAP_NET_RAW` for UFW netfilter
  inspection and rule changes over `AF_NETLINK` (`iptables-nft`, default on
  Debian 12/13 and Ubuntu 22.04/24.04). Servers switched to `iptables-legacy`
  need `AF_INET AF_INET6` added to `RestrictAddressFamilies` via a drop-in.

## File access

All browser paths are relative to one configured directory capability. Absolute
paths, parent traversal, escaped symlinks and special-file text reads are rejected.
Regular text reads and uploads are capped at 1 MiB (downloads and copies up to 4 MiB).
Writes create a private new inode in a resolved parent, sync it, rename within the
same directory handle, and sync the directory. Replacing a symlink replaces the link,
not its target. Saving over an existing regular file keeps its permission bits
(without setuid, setgid or sticky), owner, group and access ACL. When the service
account owns the file it is still replaced atomically; otherwise it is written in
place, which needs write access to the file itself, and the save is refused
rather than changing the owner. Text saves support SHA-256 optimistic concurrency (`expected_sha256`
and `create_only`), and moves/copies refuse to overwrite existing destinations.
Deletes remove only files, symlinks, or empty directories. Managed roots must never
include application state or executables.

In `managed` scope (never `home` or `root` scope, which return `400 Bad Request`), edits,
overwrite uploads, deletes, and revision restores automatically capture
pre-change snapshots of regular single-link files up to `1 MiB` (`O_NOFOLLOW |
O_NONBLOCK`) into SQLite (`file_revisions`, migration `0007_file_revisions.sql`).
Files larger than `1 MiB`, directories, symlinks, and multi-hardlink files are
skipped silently so valid deletions and overwrites are never blocked. The
pre-change content is read before the disk mutation and persisted/pruned inside
a single `BEGIN IMMEDIATE` transaction only after the disk mutation succeeds,
capped at `10` revisions per normalized relative path and `64 MiB` total across
all stored revisions. Revision restore refuses existing symlinks or directories
and supports `expected_sha256` optimistic concurrency.

Privileged `chmod`, `chown`, and `set_acl` are confined to a separately configured
helper capability root, require a real leaf directory and root-owned non-writable
ancestors, and reject symlinks, non-regular files, multiple hard links, special
mode bits (`0o6000`), world-writable modes/ACLs (`0o002`), and
root/system/privileged subjects. Single-file operations (`recursive: false`) open
the target with `O_NOFOLLOW`, while `GET /api/v1/files/acl` inspects both
regular single-link files and confined directories (`O_DIRECTORY | O_NOFOLLOW`)
via `/proc/self/fd/<fd>`.

When `recursive: true` (0.14.0), `privileged-helper/src/recursive_perms.rs`
performs a step-by-step pre-flight walk starting from `policy.file_root` using
`symlink_metadata` and `O_DIRECTORY | O_NOFOLLOW` on every intermediate and leaf
directory segment (never passing multi-component paths to `O_NOFOLLOW`), bounded
to at most `2,000` entries and depth `32`. If any encountered entry is a symlink,
special file, hardlink (`nlink > 1`), or carries setuid/setgid bits, or exceeds
the entry/depth caps, the operation aborts before mutating anything. During
application, entries are re-opened step-by-step with `O_NOFOLLOW`: files receive
the requested mode/ACL (without `0o002`), directories automatically derive `+x`
for any role granted read (`(mode & 0o444) >> 2` for `chmod`; `execute: true`
when `read == true` for directory ACLs), and `setfacl` batches up to `64` open
descriptors per `/proc/self/fd/<fd>` invocation. Validated `sudo` policy
mutation remains disabled. Regular-user SSH `authorized_keys` operations reject
symlinks, option prefixes (`command=`, `from=`, etc.), and non-standard home
paths.

## Real-time and resource bounds

Metrics have one shared collector, not one per browser. WebSocket handshakes
require authentication and exact Origin, with 32 live metric streams and 16 live
journal log streams maximum. Sessions/permissions are rechecked every five seconds. Frames, queues and sends
are bounded. Backpressure may discard older metrics; current polling remains
available. Password attempts are limited to 8 requests/minute/client IP, TOTP
confirmations to 10/minute, and other API requests to 600. The key map is
bounded; proxy forwarding headers (`X-Forwarded-For`) are completely ignored
unless `trusted_proxies` is explicitly configured in `linuxpilot.toml` (wildcards
such as `0.0.0.0/0` and `::/0` are rejected at startup, and trusted peers are
walked right-to-left so spoofed left-side entries cannot rotate buckets).
Both `linuxpilot` and `linuxpilot-helper` handle `SIGTERM`/`SIGINT` gracefully
(`sd_notify` `READY=1`/`STOPPING=1`, draining in-flight helper mutations up to
15 seconds and checkpointing SQLite WAL before exit).
OS queries have concurrency, output and duration bounds. Helper messages and
request lifetimes are bounded and mutations are serialized.

Security headers include CSP, frame denial, nosniff, no-referrer, restricted
browser permissions and no-store for API responses. HTTPS mode adds HSTS and
Secure cookies. Logs and text content render as text, not raw HTML.

## Audit and secrets

Sign-ins, changes of access level, file writes and privileged intent/outcomes are
recorded in SQLite, with the Linux account name as the actor. The helper also logs
sign-ins and operations to journald, and PAM modules log as they normally do.
Passwords, tokens and file contents are excluded. The database holds session
digests and audit history and is sensitive. Backups require
the same protection. Starting in 0.11.0, each new audit row stores a
canonical SHA-256 hash (`entry_hash`) chained to the previous row's hash
(`prev_hash`, anchored across 90-day prefix retention pruning) verifiable via
`GET /api/v1/audit/verify`, and can optionally be mirrored in real time to an
append-only JSON Lines file (`audit_sink_path`, opened with `O_NOFOLLOW | O_APPEND`)
and/or local `/dev/log` syslog (`audit_syslog = true`) for remote log
forwarding. An attacker with full API/SQLite write access can still rewrite
local SQLite state, so pair the hash chain with an external sink or remote
syslog collector for tamper-resistant audit retention.

## Unresolved work

This design is not a security certification. Someone who takes over the API
process sees passwords as people type them and can use the administrative tokens
of sessions that are open at that moment, until they expire or are revoked; they
cannot run root operations without such a token. A compromised helper has its OS
capabilities. PAM and NSS modules are trusted. Password buffers, TOTP secret
material, and in-memory administrator tokens are scrubbed with volatile writes
(`linuxpilot_shared::secret`) before release, though libc/PAM internal copies
and OS swap remain outside application control. PAM one-time codes (non-TOTP),
signed updates, penetration testing and privileged disposable integration
verification remain outstanding.

## Two-factor authentication (TOTP)

- Optional per-account RFC 6238 TOTP (SHA-1, 6 digits, 30-second window with
  ±1 step clock-skew allowance) and 8 single-use `XXXX-XXXX` recovery codes
  (stored as SHA-256 digests in SQLite migration `0005_totp_2fa.sql`).
- PAM password verification always runs **before** checking or revealing whether
  2FA is enabled for an account. If PAM issued a helper administrator token and
  the second factor is missing or invalid, the token is immediately revoked via
  `HelperRequest::Revoke` before returning `401`.
- Replay protection persists `last_used_step` atomically (`last_used_step < step`),
  preventing reuse of a TOTP code within the same 30-second interval or
  earlier steps. Recovery codes are consumed atomically (`used_at IS NULL`).
- Disabling 2FA requires both the account's live Linux password (sharing the
  strict 8 attempts/minute rate-limit bucket) and a valid TOTP or recovery code.

## Docker and typed scheduled jobs

- **Docker**: The unprivileged `linuxpilot` API user is never added to the
  `docker` group. Administrators (`docker.read`) inspect containers, images,
  volumes, networks and bounded container logs (up to 32 KiB, verified by a live
  admin token) through the helper over `unix:///var/run/docker.sock`. Container
  lifecycle mutations (`start`, `stop`, `restart`, `pause`, `unpause`, and
  non-forced `rm`) are **disabled by default** (`docker_management = false` in
  `/etc/linuxpilot/helper.toml`) and require explicit host-administrator opt-in.
  Arbitrary `docker run`, `docker exec`, and forced removals are not exposed.
- **Scheduled Tasks**: LinuxPilot only creates, edits, enables, disables,
  triggers or deletes systemd units strictly prefixed with `linuxpilot-job-`.
  System timers are read-only. Every managed job runs as an existing regular
  non-root Linux account (UID 1000–65533, never `root` or `linuxpilot`) with
  `NoNewPrivileges=yes`, an empty `CapabilityBoundingSet=`, `PrivateTmp=yes`
  and `UMask=0077`. Commands must be clean absolute executable paths with
  separately quoted arguments (no shell, no `%` systemd specifier expansion),
  and `OnCalendar` expressions are verified by `systemd-analyze calendar` before
  writing unit files. Set `scheduler_management = false` in
  `/etc/linuxpilot/helper.toml` to disable job management.

## Restricted browser terminal

- Interactive browser terminal sessions (`/ws/terminal`) require administrative
  access (`terminal.access`), exact browser `Origin`, and a live helper-issued
  administrator token, and are controlled by `terminal_enabled` (default `true`)
  and `terminal_idle_seconds` (60–3600 s, default `900`) in
  `/etc/linuxpilot/helper.toml`.
- The helper allocates a native POSIX PTY and permanently drops privileges
  pre-exec (`setgroups` + `setgid` + `setuid` + `setsid` + `TIOCSCTTY`) strictly
  to the signed-in regular Linux account (UID 1000–65533, valid `/etc/shells`
  login shell, valid non-root home directory). `root` browser terminal sessions
  are disabled by default and require both `allow_root_login = true` and the
  separate `allow_root_terminal = true` opt-in in `/etc/linuxpilot/helper.toml`.
- Sessions inherit `linuxpilot-helper.service` sandboxing (`NoNewPrivileges=true`
  prevents `sudo`/setuid escalation from the browser shell, and
  `RestrictAddressFamilies=AF_UNIX AF_NETLINK` blocks outbound IP sockets unless
  overridden via a systemd drop-in).
- Concurrent sessions are capped at 4, sessions and administrative access are
  revalidated every 5 seconds, and session open/close events are audited without
  ever logging keystrokes or terminal output.

No network interface/route mutations run without a connection rollback adapter.
No root terminal or arbitrary Docker socket proxy exists.
See IMPLEMENTATION_STATUS.md for the precise feature matrix.
