#!/usr/bin/env python3
"""Write the licence notices for third-party code that ships in the .deb.

The package contains two Rust binaries and a compiled frontend. Both embed
code from other projects whose licences (MIT, Apache-2.0, BSD, ISC, ...)
require their copyright and licence text to accompany binary copies. This
script collects that text:

* Rust: crates linked into `linuxpilot` or `linuxpilot-helper` on the build
  host's target, following normal dependencies only (not dev or build
  dependencies, and not proc-macro crates, which run at compile time).
* Frontend: packages in frontend/package-lock.json that are not dev-only.

It reads licence files from the Cargo registry and frontend/node_modules, so
run it after `cargo build` and `npm ci`. It fails when a dependency has no
licence expression or uses a licence outside ALLOWED, so a new dependency
cannot ship with an unreviewed licence.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Licences reviewed as compatible with distributing LinuxPilot under MIT.
ALLOWED = {
    "0BSD",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "Unlicense",
    "Zlib",
}

LICENSE_FILE = re.compile(
    r"^(licen[cs]e|copying|notice|copyright|unlicense)([-_.].*)?$", re.IGNORECASE
)


def licence_allowed(expression: str) -> bool:
    """Evaluate an SPDX licence expression against ALLOWED.

    AND binds tighter than OR, parentheses group, and `X WITH exception` is
    one licence id. Old Cargo-style "MIT/Apache-2.0" means OR.
    """
    tokens = re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR "))
    position = 0

    def peek() -> str | None:
        return tokens[position] if position < len(tokens) else None

    def take() -> str:
        nonlocal position
        if position >= len(tokens):
            raise ValueError("unexpected end of licence expression")
        position += 1
        return tokens[position - 1]

    def term() -> bool:
        token = take()
        if token == "(":
            value = either()
            if take() != ")":
                raise ValueError("unbalanced parentheses")
            return value
        if token in {")", "AND", "OR", "WITH"}:
            raise ValueError(f"unexpected {token!r}")
        if peek() == "WITH":
            take()
            token = f"{token} WITH {take()}"
        return token in ALLOWED

    def both() -> bool:
        value = term()
        while peek() == "AND":
            take()
            value = term() and value
        return value

    def either() -> bool:
        value = both()
        while peek() == "OR":
            take()
            value = both() or value
        return value

    try:
        result = either()
        return result and position == len(tokens)
    except ValueError:
        return False


def licence_texts(directory: Path, extra: str | None = None) -> list[tuple[str, str]]:
    found: list[tuple[str, str]] = []
    names = set()
    if directory.is_dir():
        for entry in sorted(directory.iterdir()):
            if entry.is_file() and LICENSE_FILE.match(entry.name):
                names.add(entry.name)
                found.append((entry.name, entry.read_text(encoding="utf-8", errors="replace")))
    if extra:
        path = (directory / extra).resolve()
        if path.is_file() and path.name not in names:
            found.append((path.name, path.read_text(encoding="utf-8", errors="replace")))
    return found


def host_target() -> str:
    out = subprocess.run(["rustc", "-vV"], check=True, capture_output=True, text=True).stdout
    return next(line.split(":", 1)[1].strip() for line in out.splitlines() if line.startswith("host:"))


def rust_packages() -> list[dict]:
    meta = json.loads(
        subprocess.run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--locked",
                "--filter-platform",
                host_target(),
            ],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])

    def proc_macro(pkg: dict) -> bool:
        return all("proc-macro" in t["kind"] for t in pkg["targets"])

    shipped: set[str] = set()
    pending = list(members)
    while pending:
        current = pending.pop()
        for dep in nodes[current]["deps"]:
            normal = any(k["kind"] is None for k in dep["dep_kinds"])
            pkg = packages[dep["pkg"]]
            if not normal or proc_macro(pkg) or dep["pkg"] in shipped:
                continue
            shipped.add(dep["pkg"])
            pending.append(dep["pkg"])

    result = []
    for pid in shipped - members:
        pkg = packages[pid]
        directory = Path(pkg["manifest_path"]).parent
        result.append(
            {
                "ecosystem": "Rust crate",
                "name": pkg["name"],
                "version": pkg["version"],
                "license": pkg.get("license") or "",
                "homepage": pkg.get("repository") or pkg.get("homepage") or "",
                "texts": licence_texts(directory, pkg.get("license_file")),
            }
        )
    return result


def npm_packages() -> list[dict]:
    lock = json.loads((ROOT / "frontend/package-lock.json").read_text(encoding="utf-8"))
    result = []
    for path, meta in sorted(lock.get("packages", {}).items()):
        if not path.startswith("node_modules/") or meta.get("dev") or meta.get("devOptional"):
            continue
        directory = ROOT / "frontend" / path
        manifest = directory / "package.json"
        if not manifest.is_file():
            if meta.get("optional"):
                continue  # Optional platform package not installed on this host.
            sys.exit(f"{path} is missing; run `npm ci --prefix frontend` first")
        package = json.loads(manifest.read_text(encoding="utf-8"))
        licence = package.get("license") or meta.get("license") or ""
        if isinstance(licence, dict):
            licence = licence.get("type", "")
        repository = package.get("repository") or ""
        if isinstance(repository, dict):
            repository = repository.get("url", "")
        result.append(
            {
                "ecosystem": "npm package",
                "name": path.rsplit("node_modules/", 1)[-1],
                "version": package.get("version", meta.get("version", "")),
                "license": licence,
                "homepage": package.get("homepage") or repository,
                "texts": licence_texts(directory),
            }
        )
    return result


def render(packages: list[dict]) -> str:
    out = [
        "LinuxPilot third-party notices",
        "==============================",
        "",
        "LinuxPilot is distributed under the MIT licence (see copyright). The",
        "binaries and the web interface in this package include the following",
        "third-party components, each under the licence named below. Where a",
        "component offers a choice of licences, LinuxPilot uses it under any",
        "one of them that is listed. Licence texts follow each entry; a text",
        "that is identical to one printed earlier is referenced instead of",
        "repeated.",
        "",
    ]
    seen: dict[str, str] = {}
    for pkg in packages:
        title = f"{pkg['name']} {pkg['version']} ({pkg['ecosystem']})"
        out += ["-" * 78, title, f"Licence: {pkg['license']}"]
        if pkg["homepage"]:
            out.append(f"Source: {pkg['homepage']}")
        if not pkg["texts"]:
            out.append(
                "The component does not ship a licence file; its licence is the"
                " SPDX licence named above, whose standard text applies."
            )
        for name, text in pkg["texts"]:
            digest = hashlib.sha256(text.strip().encode()).hexdigest()
            if digest in seen:
                out.append(f"{name}: identical to the text printed for {seen[digest]}.")
                continue
            seen[digest] = f"{title}, {name}"
            out += ["", f"{name}:", "", text.rstrip(), ""]
        out.append("")
    return "\n".join(out).rstrip() + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()

    packages = sorted(
        rust_packages() + npm_packages(),
        key=lambda p: (p["ecosystem"], p["name"].lower(), p["version"]),
    )
    problems = [
        f"{p['name']} {p['version']} ({p['ecosystem']}): "
        + (f"licence '{p['license']}' is not in ALLOWED" if p["license"] else "no licence expression")
        for p in packages
        if not p["license"] or not licence_allowed(p["license"])
    ]
    if problems:
        print("Unreviewed third-party licences:", *problems, sep="\n  ", file=sys.stderr)
        return 1
    args.output.write_text(render(packages), encoding="utf-8")
    rust = sum(p["ecosystem"] == "Rust crate" for p in packages)
    print(f"Wrote {args.output}: {rust} Rust crates, {len(packages) - rust} npm packages.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
