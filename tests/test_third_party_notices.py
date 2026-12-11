"""Licence expression checks used when writing the package's third-party notices."""
import importlib.util
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location(
    "notices", ROOT / "scripts/generate-third-party-notices.py"
)
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)


class LicenceExpressionTests(unittest.TestCase):
    def test_allowed_expressions(self):
        for expression in [
            "MIT",
            "MIT OR Apache-2.0",
            "MIT/Apache-2.0",
            "(MIT OR Apache-2.0) AND Unicode-3.0",
            "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
            "MIT AND ISC AND BSD-3-Clause",
            "GPL-3.0-only OR MIT",
        ]:
            with self.subTest(expression=expression):
                self.assertTrue(notices.licence_allowed(expression))

    def test_refused_expressions(self):
        for expression in [
            "",
            "GPL-3.0-only",
            "MIT AND GPL-3.0-only",
            "(GPL-3.0-only OR MIT) AND AGPL-3.0-only",
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "MIT OR",
            "(MIT",
            "MIT)",
        ]:
            with self.subTest(expression=expression):
                self.assertFalse(notices.licence_allowed(expression))


if __name__ == "__main__":
    unittest.main()
