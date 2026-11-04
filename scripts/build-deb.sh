#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -f target/release/linuxpilot && -f target/release/linuxpilot-helper && -f frontend/dist/index.html ]] || { echo 'Run cargo build --release --workspace and npm run build --prefix frontend first.' >&2; exit 1; }
case "$(uname -m)" in x86_64) pilot_arch=amd64;; aarch64) pilot_arch=arm64;; *) echo 'Unsupported package architecture' >&2; exit 1;; esac
pilot_version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
pilot_stage=$(mktemp -d)
trap 'rm -rf "$pilot_stage"' EXIT
chmod 0755 "$pilot_stage"
install -d "$pilot_stage/DEBIAN" "$pilot_stage/usr/bin" "$pilot_stage/usr/sbin" "$pilot_stage/usr/libexec/linuxpilot" "$pilot_stage/usr/share/linuxpilot/web" "$pilot_stage/usr/share/doc/linuxpilot" "$pilot_stage/etc/linuxpilot" "$pilot_stage/lib/systemd/system"
install -m 0755 target/release/linuxpilot "$pilot_stage/usr/bin/"
install -m 0755 target/release/linuxpilot-helper "$pilot_stage/usr/libexec/linuxpilot/"
install -m 0755 scripts/authorize-admin.py "$pilot_stage/usr/sbin/linuxpilot-authorize"
cp -r frontend/dist/. "$pilot_stage/usr/share/linuxpilot/web/"
find "$pilot_stage/usr/share/linuxpilot/web" -type d -exec chmod 0755 {} +
find "$pilot_stage/usr/share/linuxpilot/web" -type f -exec chmod 0644 {} +
install -m 0644 packaging/linuxpilot.toml "$pilot_stage/etc/linuxpilot/"
install -m 0644 packaging/helper.toml.example "$pilot_stage/usr/share/linuxpilot/"
install -m 0644 packaging/*.service "$pilot_stage/lib/systemd/system/"
cp -r docs "$pilot_stage/usr/share/doc/linuxpilot/"
find "$pilot_stage/usr/share/doc/linuxpilot/docs" -type d -exec chmod 0755 {} +
find "$pilot_stage/usr/share/doc/linuxpilot/docs" -type f -exec chmod 0644 {} +
install -m 0644 README.md LICENSE SECURITY.md CONTRIBUTING.md IMPLEMENTATION_STATUS.md IMPLEMENTATION_PLAN.md "$pilot_stage/usr/share/doc/linuxpilot/"
for pilot_script in postinst prerm postrm; do install -m 0755 "packaging/debian/$pilot_script" "$pilot_stage/DEBIAN/$pilot_script"; done
printf '/etc/linuxpilot/linuxpilot.toml\n' > "$pilot_stage/DEBIAN/conffiles"
# Derive libc requirements from actual binaries instead of claiming compatibility
# with an older glibc than the native build uses.
command -v dpkg-shlibdeps >/dev/null || { echo 'Install dpkg-dev for dependency analysis' >&2; exit 1; }
mkdir -p "$pilot_stage/debian"
printf 'Source: linuxpilot\nSection: admin\nPriority: optional\nMaintainer: LinuxPilot contributors <linuxpilot@localhost>\n\nPackage: linuxpilot\nArchitecture: any\nDescription: Local Linux administration\n' > "$pilot_stage/debian/control"
pilot_libs=$(cd "$pilot_stage" && dpkg-shlibdeps --ignore-missing-info -O -eusr/bin/linuxpilot -eusr/libexec/linuxpilot/linuxpilot-helper | sed -n 's/^shlibs:Depends=//p')
rm -r "$pilot_stage/debian"
cat > "$pilot_stage/DEBIAN/control" <<CONTROL
Package: linuxpilot
Version: $pilot_version
Section: admin
Priority: optional
Architecture: $pilot_arch
Maintainer: LinuxPilot contributors <linuxpilot@localhost>
Depends: $pilot_libs, adduser, passwd, systemd (>= 249), iproute2, util-linux, python3 (>= 3.11)
Description: Native single-host Linux server administration
 Secure application sessions, live metrics, OS inventory and policy-gated
 administrative operations. See IMPLEMENTATION_STATUS.md for feature limits.
CONTROL
mkdir -p target/packages
dpkg-deb --root-owner-group --build "$pilot_stage" "target/packages/linuxpilot_${pilot_version}_${pilot_arch}.deb"
