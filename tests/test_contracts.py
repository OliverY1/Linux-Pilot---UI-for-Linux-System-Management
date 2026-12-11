"""Contract parity checks between the Rust backend, helper protocol, OpenAPI, TypeScript types and docs."""
import json
from pathlib import Path
import re
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]


def camel_to_snake(name: str) -> str:
    return re.sub(r'(?<!^)(?=[A-Z])', '_', name).lower()


class ContractParityTests(unittest.TestCase):
    def test_operation_variants_match_typescript_union(self):
        shared_rs = (ROOT / 'shared/src/lib.rs').read_text(encoding='utf-8')
        enum_match = re.search(r'pub enum Operation \{(.*?)\n\}', shared_rs, re.DOTALL)
        self.assertIsNotNone(enum_match)
        rust_ops = {
            camel_to_snake(m.group(1))
            for m in re.finditer(r'^\s{4}([A-Z][A-Za-z0-9]+)\s*\{', enum_match.group(1), re.MULTILINE)
        }

        ts_api = (ROOT / 'frontend/src/types/api.ts').read_text(encoding='utf-8')
        self.assertIn('export * from "./generated";', ts_api)

        ts_gen = (ROOT / 'frontend/src/types/generated.ts').read_text(encoding='utf-8')
        ts_match = re.search(r'export type Operation =([\s\S]*?)(?:\nexport |\Z)', ts_gen)
        self.assertIsNotNone(ts_match)
        ts_ops = set(re.findall(r'operation:\s*"([a-z0-9_]+)"', ts_match.group(1)))

        self.assertEqual(rust_ops, ts_ops)

        openapi_rs = (ROOT / 'backend/src/modules/openapi.rs').read_text(encoding='utf-8')
        op_list_match = re.search(r'let operation_names = \[(.*?)\];', openapi_rs, re.DOTALL)
        self.assertIsNotNone(op_list_match)
        openapi_ops = set(re.findall(r'"([a-z0-9_]+)"', op_list_match.group(1)))
        self.assertEqual(rust_ops, openapi_ops)

        openapi_json = json.loads((ROOT / 'docs/openapi.json').read_text(encoding='utf-8'))
        json_ops = set(
            openapi_json['components']['schemas']['Operation']['properties']['operation']['enum']
        )
        self.assertEqual(rust_ops, json_ops)

    @staticmethod
    def _permission_list(source: str, name: str) -> set:
        block = re.search(name + r': &\[&str\] = &\[(.*?)\];', source, re.DOTALL)
        assert block, name
        return set(re.findall(r'"([a-z_]+\.[a-z_]+)"', block.group(1)))

    def test_permissions_split_cleanly_between_limited_and_administrative_access(self):
        auth_rs = (ROOT / 'backend/src/auth/mod.rs').read_text(encoding='utf-8')
        limited = self._permission_list(auth_rs, 'LIMITED_PERMISSIONS')
        administrative = self._permission_list(auth_rs, 'ADMINISTRATIVE_PERMISSIONS')
        self.assertEqual(limited & administrative, set())
        self.assertTrue(all(p.endswith('.read') for p in limited))

        # Every root operation needs administrative access, never limited access.
        shared_rs = (ROOT / 'shared/src/lib.rs').read_text(encoding='utf-8')
        perm_fn = re.search(r'pub fn permission\(&self\).*?\{(.*?)\n    \}', shared_rs, re.DOTALL)
        self.assertIsNotNone(perm_fn)
        helper_perms = set(re.findall(r'"([a-z_]+\.[a-z_]+)"', perm_fn.group(1)))
        self.assertTrue(helper_perms)
        self.assertEqual(helper_perms - administrative, set())

        # Every permission a handler checks belongs to one of the two levels.
        required = set()
        for path in (ROOT / 'backend/src').rglob('*.rs'):
            required |= set(re.findall(r'require\("([a-z_]+\.[a-z_]+)"\)', path.read_text(encoding='utf-8')))
        self.assertTrue(required)
        self.assertEqual(required - limited - administrative, set())

    def test_every_api_route_is_documented(self):
        app_rs = (ROOT / 'backend/src/app.rs').read_text(encoding='utf-8')
        routes = set(re.findall(r'\.route\(\s*"(/[^"]+)"', app_rs))
        docs_api = (ROOT / 'docs/api.md').read_text(encoding='utf-8')
        missing = [r for r in sorted(routes) if r not in docs_api]
        self.assertEqual(missing, [], f'Undocumented routes in docs/api.md: {missing}')

        openapi_rs = (ROOT / 'backend/src/modules/openapi.rs').read_text(encoding='utf-8')
        missing_openapi = [r for r in sorted(routes) if f'"{r}"' not in openapi_rs]
        self.assertEqual(
            missing_openapi,
            [],
            f'Missing routes in backend/src/modules/openapi.rs: {missing_openapi}',
        )

        openapi_json = json.loads((ROOT / 'docs/openapi.json').read_text(encoding='utf-8'))
        missing_json = [r for r in sorted(routes) if r not in openapi_json['paths']]
        self.assertEqual(
            missing_json,
            [],
            f'Missing routes in docs/openapi.json: {missing_json}',
        )

    def test_generated_contracts_are_in_sync_and_match_workspace_version(self):
        cargo_toml = (ROOT / 'Cargo.toml').read_text(encoding='utf-8')
        version_match = re.search(r'^version = "([^"]+)"', cargo_toml, re.MULTILINE)
        self.assertIsNotNone(version_match)
        workspace_version = version_match.group(1)

        openapi_json = json.loads((ROOT / 'docs/openapi.json').read_text(encoding='utf-8'))
        self.assertEqual(openapi_json['info']['version'], workspace_version)

        proc = subprocess.run(
            [sys.executable, str(ROOT / 'scripts/generate-contracts.py'), '--check', '--skip-cargo'],
            cwd=ROOT,
            text=True,
            capture_output=True,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr or proc.stdout)


if __name__ == '__main__':
    unittest.main()
