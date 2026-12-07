# Security model and current limits

## Trust boundaries

The browser is untrusted. Every API handler obtains a live application session
and checks its granular permission. Mutations additionally require the exact
configured Origin and the session's unpredictable CSRF token. Session secrets
are random 256-bit values; only SHA-256 digests are stored. Passwords use Argon2id
and blocking CPU work is moved out of async tasks. Unknown usernames perform a
dummy password verification. There are no default credentials.

Initial setup additionally requires a private, random local token. A database
conditional insertion permits only the first account to bootstrap. The token
file is removed after success. Sessions are fixed at 12 hours, can be revoked,
and are rejected when their account is disabled. Account role changes and password
changes revoke prior sessions; password updates require verifying the current
password. The UI cannot self-change roles; the last active administrator is protected.
Current roles are predefined rather than editable.

The API process is unprivileged and has an empty systemd capability bounding set.
The helper is a distinct privileged process. The API checks that the socket peer
is root before sending any request, including password reset data. The helper
checks kernel SO_PEERCRED against its configured API uid, then independently
looks up the supplied stable application actor UUID in a root-owned policy. The
policy and every parent directory must have safe ownership/modes. The socket
is root-owned with a dedicated service group and mode 0660.

The local `linuxpilot-authorize` CLI requires an OS root identity, reads account
metadata under the service uid, selects only an enabled application administrator
and writes root-owned UUID grants atomically. It validates policy ownership,
ancestors, managed roots and service names; it grants only existing typed
operations. There is no web endpoint for calling this tool. Revocation can target
an account that has since been disabled or demoted. Authentication/setup and
account passwords remain independent from this local OS authorization.

Application RBAC cannot create helper grants. Installation has an empty grant
set and does not enable the helper service. A permitted service operation also
requires the unit to be explicitly allowed by root. Both layers validate typed
arguments. Commands use fixed absolute executable paths and argument arrays,
with no shell. Passwords enter chpasswd through stdin, never argv or audit data.

Regular-account operations protect uid/gid ranges, service identities and known
privileged memberships/groups. This is a Debian-local heuristic, not a complete
sudo/NSS/LDAP privilege analysis. Arbitrary sudo policies, alternate NSS sources,
custom privileged groups and local administrator conventions require review.
Group membership changes can grant access to files owned by a regular group;
OS grants must be reviewed with that effect in mind.

Process signals pin identity with pidfd and verify the collector start time.
Root/system/API processes are excluded. Delivery is performed by a child that
drops to the target uid, so the kernel rechecks signal permission if the process
changes credentials after validation. pidfd availability is required.

## File access

All browser paths are relative to one configured directory capability. Absolute
paths, parent traversal, escaped symlinks and special-file text reads are rejected.
Regular text reads and uploads are capped at 1 MiB (downloads and copies up to 4 MiB).
Writes create a private new inode in a resolved parent, sync it, rename within the
same directory handle, and sync the directory. Replacing a symlink replaces the link,
not its target. Text saves support SHA-256 optimistic concurrency (`expected_sha256`
and `create_only`), and moves/copies refuse to overwrite existing destinations.
Deletes remove only files, symlinks, or empty directories. Managed roots must never
include application state or executables.

Privileged `chmod`, `chown`, and `set_acl` are confined to a separately configured
helper capability root, require a real leaf directory and root-owned non-writable
ancestors, use an opened file descriptor (`O_NOFOLLOW`) and reject symlinks,
non-regular files, multiple hard links, special mode bits, world-writable modes/ACLs,
and root/system/privileged subjects. `setfacl` and `getfacl` execute against the
pinned `/proc/self/fd/<fd>` descriptor. Recursive changes and sudo mutation remain
disabled. Regular-user SSH `authorized_keys` operations reject symlinks, option
prefixes (`command=`, `from=`, etc.), and non-standard home paths.

## Real-time and resource bounds

Metrics have one shared collector, not one per browser. WebSocket handshakes
require authentication and exact Origin, with 32 live metric streams and 16 live
journal log streams maximum. Sessions/permissions are rechecked every five seconds. Frames, queues and sends
are bounded. Backpressure may discard older metrics; current polling remains
available. Login/setup are limited to 8 requests/minute/direct peer, other API
requests to 600. The key map is bounded; proxy client-IP headers are not trusted.
OS queries have concurrency, output and duration bounds. Helper messages and
request lifetimes are bounded and mutations are serialized.

Security headers include CSP, frame denial, nosniff, no-referrer, restricted
browser permissions and no-store for API responses. HTTPS mode adds HSTS and
Secure cookies. Logs and text content render as text, not raw HTML.

## Audit and secrets

Authentication, application administration, file writes and privileged intent/
outcomes are recorded in SQLite. Helper outcomes also go to journald. Passwords,
session/setup tokens and file contents are excluded. The database contains
password hashes and active-session material and is sensitive. Backups require
the same protection. SQLite audit is not append-only or tamper-proof; a separate
remote/append-only audit sink is future work.

## Unresolved work

This design is not a security certification. Full API compromise can impersonate
application actors to the helper and exercise their installed grants; the policy
limits available operations but does not establish end-user presence or reauth.
A compromised helper has its OS capabilities. PAM/NSS tools/plugins are trusted.
Secrets are not guaranteed zeroized. Password recovery/MFA/re-authentication,
custom role editing, signed updates, penetration testing and privileged disposable
integration verification remain outstanding.

No network/firewall/SSH mutations run without recovery adapters. No root terminal,
scheduler command execution, package mutations or Docker socket proxy exists.
See IMPLEMENTATION_STATUS.md for the precise feature matrix.
