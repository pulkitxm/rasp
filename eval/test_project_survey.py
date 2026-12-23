import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import project_survey as survey


class Choice(unittest.TestCase):
    def test_the_choice_does_not_depend_on_the_order(self):
        rows = [{"repo": f"a/{n}", "commit": "c"} for n in range(50)]
        self.assertEqual(survey.choose(rows, 7), survey.choose(rows[::-1], 7))
        self.assertEqual(len(survey.choose(rows, 7)), 7)

    def test_a_repository_of_two_sweeps_is_taken_once(self):
        rows = [{"repo": f"a/{n}", "commit": "c"} for n in range(9)]
        other = [{"repo": "A/1", "commit": "d"}, {"repo": "b/b", "commit": "d"}]
        entries = survey.plan({"js": (rows, "x"), "python": (other, "x")}, 9)
        self.assertEqual(len(entries), 10)
        self.assertEqual(entries[-1]["sweep"], "python")


class Files(unittest.TestCase):
    def test_only_workflows_and_configs_are_fetched(self):
        names = [
            ".github/workflows/ci.yml",
            "packages/a/package.json",
            "packages/a/.eslintrc.cjs",
            ".prettierrc",
            "package-lock.json",
            ".husky/pre-commit",
        ]
        others = [
            "src/main.ts",
            "README.md",
            "node_modules/a/package.json",
            "test/fixtures/a/.prettierrc",
            "packages/a/package-lock.json",
            ".husky/_/husky.sh",
        ]
        self.assertEqual(survey.wanted(names + others), names)


class Pins(unittest.TestCase):
    def test_files_of_another_commit_are_not_reported(self):
        with (
            tempfile.TemporaryDirectory() as box,
            mock.patch.object(survey, "HOME", Path(box)),
        ):
            folder = Path(box) / "files/a__b"
            (folder / ".git").mkdir(parents=True)
            (folder / ".names").write_text("[]")
            (folder / ".git/FETCH_HEAD").write_text("old\t\tfrom somewhere\n")
            with mock.patch.object(survey, "examine", return_value={"jobs": {}}):
                found = survey.report([{"repo": "a/b", "commit": "new"}])
                self.assertEqual(found, {"repos": [], "missing": ["a/b"]})
                found = survey.report([{"repo": "a/b", "commit": "old"}])
                self.assertEqual((len(found["repos"]), found["missing"]), (1, []))
            with mock.patch.object(survey, "git") as git:
                git.return_value.stdout = b"x\0"
                self.assertIsNone(survey.fetch({"repo": "a/b", "commit": "old"}))
                git.assert_not_called()
                survey.fetch({"repo": "a/b", "commit": "new"})
                git.assert_called()


@unittest.skipUnless(importlib.util.find_spec("yaml"), "needs PyYAML")
class Report(unittest.TestCase):
    def test_a_project_is_read_without_running_it(self):
        workflow = """
on: push
jobs:
  lint:
    steps:
      - uses: actions/checkout@v6
      - run: npm ci
      - run: npm run lint
  test:
    steps:
      - run: npm test
"""
        manifest = {
            "scripts": {"lint": "eslint .", "test": "vitest"},
            "devDependencies": {"eslint": "1", "vitest": "1"},
        }
        with tempfile.TemporaryDirectory() as box:
            folder = Path(box)
            (folder / ".github/workflows").mkdir(parents=True)
            (folder / ".github/workflows/ci.yml").write_text(workflow)
            (folder / ".github/workflows/bad.yml").write_text("a: [")
            (folder / "package.json").write_text(json.dumps(manifest))
            names = ["package.json", ".eslintrc.json", ".prettierrc", "a.js"]
            (folder / ".names").write_text(json.dumps(names))
            found = survey.examine(folder)
        self.assertEqual(found["jobs"]["ci.yml#lint"]["verdict"], "whole")
        self.assertEqual(found["jobs"]["ci.yml#test"]["verdict"], "keep")
        self.assertEqual(found["unread"], ["bad.yml"])
        self.assertEqual(found["taken"], {"ESLint": [".eslintrc.json"]})
        self.assertEqual(found["packages"], {"eslint": "ESLint"})
        self.assertEqual(found["scripts"], 1)
        self.assertIsNone(found["lock"])


if __name__ == "__main__":
    unittest.main()
