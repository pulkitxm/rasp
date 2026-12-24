import collections
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock
from pathlib import Path

import gate
import sweep

LOST = {"class": "lost finding", "command": "lint", "rule": "F401", "detail": "1 lost"}
PANIC = {"class": "panic", "command": "fmt", "detail": "panicked"}


def result(name, *failures):
    return {"name": name, "failures": list(failures)}


HANGS = f"""#!{sys.executable}
import subprocess
subprocess.run(["sh", "-c", "sleep 3; touch alive"], start_new_session=True)
"""


class CollectTest(unittest.TestCase):
    def test_a_rasp_past_the_time_limit_leaves_no_tool_running(self):
        saved = sweep.TIMEOUT_S, sweep.GRACE_S
        sweep.TIMEOUT_S, sweep.GRACE_S = 1, 0.5
        try:
            with tempfile.TemporaryDirectory() as root:
                rasp = Path(root, "rasp")
                rasp.write_text(HANGS)
                rasp.chmod(0o755)
                with self.assertRaises(subprocess.TimeoutExpired):
                    gate.collect(root, str(rasp))
                time.sleep(3)
                self.assertFalse(Path(root, "alive").exists())
        finally:
            sweep.TIMEOUT_S, sweep.GRACE_S = saved

    def test_a_rasp_past_the_memory_limit_is_not_compared(self):
        saved = sweep.MEMORY_LIMIT_MB, sweep.GRACE_S
        sweep.MEMORY_LIMIT_MB, sweep.GRACE_S = 1, 0.5
        try:
            with tempfile.TemporaryDirectory() as root:
                rasp = Path(root, "rasp")
                rasp.write_text(HANGS)
                rasp.chmod(0o755)
                with self.assertRaisesRegex(ValueError, "was stopped at"):
                    gate.collect(root, str(rasp))
        finally:
            sweep.MEMORY_LIMIT_MB, sweep.GRACE_S = saved


SLOW = f"""#!{sys.executable}
import time
time.sleep(1.5)
print('{{"diagnostics": []}}')
"""


class BaselineTimeTest(unittest.TestCase):
    def test_only_the_last_release_may_take_longer_than_the_time_limit(self):
        saved = sweep.TIMEOUT_S, sweep.GRACE_S
        sweep.TIMEOUT_S, sweep.GRACE_S = 1, 0.5
        try:
            with tempfile.TemporaryDirectory() as root:
                slow, fast = Path(root, "slow"), Path(root, "fast")
                slow.write_text(SLOW)
                fast.write_text("#!/bin/sh\necho '{\"diagnostics\": []}'\n")
                for rasp in (slow, fast):
                    rasp.chmod(0o755)
                self.assertEqual(gate.compare(root, str(slow), str(fast)), [])
                with self.assertRaises(subprocess.TimeoutExpired):
                    gate.compare(root, str(fast), str(slow))
                stuck = Path(root, "stuck")
                stuck.write_text("#!/bin/sh\nexec sleep 10\n")
                stuck.chmod(0o755)
                failures = gate.compare(root, str(stuck), str(fast))
                self.assertEqual(
                    [(row["class"], row["command"]) for row in failures],
                    [("gate error", "last release")],
                )
        finally:
            sweep.TIMEOUT_S, sweep.GRACE_S = saved


class DetailTest(unittest.TestCase):
    def test_high_memory_names_the_heaviest_process(self):
        heaviest = {"mb": 3000.5, "command": "clang-format a.h"}
        lint = {"heaviest": heaviest, "stderr_tail": "warning: other"}
        failure = {"class": "high memory", "command": "lint"}
        self.assertEqual(
            gate.detail({"stability": {"commands": {"lint": lint}}}, failure),
            "3000.5 MB in clang-format a.h",
        )


