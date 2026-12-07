"""Contract parity checks between Rust backend/shared, TypeScript types, helper CLI, and docs."""
from pathlib import Path
import re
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
        ts_match = re.search(r'export type Operation =([\s\S]*?)(?:\nexport |\Z)', ts_api)
        self.assertIsNotNone(ts_match)
        ts_ops = set(re.findall(r'operation:\s*"([a-z0-9_]+)"', ts_match.group(1)))

        self.assertEqual(rust_ops, ts_ops)

    def test_helper_permissions_match_authorize_cli(self):
        shared_rs = (ROOT / 'shared/src/lib.rs').read_text(encoding='utf-8')
        perm_fn = re.search(r'pub fn permission\(&self\).*?\{(.*?)\n    \}', shared_rs, re.DOTALL)
        self.assertIsNotNone(perm_fn)
        rust_perms = set(re.findall(r'"([a-z_]+\.[a-z_]+)"', perm_fn.group(1)))

        auth_py = (ROOT / 'scripts/authorize-admin.py').read_text(encoding='utf-8')
        py_block = re.search(r'PERMISSIONS\s*=\s*\((.*?)\)', auth_py, re.DOTALL)
        self.assertIsNotNone(py_block)
        py_perms = set(re.findall(r"'([a-z_]+\.[a-z_]+)'", py_block.group(1)))

        self.assertEqual(rust_perms, py_perms)

    def test_every_api_route_is_documented(self):
        app_rs = (ROOT / 'backend/src/app.rs').read_text(encoding='utf-8')
        routes = set(re.findall(r'\.route\("(/[^"]+)"', app_rs))
        docs_api = (ROOT / 'docs/api.md').read_text(encoding='utf-8')
        missing = [r for r in sorted(routes) if r not in docs_api]
        self.assertEqual(missing, [], f'Undocumented routes in docs/api.md: {missing}')


if __name__ == '__main__':
    unittest.main()
