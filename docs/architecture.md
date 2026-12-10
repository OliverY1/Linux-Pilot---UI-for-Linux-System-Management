# Architecture

LinuxPilot is a native, single-machine modular monolith. A React SPA is served by
Axum. One shared sysinfo collector samples the host, publishes bounded WebSocket
updates, and persists history in SQLite. OS inventory is read from OS APIs and
fixed executable paths, never an application copy of the account database.

The API runs as the dedicated linuxpilot user. Its SQLite database contains only
sessions, settings, metrics, operation jobs and audit metadata. There are no
application accounts: people sign in with their Linux accounts, as with cockpit.

```mermaid
sequenceDiagram
  participant B as Browser
  participant A as API (linuxpilot)
  participant H as Helper (root)
  B->>A: POST /auth/login (name, password)
  A->>H: Authenticate
  H->>H: NSS checks, PAM in a child process
  H-->>A: identity (+ admin token if requested and in sudo)
  A-->>B: session cookie, limited or administrative access
  B->>A: POST /operations (CSRF)
  A->>H: Operate (admin token, typed operation)
  H->>H: token live? still in sudo? operation allowed?
  H-->>A: result
```

A separate root helper listens on a mode 0660 Unix socket. It checks SO_PEERCRED
against the configured API uid and refuses every other peer. It checks passwords
through PAM, issues administrative tokens to members of `admin_groups` (`sudo`) and
keeps them in memory. Every root operation carries such a token; the helper
checks that it is live and that its account is still an administrator before it
validates the typed target again and runs a fixed command. Neither arbitrary
commands nor shell scripts cross this boundary. Its root-owned policy names the
API uid, managed file root, controllable services and administrator groups.

Package transactions take a different route, because maintainer scripts need an
ordinary root environment and a transaction may restart LinuxPilot itself:

```mermaid
sequenceDiagram
  participant B as Browser
  participant A as API
  participant H as Helper
  participant S as systemd
  B->>A: POST /packages/preview
  A-->>B: apt-get -s plan (installs, removals, protected)
  B->>A: POST /operations/async (packages, allow_removals)
  A->>H: Operate (admin token, packages)
  H->>H: plan again, refuse protected or unapproved removals
  H->>S: systemd-run linuxpilot-apt-<id> apt-get …
  H-->>A: transaction id
  loop every 2 seconds until it ends, also after an API restart
    A->>H: PackageTransaction (id)
    H->>S: systemctl show, journalctl
    H-->>A: state, output
  end
  A->>H: PackageTransaction (id, release)
  B->>A: GET /jobs/{id}
```

Filesystem access uses capability directory handles, with no ambient user paths.
Risky networking, terminal, Docker control, and disk mutation remain disabled
until dedicated authorization and recovery implementations exist.
