# SPDX-License-Identifier: MIT
"""python3 -m unittest tools/test_skill.py"""

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from skill import COMPARED, Unknown, verdict, version_in

THEN = {"version": "0.3.6", "tree": "a" * 40}


class Skill(unittest.TestCase):
    def test_the_state_that_was_compared_is_nothing_new(self):
        self.assertIsNone(verdict(THEN, "0.3.6", "a" * 40))

    def test_a_newer_version_is_reported_also_past_nine(self):
        for version in ("0.3.7", "0.3.10", "0.4.0", "1.0"):
            self.assertIn(version, verdict(THEN, version, "b" * 40))

    def test_a_change_without_a_new_version_is_reported(self):
        self.assertIn("changed", verdict(THEN, "0.3.6", "b" * 40))
        self.assertIn("changed", verdict(THEN, "0.3.5", "b" * 40), "gone back is another text as well")

    def test_the_version_is_read_from_the_head_alone(self):
        index = '---\nname: ailsa\nmetadata:\n  version: "0.3.6"\n  requires: "CLI"\n---\n\n  version: "9.9.9"\n'
        self.assertEqual(version_in(index), "0.3.6")
        with self.assertRaises(Unknown):
            version_in("---\nname: ailsa\n---\n")

    def test_the_file_names_everything_that_is_asked_for(self):
        compared = json.loads(COMPARED.read_text(encoding="utf-8"))
        self.assertEqual(set(compared), {"skill", "repository", "branch", "path", "version", "commit", "tree", "compared"})
        self.assertRegex(compared["tree"], r"^[0-9a-f]{40}$")


if __name__ == "__main__":
    unittest.main()
