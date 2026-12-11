#!/usr/bin/env bash
set -euo pipefail

# Build a static Debian/Ubuntu APT repository from one or more .deb packages.
# Usage:
#   scripts/build-apt-repo.sh --out DIR [--suite stable] [--gpg-key KEY_ID] pkg1.deb [pkg2.deb ...]
#
# Uses dpkg-deb and Python 3 stdlib only (no apt-utils required). If --gpg-key
# is supplied (or GPG_KEY_ID is set), signs dists/<suite>/InRelease and
# dists/<suite>/Release.gpg and exports linuxpilot-archive-keyring.asc.

OUT_DIR=""
SUITE="stable"
GPG_KEY="${GPG_KEY_ID:-}"
DEBS=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out) OUT_DIR="$2"; shift 2 ;;
        --suite) SUITE="$2"; shift 2 ;;
        --gpg-key) GPG_KEY="$2"; shift 2 ;;
        -h|--help)
            echo "Usage: $0 --out DIR [--suite stable] [--gpg-key KEY_ID] pkg1.deb [pkg2.deb ...]"
            exit 0
            ;;
        *.deb) DEBS+=("$1"); shift ;;
        *) echo "Unknown argument: $1" >&2; exit 2 ;;
    esac
done

[[ -n "$OUT_DIR" && ${#DEBS[@]} -gt 0 ]] || {
    echo "Usage: $0 --out DIR [--suite stable] [--gpg-key KEY_ID] pkg1.deb [pkg2.deb ...]" >&2
    exit 2
}

mkdir -p "$OUT_DIR/pool/main/l/linuxpilot"
for deb in "${DEBS[@]}"; do
    [[ -f "$deb" ]] || { echo "Missing package: $deb" >&2; exit 1; }
    cp -f "$deb" "$OUT_DIR/pool/main/l/linuxpilot/"
done

python3 - "$OUT_DIR" "$SUITE" <<'PY'
from datetime import datetime, timezone
import gzip
import hashlib
import os
from pathlib import Path
import subprocess
import sys

out_dir = Path(sys.argv[1]).resolve()
suite = sys.argv[2]
pool_dir = out_dir / "pool/main/l/linuxpilot"
debs = sorted(pool_dir.glob("*.deb"))
assert debs, "No .deb packages found in pool"

arches: dict[str, list[str]] = {}
for deb in debs:
    control = subprocess.check_output(["dpkg-deb", "-f", str(deb)], text=True).strip()
    arch = subprocess.check_output(["dpkg-deb", "-f", str(deb), "Architecture"], text=True).strip()
    raw = deb.read_bytes()
    rel_path = deb.relative_to(out_dir).as_posix()
    entry = "\n".join([
        control,
        f"Filename: {rel_path}",
        f"Size: {len(raw)}",
        f"MD5sum: {hashlib.md5(raw).hexdigest()}",
        f"SHA1: {hashlib.sha1(raw).hexdigest()}",
        f"SHA256: {hashlib.sha256(raw).hexdigest()}",
        "",
    ])
    arches.setdefault(arch, []).append(entry)

dist_root = out_dir / "dists" / suite
dist_root.mkdir(parents=True, exist_ok=True)
index_files: list[Path] = []
for arch, entries in sorted(arches.items()):
    bin_dir = dist_root / "main" / f"binary-{arch}"
    bin_dir.mkdir(parents=True, exist_ok=True)
    pkg_text = "\n".join(entries).encode("utf-8")
    pkg_file = bin_dir / "Packages"
    pkg_file.write_bytes(pkg_text)
    pkg_gz = bin_dir / "Packages.gz"
    with gzip.GzipFile(filename="", mode="wb", fileobj=pkg_gz.open("wb"), mtime=0) as gz:
        gz.write(pkg_text)
    index_files.extend([pkg_file, pkg_gz])

epoch = os.environ.get("SOURCE_DATE_EPOCH")
dt = (
    datetime.fromtimestamp(int(epoch), tz=timezone.utc)
    if epoch and epoch.isdigit()
    else datetime.now(tz=timezone.utc)
)
date_str = dt.strftime("%a, %d %b %Y %H:%M:%S UTC")

lines = [
    "Origin: LinuxPilot",
    "Label: LinuxPilot",
    f"Suite: {suite}",
    f"Codename: {suite}",
    f"Date: {date_str}",
    f"Architectures: {' '.join(sorted(arches.keys()))}",
    "Components: main",
    "Description: LinuxPilot official APT package repository",
    "SHA256:",
]
for idx in sorted(index_files):
    raw = idx.read_bytes()
    rel = idx.relative_to(dist_root).as_posix()
    lines.append(f" {hashlib.sha256(raw).hexdigest()} {len(raw):>16} {rel}")

(dist_root / "Release").write_text("\n".join(lines) + "\n", encoding="utf-8")
print(f"Generated APT metadata in {dist_root} for architectures: {', '.join(sorted(arches.keys()))}")
PY

if [[ -n "$GPG_KEY" ]]; then
    command -v gpg >/dev/null || { echo "gpg is required when --gpg-key is set" >&2; exit 1; }
    gpg --batch --yes --pinentry-mode loopback --local-user "$GPG_KEY" \
        --armor --detach-sign --output "$OUT_DIR/dists/$SUITE/Release.gpg" \
        "$OUT_DIR/dists/$SUITE/Release"
    gpg --batch --yes --pinentry-mode loopback --local-user "$GPG_KEY" \
        --clearsign --output "$OUT_DIR/dists/$SUITE/InRelease" \
        "$OUT_DIR/dists/$SUITE/Release"
    gpg --batch --yes --armor --export "$GPG_KEY" > "$OUT_DIR/linuxpilot-archive-keyring.asc"
    echo "Signed APT Release metadata with GPG key $GPG_KEY."
fi
