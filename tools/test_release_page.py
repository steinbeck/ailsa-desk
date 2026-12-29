# SPDX-License-Identifier: MIT
"""python3 -m unittest tools/test_release_page.py"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from release_page import CHANGES, page, with_headings


class Headings(unittest.TestCase):
    def test_parts_and_groups_are_told_apart(self):
        text = "It is new.\n\nRead this first\n\n- One.\n\nKnown gaps\n\nResults\n- Two\n- Three.\n\nErrors: https://example.org"
        wanted = (
            "It is new.\n\n## Read this first\n\n- One.\n\n## Known gaps\n\n**Results**\n\n- Two\n- Three.\n\nErrors: https://example.org"
        )
        self.assertEqual(with_headings(text), wanted)

    def test_not_a_word_is_lost_or_added(self):
        for notes in CHANGES.glob("*.en.md"):
            version = notes.name.removesuffix(".en.md")
            words = (notes.read_text("utf-8") + (CHANGES / f"{version}.de.md").read_text("utf-8")).split()
            shown = page(version).replace("*Deutsche Fassung weiter unten.*", "").replace("# Deutsche Fassung", "").replace("---", "")
            self.assertEqual([w.strip("*#") for w in shown.split() if w.strip("*#")], words, version)
            # At least the known gaps, in both languages.
            self.assertGreaterEqual(page(version).count("\n## "), 2, version)


if __name__ == "__main__":
    unittest.main()
