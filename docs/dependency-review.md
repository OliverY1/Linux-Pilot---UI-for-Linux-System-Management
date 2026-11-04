# Dependency review (2026-11-04)

`npm audit` reported vulnerable development-test dependencies in the initial
Vitest 3 tree. Upgrading to Vitest 5.1.0 removed those findings; all component tests
and the strict production build passed after that upgrade. Full npm audit now
reports zero known vulnerabilities at the time of this check.

RustSec reported unmaintained zvariant/zbus_names crates in the original zbus 5
tree. The code now uses zbus 6.2.1, its integrated wire types and only required
client/Tokio features. No unmaintained-crate warnings remain in this tree.

A raw `cargo audit` still flags **RUSTSEC-2023-0071** in `rsa 0.9.10`, pulled into
Cargo.lock by SQLx's unused optional MySQL driver. `cargo tree --locked --target
all -i rsa` and the corresponding `sqlx-mysql` command show no active dependency.
This application uses only SQLite. RSA/MySQL is not built or linked into its
binaries. Disabling SQLx default/macros features reduces the compiled dependency
surface but Cargo's lock resolution still records the optional driver.

The explicit CI policy in `scripts/check-dependencies.sh` first asserts that both
rsa and sqlx-mysql are absent from the entire active workspace tree across target
platforms, including test dependencies. Only then does it exclude this one
unreachable advisory from `cargo audit`. If either package becomes active, the
guard fails before the exclusion can be applied. All other advisories and
unmaintained dependencies remain visible. This is not an upstream RSA fix or a
claim that the unfiltered lockfile audit is clean. Review this exception whenever
SQLx or enabled features change.

Primary references: [RustSec RSA advisory](https://rustsec.org/advisories/RUSTSEC-2023-0071.html),
[zbus 6 documentation](https://docs.rs/zbus/6.2.1/zbus/),
[Vitest migration guide](https://vitest.dev/guide/migration/).

Audit results describe the databases at run time, not a guarantee against future
advisories. Dependency scanning does not replace an application security review.
