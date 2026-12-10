# Developer setup

Prerequisites: Debian or Ubuntu, current stable Rust with rustfmt/Clippy, Node 24,
npm, build-essential, pkg-config and `libpam0g-dev`; dpkg-dev for packaging. Use an
unprivileged account. SQLite is linked through SQLx; migrations are embedded at
compile time.

```sh
sudo apt install build-essential pkg-config libpam0g-dev
npm ci --prefix frontend
npm run build --prefix frontend
cargo build --workspace
```

Sign-in is checked by the privileged helper, so a development server needs it
running as root next to the API, which runs as you. Run this once per boot; it
uses its own socket and file root and leaves an installed LinuxPilot alone:

```sh
sudo install -m 0644 packaging/pam/linuxpilot /etc/pam.d/linuxpilot
sudo install -d -o root -g root -m 0755 /srv/linuxpilot-dev
sudo install -d -o "$USER" -g "$(id -gn)" -m 0700 /srv/linuxpilot-dev/files
sudo install -d -m 0755 /run/linuxpilot-dev
printf 'api_uid = %s\nfile_root = "/srv/linuxpilot-dev/files"\nsocket = "/run/linuxpilot-dev/helper.sock"\n' "$(id -u)" \
  | sudo install -m 0600 -o root -g root /dev/stdin /run/linuxpilot-dev/helper.toml
sudo target/debug/linuxpilot-helper /run/linuxpilot-dev/helper.toml
```

In another terminal, create `var/dev.toml`:

```toml
file_root = "/srv/linuxpilot-dev/files"
helper_socket = "/run/linuxpilot-dev/helper.sock"
```

Then run `cargo run --bin linuxpilot -- --config var/dev.toml`, visit
http://127.0.0.1:8080 and sign in with your own Linux account. If you are in
`sudo`, you can turn on administrative access; anything you do then really
happens on this machine, so use a VM or a disposable account for user and group
changes. Never run the API itself as root; it refuses to start.

## Hot reload

Create a private development TOML file with:

```toml
bind = "127.0.0.1:8080"
public_origin = "http://127.0.0.1:5173"
data_dir = "var"
file_root = "/srv/linuxpilot-dev/files"
web_dir = "frontend/dist"
helper_socket = "/run/linuxpilot-dev/helper.sock"
```

Run `cargo run --bin linuxpilot -- --config var/dev.toml` and
`npm run dev --prefix frontend`. Vite proxies `/api` including WebSockets. Visit
http://127.0.0.1:5173 (use that exact origin). Do not open Vite on all interfaces.
Use the production origin again when serving the compiled frontend directly.

## Layout

- `backend`: sessions, REST API, collector, inventory and confined files.
- `privileged-helper`: PAM sign-in, administrative sessions, NSS lookups and typed
  mutation adapters.
- `shared`: helper protocol, validation and permission mapping.
- `frontend`: typed API client, application shell and connected feature views.
- `packaging`, `scripts`, `.github`: native service/deb/release tooling.
- `backend/tests`, `frontend/src/**/*.test.*`, `frontend/e2e`: automated checks.

Never use mock values outside test adapters. If a platform lacks an adapter,
return a clear unavailable state and document it. Contracts are currently
hand-maintained Rust/TypeScript; code generation is future work.

Migrations are embedded by `backend/build.rs` through SQLx’s public
MigrationSource API. Add immutable `VERSION_DESCRIPTION.sql` files; duplicate
versions fail the build. Keep previous migrations unchanged. This avoids pulling
SQLx procedural macros and unused drivers into compiled binaries. See
[dependency review](dependency-review.md) for the lockfile audit policy.
