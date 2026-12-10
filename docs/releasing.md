# Releases, upgrades and backups

No signed or published releases exist as a result of generating this repository.
The workflow builds native packages; release publication/signing is a maintainer
operation and remains future work.

## Release checklist

- Complete all required verification in docs/testing.md and update status.
- Run formatting/Clippy/unit/API/component/browser checks and dependency review.
- Build on the oldest supported target OS, separately for amd64 and arm64.
- Build `cargo build --release --workspace --locked`, the frontend, then
  `scripts/build-deb.sh`. Inspect metadata, dependencies, contents and ownership.
- In fresh disposable VMs verify install and sign-in, sandbox, all permitted/denied
  helper cases, upgrade, remove/purge and restoration. Test ARM64 on real hardware
  or a verified native VM. Do not infer compatibility from compilation alone.
- Review real screenshots for host identifiers and sensitive data before publishing.
- Generate checksums/signatures and publish reviewed artifacts with a feature
  matrix, distribution floor and security limitations. Never invent release links.

CI defines verification and native Ubuntu amd64/arm64 package jobs. It does not
install the package or exercise privileged operations on the runner. The absence
of those VM tests is an explicit release blocker.

## Consistent backup

For this development release, take an offline backup. Stop the API first. Under
an OS administrator account copy the entire application state directory,
configuration and root-owned helper policy to protected storage, preserving
ownership/modes. Include SQLite WAL/SHM files if present; never copy only the
main file from a running WAL database. Keep file-root data if it is outside the
state tree. Password hashes/session material make the backup sensitive.

Restore with both services stopped, matching executable/schema versions and the
same protected ownership. Review the helper policy and numeric API uid before
starting the helper. Revoke all restored sessions offline before reopening access
(e.g. execute `DELETE FROM sessions` through an administrator-reviewed SQLite
procedure). Start the API, inspect its journal and verify access through the
private listener. Automated backup/restore tooling is not implemented.

## Upgrades

Back up before upgrading. Inspect migration SQL and the new status/release notes.
Use `sudo scripts/install.sh /path/to/reviewed-new.deb`; existing TOML is a dpkg
conffile and generated helper policy is preserved. The API applies embedded
versioned migrations during startup. A migration failure prevents startup.
Running services are restarted by package hooks; inspect journal errors after
upgrade and review the helper policy's `services` list.

### Upgrading from 0.1 to 0.2

0.2 replaces application accounts with Linux account sign-in:

- Migration `0003` deletes application accounts, roles and every session. Everyone
  signs in again with a Linux account; audit history and settings are kept.
- Only members of `sudo` can turn on administrative access. Before upgrading, make
  sure the people who administered LinuxPilot have Linux accounts in `sudo`.
- The package now enables and starts `linuxpilot-helper.service`, because sign-in
  needs it, and installs `/etc/pam.d/linuxpilot`.
- `[[grants]]` in `/etc/linuxpilot/helper.toml` are ignored with a warning; the
  `services` list still applies. Remove the grants when convenient.
- `linuxpilot-authorize`, the setup token and `PUT /auth/password` are gone; the
  package removes `/var/lib/linuxpilot/setup-token`.
- Python 3 is no longer a package dependency.

Schema downgrades are not supported. To roll back, stop both services and restore
the matching pre-upgrade binary/configuration/state backup. Package operations
are never presented as a guaranteed rollback for data migrations.