class AtFaultTest(unittest.TestCase):
    def fault(self, kind, record):
        failure = {"class": kind, "command": "lint"}
        return gate.at_fault({"stability": {"commands": {"lint": record}}}, failure)

    def blamed(self, kind, record):
        return self.fault(kind, record).get("tools", [])

    def test_a_failed_run_keeps_the_messages_of_the_tools_at_fault(self):
        failed = [
            {"tool": "sqruff", "problem": "fileFailed", "message": "one"},
            {"tool": "oxlint", "problem": "failed", "message": "two"},
        ]
        record = {"tool_failures": failed}
        self.assertEqual(self.fault("error exit", record)["messages"], ["two"])
        self.assertEqual(self.fault("tool failure", record)["messages"], ["one", "two"])

    def test_high_memory_blames_the_heaviest_program(self):
        heavy = {"heaviest": {"mb": 3000.5, "command": "/cache/bin/shellcheck -- a.sh"}}
        self.assertEqual(self.blamed("high memory", heavy), ["shellcheck"])
        self.assertEqual(self.blamed("high memory", {}), [])

    def test_high_memory_blames_every_program_over_the_limit(self):
        both = {
            "heaviest": {"mb": 4000, "command": "/cache/bin/shellcheck -- a.sh"},
            "heavy": {"shellcheck": 4000, "rasp": 3000},
        }
        self.assertEqual(self.blamed("high memory", both), ["rasp", "shellcheck"])

    def test_a_failed_run_blames_every_tool_that_failed(self):
        failed = [{"tool": "sqruff"}, {"tool": "oxlint"}, {"tool": "oxlint"}]
        for kind in ("tool failure", "error exit"):
            self.assertEqual(
                self.blamed(kind, {"tool_failures": failed}), ["oxlint", "sqruff"]
            )

    def test_a_file_that_a_tool_cannot_read_is_not_blamed_for_the_error_exit(self):
        failed = [
            {"tool": "sqruff", "problem": "fileFailed"},
            {"tool": "oxlint", "problem": "failed"},
        ]
        record = {"tool_failures": failed}
        self.assertEqual(self.blamed("error exit", record), ["oxlint"])
        self.assertEqual(self.blamed("tool failure", record), ["oxlint", "sqruff"])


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

    def test_a_known_failure_covers_no_more_memory_than_it_names(self):
        heavy = {"class": "high memory", "command": "lint"}
        entry = {**heavy, "repo": "a/a", "mb": 3000, "issue": 7}
        for mb, new in ((2999.5, 0), (3000.5, 1)):
            verdict = gate.judge([result("a/a", {**heavy, "mb": mb})], [entry], ["a/a"])
            self.assertEqual(len(verdict["new"]), new, mb)

    def test_the_peak_is_the_larger_of_the_two_measurements(self):
        commands = {"lint": {"heaviest": {"mb": 2100.5}, "peak_rss_mb": 2500.0}}
        measured = {"stability": {"commands": commands}}
        heavy = {"class": "high memory", "command": "lint"}
        self.assertEqual(gate.peak(measured, heavy), {"mb": 2500.0})
        self.assertEqual(gate.peak(measured, {**heavy, "class": "timeout"}), {})

    def test_a_known_failure_of_a_tool_does_not_hide_another_tool(self):
        heavy = {"class": "high memory", "command": "lint"}
        entry = {**heavy, "repo": "a/a", "tools": ["shellcheck"], "issue": 7}
        for tools, new in (
            (["shellcheck"], 0),
            (["clang-tidy"], 1),
            (["clang-tidy", "shellcheck"], 1),
            ([], 1),
        ):
            verdict = gate.judge(
                [result("a/a", {**heavy, "tools": tools})], [entry], ["a/a"]
            )
            self.assertEqual(len(verdict["new"]), new, tools)

    def test_a_known_failure_covers_only_the_messages_it_names(self):
        failed = {"class": "tool failure", "command": "lint", "tools": ["shellcheck"]}
        entry = {**failed, "repo": "a/a", "says": ["used more than"], "issue": 7}
        heavy, broken = "shellcheck used more than 4096 MiB", "shellcheck crashed"
        for messages, new in (([heavy], 0), ([heavy, broken], 1), ([], 1)):
            verdict = gate.judge(
                [result("a/a", {**failed, "messages": messages})], [entry], ["a/a"]
            )
            self.assertEqual(len(verdict["new"]), new, messages)

    def test_a_repo_without_a_result_fails(self):
        verdict = gate.judge([result("a/a")], [], ["a/a", "b/b"])
        self.assertEqual(
            [(row["repo"], row["class"]) for row in verdict["new"]],
            [("b/b", "no result")],
        )

    def test_the_report_names_the_repo_rule_and_issue(self):
        text = gate.markdown(
            {
                "repos": 2,
                "new": [{"repo": "a/a", **LOST}],
                "known": [{"repo": "b/b", **PANIC, "issue": 8}],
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

    def test_a_failed_comparison_keeps_the_failures_of_the_sweep(self):
        mock = unittest.mock
        panic = {"class": "panic", "command": "fmt"}
        swept = {"failures": [panic], "stability": {"commands": {}}}
        repo = {"name": "a/b", "commit": "1"}
        with (
            tempfile.TemporaryDirectory() as path,
            mock.patch.object(gate.run, "clone", return_value=path),
            mock.patch.object(gate.run, "rasp_binary", return_value="rasp"),
            mock.patch.object(gate.sweep, "sweep_repo", return_value=swept),
            mock.patch.object(gate, "compare", side_effect=ValueError("stopped")),
        ):
            failures = gate.check(repo, "baseline")
        self.assertEqual(
            [failure["class"] for failure in failures], ["panic", "gate error"]
        )

    def test_the_wide_manifest_has_every_repo_pinned(self):
        from pathlib import Path

        repos, known = gate.load(Path(gate.__file__).with_name("repos.toml"))
        self.assertGreater(len(repos), 500)
        names = {repo["name"] for repo in repos}
        self.assertTrue(known)
        for entry in known:
            self.assertIn(entry["repo"], names)
            self.assertIsInstance(entry["issue"], int)
            limit = {"high memory": "mb", "memory limit": "mb"}
            limit |= {"tool failure": "says", "error exit": "says"}
            for key in ("tools", "reason", limit.get(entry["class"], "class")):
                self.assertTrue(entry.get(key), f"{key} of {entry}")
        keys = [
            tuple(entry.get(key) for key in ("repo", "class", "command", "rule"))
            for entry in known
        ]
        self.assertEqual(len(set(keys)), len(keys))
        self.assertTrue(all(len(repo["commit"]) == 40 for repo in repos))
        self.assertEqual(len({repo["name"] for repo in repos}), len(repos))
