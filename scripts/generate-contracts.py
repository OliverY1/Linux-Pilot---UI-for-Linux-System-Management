#!/usr/bin/env python3
"""Generate and verify OpenAPI 3.1.0 JSON and TypeScript API contract types.

Reads the canonical OpenAPI document emitted by `linuxpilot --print-openapi`
(or an existing `docs/openapi.json` when `--skip-cargo` is specified), writes
`docs/openapi.json`, and generates `frontend/src/types/generated.ts`.

Run with `--check` in CI or `tests/test_contracts.py` to fail on any drift.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
OPENAPI_PATH = ROOT / "docs/openapi.json"
TS_GENERATED_PATH = ROOT / "frontend/src/types/generated.ts"

# Schemas rendered into frontend/src/types/generated.ts in stable order.
EXPORTED_SCHEMAS = [
    "HealthzResponse",
    "AuthStatus",
    "Auth",
    "AuditSinkStatus",
    "AuditVerification",
    "Settings",
    "OperationJob",
    "AclSubjectType",
    "AclEntry",
    "ServiceAction",
    "ProcessSignal",
    "PackageAction",
    "UnattendedOriginsMode",
    "UnattendedUpgradesConfig",
    "PackageHoldsResponse",
    "UnattendedUpgradesStatus",
    "StorageMountAction",
    "FirewallRuleAction",
    "FirewallDirection",
    "FirewallProtocol",
    "FirewallDefaultPolicy",
    "FirewallLogging",
    "FirewallChange",
    "PermitRootLogin",
    "SshConfigUpdate",
    "RollbackDomain",
    "PendingRollback",
    "PersistentNetworkBackend",
    "NetworkProfileSpec",
    "ManagedNetworkProfile",
    "NetworkProfilesResponse",
    "NetworkProfilePreview",
    "NetworkChange",
    "DockerAction",
    "SchedulerJobAction",
    "ScheduledJobSpec",
    "FileRevisionMeta",
    "FileRevisionDetail",
    "FileRevisionsResponse",
    "TerminalStatus",
    "Operation",
]


def load_openapi_from_cargo() -> dict[str, Any]:
    out = subprocess.check_output(
        ["cargo", "run", "-q", "-p", "linuxpilot", "--", "--print-openapi"],
        cwd=ROOT,
        text=True,
    )
    return json.loads(out)


def ts_literal(val: Any) -> str:
    if isinstance(val, str):
        return json.dumps(val)
    if isinstance(val, bool):
        return "true" if val else "false"
    if val is None:
        return "null"
    return str(val)


def schema_to_ts(schema: dict[str, Any], indent: int = 0) -> str:
    if "$ref" in schema:
        ref = schema["$ref"]
        assert ref.startswith("#/components/schemas/"), f"Unsupported $ref: {ref}"
        return ref.rsplit("/", 1)[-1]
    if "const" in schema:
        return ts_literal(schema["const"])
    if "enum" in schema:
        return " | ".join(ts_literal(v) for v in schema["enum"])
    if "oneOf" in schema:
        parts = [schema_to_ts(sub, indent) for sub in schema["oneOf"]]
        return " | ".join(parts)
    typ = schema.get("type")
    if isinstance(typ, list):
        mapped = []
        for t in typ:
            if t == "null":
                mapped.append("null")
            elif t == "array":
                items = schema.get("items", {})
                item_ts = schema_to_ts(items, indent)
                mapped.append(f"({item_ts})[]" if " | " in item_ts else f"{item_ts}[]")
            else:
                mapped.append(primitive_to_ts(t))
        return " | ".join(mapped)
    if typ == "array":
        items = schema.get("items", {})
        item_ts = schema_to_ts(items, indent)
        return f"({item_ts})[]" if " | " in item_ts else f"{item_ts}[]"
    if typ == "object":
        props = schema.get("properties", {})
        if not props:
            return "Record<string, unknown>"
        required = set(schema.get("required", []))
        pad = " " * (indent + 2)
        end_pad = " " * indent
        lines = ["{"]
        for key, prop_schema in props.items():
            opt = "" if key in required else "?"
            prop_ts = schema_to_ts(prop_schema, indent + 2)
            key_str = key if key.isidentifier() else json.dumps(key)
            lines.append(f"{pad}{key_str}{opt}: {prop_ts};")
        lines.append(f"{end_pad}}}")
        return "\n".join(lines)
    if isinstance(typ, str):
        return primitive_to_ts(typ)
    return "unknown"


def primitive_to_ts(t: str) -> str:
    return {
        "string": "string",
        "integer": "number",
        "number": "number",
        "boolean": "boolean",
        "null": "null",
        "object": "Record<string, unknown>",
    }[t]


def render_object_inline(schema: dict[str, Any]) -> str:
    props = schema.get("properties", {})
    if not props:
        return "Record<string, unknown>"
    required = set(schema.get("required", []))
    parts = []
    for key, prop_schema in props.items():
        opt = "" if key in required else "?"
        prop_ts = schema_to_ts(prop_schema, indent=0)
        key_str = key if key.isidentifier() else json.dumps(key)
        parts.append(f"{key_str}{opt}: {prop_ts}")
    return "{ " + "; ".join(parts) + " }"


def render_union_type(name: str, raw_members: list[dict[str, Any] | str]) -> str:
    rendered_members: list[str] = []
    for m in raw_members:
        if isinstance(m, str):
            rendered_members.append(m)
        else:
            inline = render_object_inline(m)
            if len(f"  | {inline}") <= 80 and "\n" not in inline:
                rendered_members.append(inline)
            else:
                rendered_members.append(schema_to_ts(m, indent=2))
    joined = " | ".join(rendered_members)
    inline_all = f"export type {name} = {joined};"
    if len(inline_all) <= 80 and "\n" not in inline_all:
        return inline_all
    if all(isinstance(m, str) for m in raw_members) and len(f"  {joined};") <= 80:
        return f"export type {name} =\n  {joined};"
    lines = [f"export type {name} ="]
    for m in rendered_members:
        if "\n" in m:
            mlines = m.splitlines()
            lines.append(f"  | {mlines[0]}")
            for sub in mlines[1:]:
                lines.append(f"  {sub}")
        else:
            lines.append(f"  | {m}")
    lines[-1] += ";"
    return "\n".join(lines)


def render_schema_decl(name: str, schema: dict[str, Any]) -> str:
    if "oneOf" in schema:
        return render_union_type(name, schema["oneOf"])
    if "enum" in schema:
        members = [ts_literal(v) for v in schema["enum"]]
        return render_union_type(name, members)
    if schema.get("type") == "object" and schema.get("properties"):
        required = set(schema.get("required", []))
        lines = [f"export interface {name} {{"]
        for key, prop_schema in schema["properties"].items():
            opt = "" if key in required else "?"
            prop_ts = schema_to_ts(prop_schema, indent=2)
            key_str = key if key.isidentifier() else json.dumps(key)
            lines.append(f"  {key_str}{opt}: {prop_ts};")
        lines.append("}")
        return "\n".join(lines)
    return f"export type {name} = {schema_to_ts(schema)};"


def generate_ts(doc: dict[str, Any]) -> str:
    schemas = doc.get("components", {}).get("schemas", {})
    version = doc.get("info", {}).get("version", "unknown")
    out = [
        "/* eslint-disable */",
        f"// AUTO-GENERATED from docs/openapi.json (LinuxPilot API {version}).",
        "// Do not edit by hand; run `python3 scripts/generate-contracts.py`.",
        "",
    ]
    for name in EXPORTED_SCHEMAS:
        if name not in schemas:
            raise KeyError(f"Expected schema {name!r} missing from OpenAPI components.schemas")
        out.append(render_schema_decl(name, schemas[name]))
    return "\n".join(out) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify docs/openapi.json and frontend/src/types/generated.ts are up to date.",
    )
    parser.add_argument(
        "--skip-cargo",
        action="store_true",
        help="Read existing docs/openapi.json instead of running `cargo run`.",
    )
    args = parser.parse_args()

    if args.skip_cargo:
        doc = json.loads(OPENAPI_PATH.read_text(encoding="utf-8"))
    else:
        doc = load_openapi_from_cargo()

    expected_openapi = json.dumps(doc, indent=2) + "\n"
    expected_ts = generate_ts(doc)

    if args.check:
        errors: list[str] = []
        if not OPENAPI_PATH.is_file():
            errors.append(f"Missing {OPENAPI_PATH.relative_to(ROOT)}")
        elif not args.skip_cargo and OPENAPI_PATH.read_text(encoding="utf-8") != expected_openapi:
            errors.append(
                f"{OPENAPI_PATH.relative_to(ROOT)} is out of sync with `linuxpilot --print-openapi`; run `python3 scripts/generate-contracts.py`."
            )
        if not TS_GENERATED_PATH.is_file():
            errors.append(f"Missing {TS_GENERATED_PATH.relative_to(ROOT)}")
        elif TS_GENERATED_PATH.read_text(encoding="utf-8") != expected_ts:
            errors.append(
                f"{TS_GENERATED_PATH.relative_to(ROOT)} is out of sync with docs/openapi.json; run `python3 scripts/generate-contracts.py`."
            )
        if errors:
            for err in errors:
                print(f"ERROR: {err}", file=sys.stderr)
            return 1
        print(
            f"Contracts in sync (OpenAPI {doc['info']['version']}, {len(doc['paths'])} paths, {len(EXPORTED_SCHEMAS)} TS schemas)."
        )
        return 0

    if not args.skip_cargo:
        OPENAPI_PATH.write_text(expected_openapi, encoding="utf-8")
    TS_GENERATED_PATH.write_text(expected_ts, encoding="utf-8")
    print(
        f"Generated {OPENAPI_PATH.relative_to(ROOT)} and {TS_GENERATED_PATH.relative_to(ROOT)} (API {doc['info']['version']})."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
