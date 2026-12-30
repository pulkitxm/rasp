import json
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
for folder in (HERE, HERE / "fix_effects", HERE / "fix_safety"):
    sys.path.insert(0, str(folder))

import checks
import effects
import judge
import local_ci


def entry(tool, **more):
    return {"tool": tool, "files": 1, "exit": [0], **more}


BEFORE = {
    "test": {"exit": 0, "tests": {"a": "passed", "b": "failure"}},
    "types": {"exit": 1, "messages": {"a.py: error: x": 1}},
}


class Worse(unittest.TestCase):
    def test_a_test_that_failed_before_does_not_count(self):
        now = {
            "test": {"exit": 0, "tests": {"a": "passed", "b": "error"}},
            "types": {"exit": 1, "messages": {"a.py: error: x": 1}},
        }
        self.assertEqual(checks.worse(BEFORE, now), [])

    def test_a_test_that_is_gone_and_a_new_message_count(self):
        now = {
            "test": {"exit": 1, "tests": {"b": "failure"}},
            "types": {"exit": 1, "messages": {"a.py: error: y": 1}},
        }
        self.assertEqual(
            checks.worse(BEFORE, now),
            ["test: exit 1", "test: a: passed -> gone", "types: a.py: error: y"],
        )

    def test_what_changes_between_two_runs_is_left_out(self):
        first = {"test": {"exit": 0, "tests": {"a": "passed", "b": "passed"}}}
        second = {"test": {"exit": 0, "tests": {"a": "passed", "b": "failure"}}}
        self.assertEqual(checks.steady(first, second)["test"]["tests"], {"a": "passed"})


class Claims(unittest.TestCase):
    def test_a_finding_that_came_with_the_fix_is_no_false_claim(self):
        old = Counter({("a.py", 1, "F1"): 2})
        fresh = Counter({("a.py", 1, "F1"): 2, ("a.py", 3, "F2"): 4})
        self.assertEqual(judge.false_claims(old, old, fresh), [])

    def test_a_finding_that_was_said_to_be_gone_and_is_not_counts(self):
        old = Counter({("a.py", 1, "F1"): 1, ("a.py", 2, "F1"): 1})
        left = Counter({("a.py", 1, "F1"): 1})
        fresh = Counter({("a.py", 1, "F1"): 1, ("a.py", 5, "F1"): 1})
        self.assertEqual(judge.false_claims(old, left, fresh), ["a.py F1: 1"])


class Findings(unittest.TestCase):
    def test_the_same_finding_has_the_same_name_in_every_report(self):
        home = Path("/p")
        rasp = {
            "diagnostics": [
                {"path": "a.py", "line": 1, "rule": "ruff/F401"},
                {"path": "a.sh", "line": 1, "rule": "shellcheck/SC1000"},
            ]
        }
        ruff = [{"filename": "/p/a.py", "location": {"row": 1}, "code": "F401"}]
        said = {
            "rasp": judge.findings("rasp", json.dumps(rasp), home),
            "ruff": judge.findings("ruff", json.dumps(ruff), home),
        }
        found = judge.same_findings(said)
        self.assertEqual((found["both"], found["rasp"], found["official"]), (1, [], []))

    def test_a_rule_of_oxlint_is_named_as_rasp_names_it(self):
        said = {
            "diagnostics": [
                {
                    "code": "unicorn(no-null)",
                    "filename": "a.js",
                    "labels": [{"span": {"line": 4}}],
                }
            ]
        }
        self.assertEqual(
            judge.findings("oxlint", json.dumps(said), Path("/p")),
            Counter({("a.js", 4, "oxlint/unicorn/no-null"): 1}),
        )


class Comments(unittest.TestCase):
    def test_a_directive_of_a_linter_that_is_gone_is_not_a_lost_comment(self):
        self.assertEqual(judge.fewer(["// tslint:disable-next-line: x"], []), [])
        self.assertEqual(judge.fewer(["// one", "// two"], ["// One"]), ["// two"])

    def test_a_moved_comment_is_not_lost(self):
        self.assertEqual(judge.fewer(["# a", "# b"], ["# b", " # a"]), [])
        self.assertEqual(judge.fewer(["# a", "# b"], ["# b"]), ["# a"])


