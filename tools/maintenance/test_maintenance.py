# SPDX-License-Identifier: MIT
"""python3 -m unittest discover -s tools/maintenance"""

import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import act  # noqa: E402
import collect  # noqa: E402

HERE = Path(__file__).parent


def item(number=1, **more):
    return {"number": number, "title": "Axis mirrored", "labels": [], "from_team": False, "comments": [], **more}


def said(number=1, **more):
    return {
        "number": number, "summary": "s", "labels": ["bug"], "duplicate_of": None, "to_maintainer": False, "reason": "r",
        "reply": "Which program wrote the file?", "next_step": None, **more,
    }  # fmt: skip


def plan(items, answers, issues=()):
    material = {"items": items, "open_issues": [{"number": n} for n in issues], "failed_runs_of_main": []}
    return act.plan(material, {"overview": "", "items": answers})


class Rules(unittest.TestCase):
    def test_an_ordinary_answer_passes(self):
        steps, refused = plan([item()], [said()])
        self.assertEqual((steps[0]["labels"], steps[0]["reply"], refused), (["bug"], "Which program wrote the file?", []))

    def test_nothing_happens_outside_the_material(self):
        steps, refused = plan([item(1)], [said(2), said(1), said(1)])
        self.assertEqual([s["number"] for s in steps], [1])
        self.assertEqual(len(refused), 2)

    def test_only_known_labels(self):
        steps, refused = plan([item()], [said(labels=["bug", "security", "good first issue", "area: AI"])])
        self.assertEqual(steps[0]["labels"], ["bug", "area: AI"])
        self.assertTrue(refused)

    def test_what_is_for_the_maintainer_gets_no_reply(self):
        steps, _ = plan([item()], [said(to_maintainer=True)])
        self.assertEqual((steps[0]["labels"], steps[0]["reply"]), (["bug", act.PASSED_ON], None))
        steps, _ = plan([item(labels=[act.PASSED_ON])], [said()])
        self.assertIsNone(steps[0]["reply"])

    def test_no_second_reply_and_none_to_ourselves(self):
        ours = [{"from": "x", "text": act.SIGNED + "Which program?"}]
        for there in (item(comments=ours), item(from_team=True)):
            self.assertIsNone(plan([there], [said()])[0][0]["reply"])
        answered = [*ours, {"from": "y", "text": "Delta 6.1"}]
        self.assertIsNotNone(plan([item(comments=answered)], [said()])[0][0]["reply"])

    def test_replies_that_must_not_be_posted(self):
        for bad in (
            "Thanks @somebody",
            "See https://example.org/x",
            "See www.example.org",
            "See //example.org/x",
            "https://github.com/steinbeck/ailsa-desk.example.org/",
            "https://github.com/steinbeck/ailsa-deskx",
            "![x](https://github.com/steinbeck/ailsa-desk/x.png)",
            "<img src=x>",
            "a" * (act.MOST_REPLY + 1),
        ):
            with self.subTest(bad[:50]):
                self.assertIsNone(plan([item()], [said(reply=bad)])[0][0]["reply"])
        for good in (
            "See https://github.com/steinbeck/ailsa-desk/issues/3.",
            "[Formats](https://steinbeck.github.io/ailsa-desk/file-formats/)",
            "Please send the file `acqus`; mail like a@b is no mention here.",
        ):
            with self.subTest(good):
                self.assertIsNotNone(plan([item()], [said(reply=good)])[0][0]["reply"])

    def test_not_more_than_a_few_replies(self):
        numbers = range(1, act.MOST_REPLIES + 5)
        steps, _ = plan([item(n) for n in numbers], [said(n) for n in numbers])
        self.assertEqual(sum(s["reply"] is not None for s in steps), act.MOST_REPLIES)

    def test_a_duplicate_is_an_open_issue(self):
        same = [plan([item()], [said(duplicate_of=n)], issues=[1, 7])[0][0]["duplicate_of"] for n in (1, 7, 8)]
        self.assertEqual(same, [None, 7, None])

    def test_the_report_carries_no_markup_of_strangers(self):
        steps, refused = plan([item()], [said(summary="[x](https://evil.example) @all | <b>", to_maintainer=True)])
        material = {"failed_runs_of_main": []}
        text = act.report(material, {"overview": "![p](x)"}, steps, refused, False)
        self.assertIsNone(re.search(r"(?<!\\)\[x|(?<!\\)@all|(?<!\\)<b|(?<!\\)!\[", text))

    def test_instructions_name_exactly_the_labels_that_are_allowed(self):
        told = (HERE / "assess.md").read_text("utf-8")
        for label in act.LABELS:
            self.assertIn(label, " ".join(told.split()))


class Collecting(unittest.TestCase):
    def test_what_comes_in(self):
        def user(name):
            return {"login": name}

        def issue(number, name, **more):
            return {
                "number": number, "user": user(name), "author_association": "NONE", "state": "open", "title": "t", "labels": [],
                "created_at": "", "updated_at": "", "body": "x" * 9000, "comments": 0, **more,
            }  # fmt: skip

        answers = {
            "/issues?state=open&since": [issue(1, "ada", comments=1), issue(2, "dependabot[bot]"), issue(3, "bo", pull_request={})],
            "/issues/1/comments": [{"user": user("bo"), "created_at": "", "body": None}],
            "/actions/runs": {"workflow_runs": [
                {"name": "CI", "created_at": "", "head_sha": "a" * 40, "html_url": "", "conclusion": c} for c in ("failure", "success")
            ]},
            "/issues?state=open&per_page": [issue(1, "ada"), issue(3, "bo", pull_request={})],
        }  # fmt: skip
        material = collect.collect("2026-01-01T00:00:00Z", lambda path: next(a for k, a in answers.items() if k in path))
        self.assertEqual([i["kind"] for i in material["items"]], ["issue", "pull request"])
        self.assertLess(len(material["items"][0]["text"]), 6100)
        self.assertEqual(material["items"][0]["comments"][0]["text"], "")
        self.assertEqual(len(material["failed_runs_of_main"]), 1)
        self.assertEqual([i["number"] for i in material["open_issues"]], [1])
        json.dumps(material)


if __name__ == "__main__":
    unittest.main()
