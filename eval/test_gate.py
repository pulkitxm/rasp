import collections
import unittest

import gate

LOST = {"class": "lost finding", "command": "lint", "rule": "F401", "detail": "1 lost"}
PANIC = {"class": "panic", "command": "fmt", "detail": "panicked"}


def result(name, *failures):
    return {"name": name, "failures": list(failures)}


class LostFindingsTest(unittest.TestCase):
    def test_a_finding_the_new_build_misses_is_lost(self):
        before = collections.Counter(
            {("F401", "a.py", 1): 1, ("F401", "b.py", 4): 2, ("E501", "a.py", 9): 1}
        )
        after = collections.Counter({("F401", "b.py", 4): 1, ("E501", "a.py", 9): 1})
        self.assertEqual(
            gate.lost_findings(before, after),
            {"F401": {"count": 2, "examples": ["a.py:1", "b.py:4"]}},
        )

    def test_an_added_finding_is_not_lost(self):
        self.assertEqual(
            gate.lost_findings(
                collections.Counter(), collections.Counter({("F401", "a.py", 1): 1})
            ),
            {},
        )

    def test_a_report_without_diagnostics_is_unreadable(self):
        self.assertIsNone(gate.findings(None))
        self.assertIsNone(gate.findings({"summary": {}}))


class JudgeTest(unittest.TestCase):
    def test_a_new_failure_fails_and_a_known_one_does_not(self):
        known = [
            {
                "repo": "a/a",
                "class": "lost finding",
                "command": "lint",
                "rule": "F401",
                "issue": 7,
            }
        ]
        verdict = gate.judge([result("a/a", LOST, PANIC)], known, ["a/a"])
        self.assertEqual([row["class"] for row in verdict["new"]], ["panic"])
        self.assertEqual([row["issue"] for row in verdict["known"]], [7])
        self.assertEqual(verdict["gone"], [])

    def test_a_known_failure_covers_one_repo_command_and_rule(self):
        known = [
            {
                "repo": "a/a",
                "class": "lost finding",
                "command": "lint",
                "rule": "E501",
                "issue": 7,
            },
            {"repo": "b/b", "class": "panic", "command": "fmt", "issue": 8},
        ]
        verdict = gate.judge([result("a/a", LOST, PANIC)], known, ["a/a"])
        self.assertEqual(len(verdict["new"]), 2)
        self.assertEqual([entry["issue"] for entry in verdict["gone"]], [7])

    def test_a_known_failure_without_a_repo_covers_every_repo(self):
        known = [
            {
                "class": "lost finding",
                "command": "lint",
                "rule": "F401",
                "issue": 7,
            }
        ]
        verdict = gate.judge(
            [result("a/a", LOST), result("b/b", LOST, PANIC)], known, ["a/a", "b/b"]
        )
        self.assertEqual([row["class"] for row in verdict["new"]], ["panic"])
        self.assertEqual([row["repo"] for row in verdict["known"]], ["a/a", "b/b"])

    def test_a_known_failure_with_a_count_covers_no_more_findings_than_that(self):
        entry = {
            "repo": "a/a",
            "class": "lost finding",
            "command": "lint",
            "rule": "F401",
            "count": 2,
            "issue": 7,
        }
        for count, new in ((1, 0), (2, 0), (3, 1)):
            verdict = gate.judge(
                [result("a/a", {**LOST, "count": count})], [entry], ["a/a"]
            )
            self.assertEqual(len(verdict["new"]), new, count)
            self.assertEqual(len(verdict["fewer"]), int(count == 1), count)
            report = gate.markdown(verdict)
            self.assertEqual("1 instead of 2" in report, count == 1, report)
            self.assertEqual(verdict["gone"], [])

    def test_a_known_tool_failure_covers_the_tool_it_names_or_every_tool(self):
        failure = {"class": "tool failure", "command": "lint", "issue": 7}
        found = result(
            "a/a",
            {"class": "tool failure", "command": "lint", "rule": "sqruff", "count": 1},
            {"class": "tool failure", "command": "lint", "rule": "cargo", "count": 1},
        )
        for entry, new in ((failure, []), ({**failure, "rule": "sqruff"}, ["cargo"])):
            verdict = gate.judge([found], [entry], ["a/a"])
            self.assertEqual([row["rule"] for row in verdict["new"]], new)

    def test_a_repo_without_a_result_fails(self):
        verdict = gate.judge([result("a/a")], [], ["a/a", "b/b"])
        self.assertEqual(
            [(row["repo"], row["class"]) for row in verdict["new"]],
            [("b/b", "no result")],
        )

    def test_a_known_failure_covers_the_second_run_of_its_command(self):
        failure = {"class": "tool failure", "command": "lint", "rule": "sqruff"}
        again = {**failure, "command": "lint (second run)"}
        other = {**failure, "command": "fmt (second run)"}
        entry = {"repo": "a/a", **failure, "issue": 1}
        verdict = gate.judge([result("a/a", failure, again, other)], [entry], ["a/a"])
        self.assertEqual([row["command"] for row in verdict["new"]], [other["command"]])
        entry = {"repo": "a/a", **again, "issue": 1}
        verdict = gate.judge([result("a/a", failure, again)], [entry], ["a/a"])
        self.assertEqual([row["command"] for row in verdict["new"]], ["lint"])

    def test_the_report_names_the_repo_rule_and_issue(self):
        text = gate.markdown(
            {
                "repos": 2,
                "new": [{"repo": "a/a", **LOST}],
                "known": [{"repo": "b/b", **PANIC, "issue": 8}],
                "fewer": [],
                "gone": [],
            }
        )
        self.assertIn("| a/a | lost finding | `lint` | F401 1 lost |", text)
        self.assertIn("| b/b: panic | `fmt` | #8 |", text)