class Report(unittest.TestCase):
    def test_a_row_compares_only_projects_that_both_tools_fixed(self):
        rows = list(
            judge.compared(
                [
                    {
                        "steps": {
                            "lint": [
                                entry("rasp"),
                                entry("ruff", worse=["test: a: passed -> gone"]),
                            ]
                        },
                        "findings": {
                            "lint": {
                                "tool": "ruff",
                                "both": 3,
                                "rasp": [],
                                "official": ["a.py:1 ruff/F1"],
                            }
                        },
                    },
                    {"steps": {"lint": [entry("rasp")]}},
                ]
            )
        )
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["projects"], 1)
        self.assertEqual(
            (rows[0]["rasp"]["tests"], rows[0]["official"]["tests"]), (0, 1)
        )
        self.assertEqual(rows[0]["findings"]["official_only"], 1)

    def test_every_project_is_pinned(self):
        rows = effects.pinned()
        self.assertGreaterEqual(len(rows), 80)
        self.assertEqual(len({(kind, name) for kind, name, _, _ in rows}), len(rows))
        for _, name, digest, url in rows:
            self.assertRegex(digest, "^[0-9a-f]{64}$", name)
            self.assertRegex(url, "^https?://", name)


class Projects(unittest.TestCase):
    def test_only_a_go_project_starts_at_its_module(self):
        with tempfile.TemporaryDirectory() as folder:
            module = Path(folder) / "tea-1.0/cups/go.mod"
            module.parent.mkdir(parents=True)
            module.write_text("module tea\n")
            (Path(folder) / "tea-1.0/package.json").write_text("{}\n")
            top = effects.top("js", Path(folder))
            self.assertEqual(top, module.parent.parent)
            self.assertEqual(effects.top("go", Path(folder)), module.parent)


class LocalCi(unittest.TestCase):
    def test_times_and_places_do_not_count_as_a_difference(self):
        self.assertEqual(
            local_ci.text_of("ok in 1.2s\n\nread /tmp/a1/x"),
            local_ci.text_of("ok in 3.4s\nread /tmp/b2/y"),
        )

    def test_dots_of_a_test_runner_do_not_count_as_a_difference(self):
        self.assertEqual(
            local_ci.text_of("....[old] x\n......\n"), local_ci.text_of("[old] x\n..\n")
        )

    def test_numbers_of_a_thread_and_of_a_clock_do_not_count_as_a_difference(self):
        for one, two in (
            ("thread 'a' (12) panicked at b.rs:3", "thread 'a' (9) panicked at b.rs:3"),
            ('{"startTime":17,"ok":2}', '{"startTime":18,"ok":2}'),
            ('{"all":[{"a":1},{"b":2}]}', '{"all":[{"b":2},{"a":1}]}'),
        ):
            self.assertEqual(local_ci.text_of(one), local_ci.text_of(two))
        self.assertNotEqual(local_ci.text_of('{"ok":2}'), local_ci.text_of('{"ok":1}'))

    def test_a_table_of_measured_times_does_not_count_as_a_difference(self):
        self.assertEqual(
            local_ci.text_of("test_a   312.0 (1.07)  30,9.8  264;3100  2,159.7  1"),
            local_ci.text_of("test_a   299.5 (1.0)   29,1.8  251;300   2,151.1  1"),
        )

    def test_a_failure_of_the_tests_themselves_is_tried_again(self):
        for said, tried in (("wrong", 2), ("hidden", 1), ("right", 1)):
            with (
                mock.patch.object(local_ci, "clean"),
                mock.patch.object(local_ci, "scenario", return_value=(said, "")) as one,
            ):
                self.assertEqual(local_ci.judged(None, "source", "test")[0], said)
                self.assertEqual(one.call_count, tried)

    def test_a_hidden_failure_is_counted(self):
        task = {"exit": 1, "rasp": 1, "steady": True, "missing": [], "extra": []}
        results = [
            {
                "kind": "go",
                "name": "a",
                "tasks": {"test": task},
                "changes": {"source": "right", "tool": "hidden"},
                "import": {"exit": 0, "tasks": 2, "ran": {"a": [0, 0], "b": [1, 0]}},
            }
        ]
        report = json.loads(local_ci.data(results, Path("/bin/true")))
        self.assertEqual(report["changes"]["tool"]["hidden"], 1)
        self.assertEqual(report["changes"]["source"]["right"], 1)
        self.assertEqual((report["tasks"], report["same_exit"]), (1, 1))
        self.assertEqual((report["imported_ran"], report["imported_same"]), (2, 1))

    def test_a_linter_before_the_tests_is_left_out(self):
        said = checks.without_linters(
            "test", {"test": "npm run test:lint && borp && tsc"}
        )
        self.assertEqual(said, ["npm", "exec", "--call", "borp && tsc"])
        said = checks.without_linters("test", {"test": "c8 --100 node --test"})
        self.assertEqual(said, ["npm", "exec", "--call", "node --test"])
        for script in ("borp", "eslint ."):
            said = checks.without_linters("test", {"test": script})
            self.assertEqual(said, ["npm", "run", "test"])
        said = checks.without_linters("test", {"pretest": "yarn lint", "test": "tape"})
        self.assertEqual(said, ["npm", "run", "test", "--ignore-scripts"])


if __name__ == "__main__":
    unittest.main()
