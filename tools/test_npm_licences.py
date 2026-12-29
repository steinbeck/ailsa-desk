# SPDX-License-Identifier: MIT
"""python3 -m unittest tools/test_npm_licences.py"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import npm_licences  # noqa: E402

ALLOWED = {"MIT", "ISC", "Apache-2.0", "Apache-2.0 WITH LLVM-exception"}


def run(**packages):
    """The program as CI starts it, on a lock file made for the occasion."""
    lock = {"packages": {"": {"name": "probe"}} | {f"node_modules/{name}": data for name, data in packages.items()}}
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "package-lock.json"
        path.write_text(json.dumps(lock), "utf-8")
        done = subprocess.run([sys.executable, npm_licences.__file__, str(path)], capture_output=True, text=True, encoding="utf-8")
    return done.returncode, done.stdout + done.stderr


class Program(unittest.TestCase):
    def test_a_forbidden_licence_fails(self):
        code, said = run(good={"version": "1.0.0", "license": "MIT"}, bad={"version": "2.0.0", "license": "GPL-3.0-only"})
        self.assertEqual(code, 1)
        self.assertIn("bad 2.0.0: GPL-3.0-only is not allowed", said)
        self.assertNotIn("good", said)

    def test_a_missing_or_unreadable_licence_fails(self):
        for data in ({}, {"license": ""}, {"license": "SEE LICENSE IN LICENSE.md"}, {"license": "UNLICENSED"}, {"license": {"type": "MIT"}}):
            with self.subTest(data):
                self.assertEqual(run(odd={"version": "1.0.0"} | data)[0], 1)

    def test_allowed_ones_pass(self):
        self.assertEqual(run(a={"version": "1", "license": "MIT"}, b={"version": "1", "license": "(GPL-2.0-only OR ISC)"})[0], 0)

    def test_an_exception_is_for_tools_and_for_one_licence(self):
        self.assertEqual(run(tar={"version": "8", "license": "BlueOak-1.0.0", "dev": True})[0], 0)
        self.assertEqual(run(tar={"version": "8", "license": "BlueOak-1.0.0"})[0], 1)
        self.assertEqual(run(tar={"version": "9", "license": "GPL-3.0-only", "dev": True})[0], 1)
        self.assertEqual(run(other={"version": "1", "license": "BlueOak-1.0.0", "dev": True})[0], 1)


class Expression(unittest.TestCase):
    def test_and_binds_closer_than_or(self):
        for text, expected in {
            "MIT": True,
            "GPL-3.0-only": False,
            "MIT AND GPL-3.0-only": False,
            "MIT AND ISC": True,
            "GPL-3.0-only OR MIT AND ISC": True,
            "(GPL-3.0-only OR MIT) AND WTFPL": False,
            "Apache-2.0 WITH LLVM-exception": True,
            "MIT WITH LLVM-exception": False,
        }.items():
            with self.subTest(text):
                self.assertEqual(npm_licences.fits(text, ALLOWED), expected)

    def test_what_is_no_expression_is_refused(self):
        for text in ("", "MIT OR", "(MIT", "MIT ISC", "MIT)", "AND", "MIT/ISC"):
            with self.subTest(text), self.assertRaises(ValueError):
                npm_licences.fits(text, ALLOWED)


if __name__ == "__main__":
    unittest.main()