class ManifestTest(unittest.TestCase):
    def test_shards_cover_every_repo_once(self):
        repos, _ = gate.load()
        names = [repo["name"] for n in range(1, 5) for repo in gate.shard(repos, n, 4)]
        self.assertEqual(sorted(names), sorted(repo["name"] for repo in repos))
        self.assertEqual(len(set(names)), len(names))

    def test_every_repo_is_pinned_and_every_known_failure_has_an_issue(self):
        repos, known = gate.load()
        for repo in repos:
            self.assertRegex(repo["commit"], r"^[0-9a-f]{40}$")
            self.assertEqual(repo["url"], f"https://github.com/{repo['name']}")
        names = {repo["name"] for repo in repos}
        for entry in known:
            self.assertIn(entry.get("repo"), {None, *names})
            self.assertIsInstance(entry["issue"], int)


if __name__ == "__main__":
    unittest.main()


class DescribedTest(unittest.TestCase):
    def test_every_tool_that_failed_is_a_failure_of_its_own_with_its_count(self):
        failures = [
            {"tool": "sqruff", "message": f"could not lint {name}.sql"}
            for name in "abc"
        ] + [{"tool": "cargo", "message": "could not run"}]
        found = {
            "failures": [
                {"class": "tool failure", "command": "lint"},
                {"class": "panic", "command": "fmt"},
            ],
            "stability": {
                "commands": {
                    "lint": {
                        "tool_failures": failures,
                        "tool_failure_counts": {"sqruff": 30, "cargo": 1},
                    },
                    "fmt": {"stderr_tail": "panicked"},
                }
            },
        }
        rows = gate.described(found)
        self.assertEqual(
            [(row.get("rule"), row.get("count"), row["detail"]) for row in rows],
            [
                (
                    "sqruff",
                    30,
                    "30 failures: could not lint a.sql; could not lint b.sql",
                ),
                ("cargo", 1, "1 failures: could not run"),
                (None, None, "panicked"),
            ],
        )


class CompareTest(unittest.TestCase):
    def test_a_lost_finding_says_how_many_were_lost(self):
        from unittest import mock

        found = collections.Counter({("F401", "a.py", 1): 1, ("F401", "b.py", 2): 2})
        empty = {command: collections.Counter() for command in gate.COMPARED}
        with mock.patch.object(
            gate, "collect", side_effect=[{**empty, "lint": found}, empty]
        ):
            failures = gate.compare("any", "old", "new")
        self.assertEqual([failure["count"] for failure in failures], [3])


class RunTest(unittest.TestCase):
    def test_a_repo_that_breaks_the_gate_is_a_failure_and_the_shard_goes_on(self):
        import json
        import subprocess
        import tempfile
        from pathlib import Path
        from types import SimpleNamespace
        from unittest import mock

        repos = [
            {"name": "a/broken", "url": "u", "commit": "1"},
            {"name": "b/fine", "url": "u", "commit": "2"},
        ]

        def check(repo, baseline):
            if repo["name"] == "a/broken":
                raise subprocess.TimeoutExpired(["rasp", "lint"], 600)
            return []

        with tempfile.TemporaryDirectory() as out:
            args = SimpleNamespace(
                manifest="any.toml", shard="1/1", only=None, out=out, baseline="old"
            )
            with (
                mock.patch.object(gate, "load", return_value=(repos, [])) as load,
                mock.patch.object(gate, "check", side_effect=check),
            ):
                gate.cmd_run(args)
            load.assert_called_once_with(Path("any.toml"))
            broken = json.loads(
                (Path(out) / f"{gate.run.slug('a/broken')}.json").read_text()
            )
            fine = json.loads(
                (Path(out) / f"{gate.run.slug('b/fine')}.json").read_text()
            )
        self.assertEqual(
            [failure["class"] for failure in broken["failures"]], ["gate error"]
        )
        self.assertIn("TimeoutExpired", broken["failures"][0]["detail"])
        self.assertEqual(fine["failures"], [])

    def test_the_wide_manifest_has_every_repo_pinned(self):
        from pathlib import Path

        repos, known = gate.load(Path(gate.__file__).with_name("repos.toml"))
        self.assertGreater(len(repos), 500)
        names = {repo["name"] for repo in repos}
        for entry in known:
            self.assertIn(entry["repo"], names)
            self.assertIsInstance(entry["issue"], int)
        keys = [
            tuple(entry.get(key) for key in ("repo", "class", "command", "rule"))
            for entry in known
        ]
        self.assertEqual(len(set(keys)), len(keys))
        self.assertTrue(all(len(repo["commit"]) == 40 for repo in repos))
        self.assertEqual(len({repo["name"] for repo in repos}), len(repos))
