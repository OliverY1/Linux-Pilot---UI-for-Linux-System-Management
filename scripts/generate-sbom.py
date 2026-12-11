#!/usr/bin/env python3
"""Generate a deterministic CycloneDX 1.5 JSON SBOM from Cargo.lock and frontend/package-lock.json."""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import tomllib
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]


def workspace_version() -> str:
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    return cargo["workspace"]["package"]["version"]


def cargo_components() -> list[dict]:
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    items = []
    for pkg in lock.get("package", []):
        name = pkg["name"]
        version = pkg["version"]
        if pkg.get("source") is None:
            continue
        purl = f"pkg:cargo/{quote(name, safe='')}@{quote(version, safe='')}"
        comp: dict = {
            "type": "library",
            "name": name,
            "version": version,
            "purl": purl,
            "bom-ref": purl,
        }
        if "checksum" in pkg:
            comp["hashes"] = [{"alg": "SHA-256", "content": pkg["checksum"]}]
        items.append(comp)
    return items


def npm_components() -> list[dict]:
    lock = json.loads((ROOT / "frontend/package-lock.json").read_text(encoding="utf-8"))
    items = []
    seen: set[tuple[str, str]] = set()
    for path, meta in sorted(lock.get("packages", {}).items()):
        if not path or not path.startswith("node_modules/"):
            continue
        version = meta.get("version")
        if not version:
            continue
        # Extract package name after last node_modules/ segment (handles scoped @org/pkg).
        raw_name = path.rsplit("node_modules/", 1)[-1]
        if (raw_name, version) in seen:
            continue
        seen.add((raw_name, version))
        if raw_name.startswith("@") and "/" in raw_name:
            scope, pkg = raw_name.split("/", 1)
            purl = f"pkg:npm/{quote(scope, safe='')}/{quote(pkg, safe='')}@{quote(version, safe='')}"
        else:
            purl = f"pkg:npm/{quote(raw_name, safe='')}@{quote(version, safe='')}"
        comp: dict = {
            "type": "library",
            "name": raw_name,
            "version": version,
            "purl": purl,
            "bom-ref": purl,
        }
        if meta.get("dev"):
            comp["scope"] = "optional"
        items.append(comp)
    return items


def build_sbom() -> dict:
    version = workspace_version()
    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    if epoch and re.fullmatch(r"\d+", epoch):
        ts = datetime.fromtimestamp(int(epoch), tz=timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    else:
        ts = datetime.now(tz=timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    components = sorted(
        cargo_components() + npm_components(),
        key=lambda c: (c["purl"], c["version"]),
    )
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "timestamp": ts,
            "component": {
                "type": "application",
                "name": "linuxpilot",
                "version": version,
                "licenses": [{"license": {"id": "MIT"}}],
                "purl": f"pkg:deb/debian/linuxpilot@{quote(version, safe='')}",
            },
        },
        "components": components,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", "-o", required=True, help="Output CycloneDX JSON path")
    args = parser.parse_args()

    sbom = build_sbom()
    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(sbom, indent=2) + "\n", encoding="utf-8")
    print(
        f"Wrote CycloneDX 1.5 SBOM to {out_path} ({len(sbom['components'])} components, version {sbom['metadata']['component']['version']})."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
