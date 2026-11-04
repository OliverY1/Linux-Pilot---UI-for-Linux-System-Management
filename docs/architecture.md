# Architecture

LinuxPilot is a native, single-machine modular monolith. A React SPA is served by
Axum. One shared sysinfo collector samples the host, publishes bounded WebSocket
updates, and persists history in SQLite. OS inventory is read from OS APIs and
fixed executable paths, never an application copy of the account database.

The API runs as the dedicated linuxpilot user. Its SQLite database contains only
application identities, sessions, role assignments, settings, metrics, and audit
metadata. OS users and application users are separate identities.

A separate root helper listens on a mode 0660 Unix socket. It checks SO_PEERCRED
against the configured API uid, then checks the application's stable actor UUID
against a root-owned policy granting specific operations. No grants are enabled
by installation. Web roles cannot alter that policy. Neither arbitrary commands
nor shell scripts cross this boundary. Typed targets are validated again in the
helper. Administrative enablement requires an OS administrator to install grants.

Filesystem access uses capability directory handles, with no ambient user paths.
Risky networking, package mutation, terminal, Docker control, and disk mutation
remain disabled until dedicated authorization and recovery implementations exist.
