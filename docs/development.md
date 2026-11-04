# Developer setup

Prerequisites: Linux, current stable Rust with rustfmt/Clippy, Node 24, npm,
build-essential, pkg-config; dpkg-dev for packaging. Use an unprivileged account.
SQLite is linked through SQLx; migrations are embedded at compile time.

```sh
npm ci --prefix frontend
npm run build --prefix frontend
cargo run --bin linuxpilot
```

Visit http://127.0.0.1:8080 and read the token from `var/setup-token`. The helper
is not required for read-only development or managed file editing. No sudo is
needed. Do not run the API with a privileged account.

## Hot reload

Create a private development TOML file with:

```toml
bind = "127.0.0.1:8080"
public_origin = "http://127.0.0.1:5173"
data_dir = "var"
file_root = "var/files"
web_dir = "frontend/dist"
```

Run `cargo run --bin linuxpilot -- --config var/dev.toml` and
`npm run dev --prefix frontend`. Vite proxies `/api` including WebSockets. Visit
http://127.0.0.1:5173 (use that exact origin). Do not open Vite on all interfaces.
Use the production origin again when serving the compiled frontend directly.

## Layout

- `backend`: authentication, REST API, collector, inventory and confined files.
- `privileged-helper`: independent OS authorization and typed mutation adapters.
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
