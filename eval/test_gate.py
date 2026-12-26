import argparse
import collections
import contextlib
import io
import json
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

import gate
import sweep

LOST = {"class": "lost finding", "command": "lint", "rule": "F401", "detail": "1 lost"}
SLOW = (("slow/a", 900), ("a/a", 10), ("slow/b", 800), ("b/b", 10))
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
                found = gate.collect(root, str(rasp))
                self.assertEqual(set(found.values()), {None})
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
                found = gate.collect(root, str(rasp))
                self.assertEqual(found, dict.fromkeys(gate.COMPARED))
        finally:
            sweep.MEMORY_LIMIT_MB, sweep.GRACE_S = saved


class DetailTest(unittest.TestCase):
    def test_high_memory_names_the_heaviest_process(self):
        heaviest = {"mb": 3000.5, "command": "clang-format a.h"}
        lint = {"heaviest": heaviest, "stderr_tail": "warning: other"}
        failure = {"class": "high memory", "command": "lint"}
        self.assertEqual(
            gate.detail({"stability": {"commands": {"lint": lint}}}, failure),
            "3000.5 MB in clang-format a.h",
        )


class LostFindingsTest(unittest.TestCase):
    def test_a_finding_the_new_build_misses_is_lost(self):
        before = collections.Counter(
            {("F401", "a.py", 1): 1, ("F401", "b.py", 4): 2, ("E501", "a.py", 9): 1}
        )
        after = collections.Counter({("F401", "b.py", 4): 1, ("E501", "a.py", 9): 1})
        self.assertEqual(
            gate.lost_findings(before, after),
            {("F401", None): {"count": 2, "examples": ["a.py:1", "b.py:4"]}},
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

    def test_a_known_message_does_not_hide_another_tool(self):
        failed = {"class": "tool failure", "command": "lint"}
        known = [{"repo": "a/a", **failed, "message": "rubocop could", "reason": "r"}]
        ruby, go = "rubocop could not lint x: y", "go vet could not lint z: w"
        for messages, new in [([ruby], 0), ([ruby, go], 1), ([go], 1)]:
            verdict = gate.judge(
                [result("a/a", {**failed, "messages": messages})], known, ["a/a"]
            )
            self.assertEqual(len(verdict["new"]), new, messages)
        verdict = gate.judge(
            [result("a/a", {**failed, "messages": [ruby, go]})], known, ["a/a"]
        )
        self.assertEqual([row["detail"] for row in verdict["new"]], [go])
        self.assertEqual([row["detail"] for row in verdict["known"]], [ruby])

    def test_each_tool_of_a_failure_has_its_own_reason(self):
        failed = {"class": "tool failure", "command": "lint"}
        known = [
            {"repo": "a/a", **failed, "message": "rubocop could", "reason": "a gem"},
            {"repo": "a/a", **failed, "message": "go vet could", "reason": "a header"},
        ]
        messages = ["go vet could not lint a", "rubocop could not lint b"]
        verdict = gate.judge(
            [result("a/a", {**failed, "messages": messages})], known, ["a/a"]
        )
        self.assertEqual(verdict["new"], [])
        self.assertEqual(verdict["gone"], [])
        self.assertEqual(
            [row["reason"] for row in verdict["known"]], ["a header", "a gem"]
        )

    def test_a_known_failure_of_one_tool_does_not_cover_another(self):
        broken = {"class": "tool failure", "command": "lint"}
        known = [{"repo": "a/a", **broken, "tools": ["buf"], "issue": 3}]
        for tools, new in ((["buf"], 0), (["ktlint"], 1), (["buf", "ktlint"], 1)):
            stopped = ["stopped"] * len(tools)
            failure = {**broken, "tools": tools, "messages": stopped}
            verdict = gate.judge([result("a/a", failure)], known, ["a/a"])
            self.assertEqual(len(verdict["new"]), new, tools)

    def test_a_tool_failure_names_its_tools(self):
        failure = {"class": "tool failure", "command": "lint"}
        failed = [{"tool": "pmd", "message": "stopped"}] * 30 + [{"tool": "buf"}]
        report = {"stdout": json.dumps({"failed": failed}).encode()}
        record = {"tool_failures": sweep.tool_failures(report)}
        found = {"stability": {"commands": {"lint": record}}}
        named = {
            "messages": ["stopped"] * 30 + [""],
            "tools": ["pmd"] * 30 + ["buf"],
        }
        self.assertEqual(gate.messages(found, failure), named)
        self.assertEqual(gate.messages(found, PANIC), {})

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

    def test_a_known_high_memory_can_name_the_program(self):
        failed = {"class": "high memory", "command": "lint"}
        known = [{**failed, "repo": "a/b", "message": "/shellcheck ", "issue": 1}]
        for detail, news in (
            ("3414.1 MB in tools/shellcheck --format=json1 -- a.sh", 0),
            ("3414.1 MB in tools/rasp lint", 1),
        ):
            row = {**failed, "detail": detail}
            verdict = gate.judge([result("a/b", row)], known, ["a/b"])
            self.assertEqual(len(verdict["new"]), news)

    def test_a_known_exit_code_covers_only_the_files_that_it_names(self):
        failure = {"class": "error exit", "command": "deadcode"}
        entry = {**failure, "repo": "a/a", "files": ["old/*.py"], "issue": 7}
        said = ["old/a.py: no Python 3", "new.py: no Python 3", "rasp: boom"]
        command = {"classes": ["error exit"], "reasons": said}
        swept = {"stability": {"commands": {"deadcode": command}}}
        found = {
            **failure,
            "detail": gate.detail(swept, failure),
            **gate.messages(swept, failure),
        }
        verdict = gate.judge([result("a/a", found)], [entry], ["a/a"])
        self.assertEqual([row["messages"] for row in verdict["new"]], [said[1:]])
        self.assertEqual([row["messages"] for row in verdict["known"]], [said[:1]])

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
            self.assertEqual(verdict["gone"], [])
            self.assertEqual(
                [entry["found"] for entry in verdict["fewer"]],
                [1] if count == 1 else [],
            )
            self.assertEqual(
                "F401 in `lint`, 1 instead of 2" in gate.markdown(verdict), count == 1
            )

    def test_a_repo_that_was_not_compared_keeps_its_known_failures(self):
        repos = ["a/a", "b/b", "c/c", "d/d"]
        known = [{"repo": name, **LOST, "issue": 7} for name in repos]
        error = {"class": "gate error", "command": "gate", "detail": "TimeoutExpired"}
        unreadable = {
            "class": "lost finding",
            "command": "lint",
            "detail": gate.UNREADABLE,
        }
        verdict = gate.judge(
            [result("a/a", error), result("c/c"), result("d/d", unreadable)],
            known,
            repos,
        )
        self.assertEqual([entry["repo"] for entry in verdict["gone"]], ["c/c"])
        known.append({"repo": "d/d", **unreadable, "issue": 7})
        verdict = gate.judge([result("d/d", unreadable)], known, ["d/d"])
        self.assertEqual((verdict["new"], verdict["gone"]), ([], []))

    def test_a_count_is_not_lowered_while_a_repo_was_not_compared(self):
        known = [{**LOST, "repos": ["a/a", "b/b"], "count": 5, "issue": 7}]
        lost = result("a/a", {**LOST, "count": 2})
        for results, fewer in (([lost], 0), ([lost, result("b/b")], 1)):
            verdict = gate.judge(results, known, ["a/a", "b/b"])
            self.assertEqual(len(verdict["fewer"]), fewer)

    def test_an_entry_for_every_repo_stays_while_a_repo_was_not_compared(self):
        known = [{**LOST, "issue": 7}]
        planned = ["a/a", "b/b"]
        for results, gone in (([result("a/a")], 0), (map(result, planned), 1)):
            verdict = gate.judge(list(results), known, planned)
            self.assertEqual(len(verdict["gone"]), gone)

    def test_an_entry_for_every_repo_goes_when_only_known_repos_were_not_compared(self):
        error = {"class": "gate error", "command": "lint", "detail": gate.NO_BASELINE}
        known = [{**LOST, "issue": 7}, {**error, "repo": "b/b", "reason": "slow"}]
        verdict = gate.judge(
            [result("a/a"), result("b/b", error)], known, ["a/a", "b/b"]
        )
        self.assertEqual([entry["class"] for entry in verdict["gone"]], [LOST["class"]])

    def test_a_command_that_was_not_compared_keeps_only_its_own_entries(self):
        known = [
            {"repo": "a/a", **LOST, "command": command, "issue": 7}
            for command in ("check", "lint")
        ]
        error = {"class": "gate error", "command": "lint", "detail": gate.NO_BASELINE}
        verdict = gate.judge([result("a/a", error)], known, ["a/a"])
        self.assertEqual([entry["command"] for entry in verdict["gone"]], ["check"])

    def test_a_known_failure_of_some_repos_covers_no_other_repo(self):
        known = [{**LOST, "repos": ["a/a", "b/b"], "reason": "unread before"}]
        swept = [result("a/a", LOST), result("c/c", LOST)]
        verdict = gate.judge(swept, known, ["a/a", "c/c"])
        self.assertEqual([row["repo"] for row in verdict["new"]], ["c/c"])
        self.assertEqual([row["repo"] for row in verdict["known"]], ["a/a"])
        self.assertEqual(verdict["gone"], [])
        self.assertEqual(gate.judge([result("c/c")], known, ["c/c"])["gone"], [])
        verdict = gate.judge([result("a/a")], known, ["a/a"])
        self.assertIn("- a/a, b/b: lost finding in `lint`", gate.markdown(verdict))

    def test_an_entry_with_too_low_a_count_is_not_called_outdated(self):
        known = [{"repo": "a/a", **LOST, "count": 2, "issue": 7}]
        lost = {**LOST, "count": 3, "detail": "3 lost: a.py:1"}
        verdict = gate.judge([result("a/a", lost)], known, ["a/a"])
        self.assertEqual((verdict["gone"], verdict["fewer"]), ([], []))
        self.assertEqual(
            [row["detail"] for row in verdict["new"]], ["3 lost: a.py:1 (2 are known)"]
        )

    def test_an_entry_for_some_repos_names_the_ones_that_did_not_need_it(self):
        planned = ["a/a", "b/b", "c/c"]
        known = [{**LOST, "repos": planned, "reason": "read wrong before"}]
        verdict = gate.judge([result("a/a", LOST), result("b/b")], known, planned)
        self.assertEqual([entry["repos"] for entry in verdict["gone"]], [["b/b"]])
        self.assertIn("- b/b: lost finding in `lint`, F401", gate.markdown(verdict))

    def test_an_entry_names_the_folders_and_tools_that_did_not_need_it(self):
        failed = {"class": "tool failure", "command": "lint"}
        known = [
            {**LOST, "folders": ["vendor", "deps"], "issue": 7},
            {"repo": "a/a", **failed, "tools": ["buf", "ktlint"], "issue": 8},
        ]
        broken = {**failed, "tools": ["buf", "pmd"], "messages": ["b", "p"]}
        swept = [result("a/a", {**LOST, "folder": "deps"}, broken)]
        verdict = gate.judge(swept, known, ["a/a"])
        self.assertEqual([row["tools"] for row in verdict["new"]], [["pmd"]])
        self.assertEqual(
            [(entry["only"], entry[entry["only"]]) for entry in verdict["gone"]],
            [("folders", ["vendor"]), ("tools", ["ktlint"])],
        )
        self.assertIn("\n  - ktlint\n", gate.markdown(verdict))

    def test_an_entry_stays_while_its_command_did_not_finish(self):
        broken = {"class": "tool failure", "command": "lint", "detail": ""}
        known = [{"repo": "a/a", **broken, "tools": ["buf"], "issue": 7}]
        for kind, command, gone in (
            ("timeout", "lint", 0),
            ("memory limit", "lint (second run)", 0),
            ("signal 9", "lint", 0),
            ("repo budget", "sweep", 0),
            ("download failed", "gate", 0),
            ("timeout", "fmt", 1),
            ("high memory", "lint", 1),
        ):
            failure = {"class": kind, "command": command, "detail": ""}
            verdict = gate.judge([result("a/a", failure)], known, ["a/a"])
            self.assertEqual(len(verdict["gone"]), gone, (kind, command))

    def test_an_entry_that_was_not_needed_is_a_warning_and_no_failure(self):
        known = [
            {"repo": "a/a", **LOST, "issue": 7},
            {"repo": "a/a", **PANIC, "issue": 8},
            {"repo": "b/b", **LOST, "count": 3, "issue": 9},
        ]
        swept = [result("a/a", LOST), result("b/b", {**LOST, "count": 1})]
        repos = [{"name": "a/a"}, {"name": "b/b"}]
        arguments = argparse.Namespace(manifest="eval/repos.toml", results="results")
        for environment, warned in (({"GITHUB_ACTIONS": "true"}, 1), ({}, 0)):
            out, err = io.StringIO(), io.StringIO()
            with (
                mock.patch.dict(gate.os.environ, environment, clear=True),
                mock.patch.object(gate, "load", return_value=(repos, known)),
                mock.patch.object(gate.sweep, "load_results", return_value=swept),
                contextlib.redirect_stdout(out),
                contextlib.redirect_stderr(err),
            ):
                self.assertEqual(gate.cmd_report(arguments), 0)
            self.assertIn(
                "Warning: known failures that this run did not", out.getvalue()
            )
            self.assertIn("- a/a: panic in `fmt`, #8", out.getvalue())
            self.assertIn("Warning: known failures with fewer", out.getvalue())
            self.assertEqual(err.getvalue().count("::warning title="), warned)
            self.assertEqual("2 entries of eval/wide.toml" in err.getvalue(), warned)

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
                "fewer": [],
            }
        )
        self.assertIn("| a/a | lost finding | `lint` | F401 1 lost |", text)
        self.assertIn("| b/b: panic | `fmt` | #8 |", text)

    def test_a_known_failure_can_give_a_reason_in_place_of_an_issue(self):
        known = [{"repo": "a/a", **PANIC, "reason": "a repo | of its own"}]
        verdict = gate.judge([result("a/a", PANIC)], known, ["a/a", "b/b"])
        self.assertIn(
            "| a/a: panic | `fmt` | a repo \\| of its own |", gate.markdown(verdict)
        )
        verdict = gate.judge([result("a/a")], known, ["a/a"])
        self.assertIn(
            "- a/a: panic in `fmt`, a repo | of its own", gate.markdown(verdict)
        )

    def test_a_known_failure_of_files_covers_no_other_file(self):
        failure = {"class": "tool failure", "command": "lint"}
        known = [{**failure, "files": ["db/a.sql", "b c.sql"], "reason": "templates"}]

        def new(*messages):
            found = result("a/a", {**failure, "messages": list(messages)})
            return len(gate.judge([found], known, ["a/a"])["new"])

        first = "sqruff could not lint db/a.sql: it could not be parsed"
        second = "sqruff could not lint b c.sql: it could not be parsed"
        self.assertEqual(new(first, second), 0)
        self.assertEqual(new(first), 0)
        again = {**failure, "command": "lint (second run)", "messages": [first]}
        both = gate.judge([result("a/a", again)], known, ["a/a"])
        self.assertEqual(both["new"], [])
        self.assertEqual(new(first, first.replace("db/a", "db/b")), 1)
        self.assertEqual(new(first.replace("db/", "old/db/")), 1)
        known[0]["files"] = ["db/*.sql"]
        self.assertEqual(new(first, first.replace("db/a", "db/old/b")), 0)
        self.assertEqual(new(first.replace("db/", "old/db/")), 1)
        self.assertEqual(new(first.replace(".sql", ".sqlx")), 1)
        self.assertEqual(new(), 1)

    def test_a_known_failure_covers_only_its_message_and_names_files_that_work_again(
        self,
    ):
        failure = {"class": "tool failure", "command": "lint"}
        entry = {
            **failure,
            "repo": "a/a",
            "files": ["a.sql", "b.sql"],
            "message": "could not be parsed",
            "reason": "templates",
        }

        def judged(message):
            found = result("a/a", {**failure, "messages": [message]})
            return gate.judge([found], [entry], ["a/a"])

        crash = judged("sqruff could not lint a.sql: the fix loop failed")
        self.assertEqual(len(crash["new"]), 1)
        parse = judged("sqruff could not lint a.sql: it could not be parsed")
        self.assertEqual(parse["new"], [])
        self.assertEqual([known["files"] for known in parse["gone"]], [["b.sql"]])
        self.assertIn("  - b.sql", gate.markdown(parse))

    def test_a_known_failure_leaves_the_messages_of_other_tools_as_new(self):
        failure = {"class": "tool failure", "command": "lint", "detail": "both"}
        entry = {**failure, "files": ["a.sql"], "reason": "templates"}
        parse = "sqruff could not lint a.sql: it could not be parsed"
        clippy = "cargo clippy failed in core: no network"
        found = result("a/a", {**failure, "messages": [clippy, parse]})
        verdict = gate.judge([found], [entry], ["a/a"])
        self.assertEqual([row["messages"] for row in verdict["new"]], [[clippy]])
        self.assertEqual([row["detail"] for row in verdict["new"]], [clippy])
        self.assertEqual([row["messages"] for row in verdict["known"]], [[parse]])
        self.assertEqual(verdict["gone"], [])


class ManifestTest(unittest.TestCase):
    def test_the_known_list_of_the_wide_manifest_is_in_its_own_file(self):
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as folder:
            manifest = Path(folder) / "repos.toml"
            manifest.write_text('[[repo]]\nname = "a/a"\n')
            (Path(folder) / "wide.toml").write_text(
                '[[known]]\nrepo = "a/a"\nclass = "panic"\nreason = "r"\n'
            )
            repos, known = gate.load(manifest)
        self.assertEqual([repo["name"] for repo in repos], ["a/a"])
        self.assertEqual([entry["reason"] for entry in known], ["r"])

    def test_shards_cover_every_repo_once(self):
        repos, _ = gate.load()
        names = [repo["name"] for n in range(1, 5) for repo in gate.shard(repos, n, 4)]
        self.assertEqual(sorted(names), sorted(repo["name"] for repo in repos))
        self.assertEqual(len(set(names)), len(names))

    def test_a_shard_that_does_not_exist_is_refused(self):
        for index in (0, 5):
            with self.assertRaisesRegex(SystemExit, f"no shard {index} of 4"):
                gate.shard(gate.load()[0], index, 4)

    def test_two_slow_repos_do_not_share_a_shard(self):
        repos = [{"name": name, "seconds": seconds} for name, seconds in SLOW]
        for index in (1, 2):
            names = [repo["name"] for repo in gate.shard(repos, index, 2)]
            self.assertEqual(sum(name.startswith("slow/") for name in names), 1)

    def test_every_repo_is_pinned_and_every_known_failure_has_an_issue(self):
        repos, known = gate.load()
        for repo in repos:
            self.assertRegex(repo["commit"], r"^[0-9a-f]{40}$")
            self.assertEqual(repo["url"], f"https://github.com/{repo['name']}")
        names = {repo["name"] for repo in repos}
        for entry in known:
            self.assertIn(entry.get("repo"), {None, *names})
            self.assertIsInstance(entry["issue"], int)
            self.assertTrue(entry["reason"])
            if entry["class"] == "lost finding":
                self.assertGreater(entry["count"], 0)


class CompareTest(unittest.TestCase):
    def test_a_lost_finding_says_how_many_were_lost(self):
        found = collections.Counter({("F401", "a.py", 1): 1, ("F401", "b.py", 2): 2})
        empty = {command: collections.Counter() for command in gate.COMPARED}
        with mock.patch.object(
            gate, "collect", side_effect=[{**empty, "lint": found}, empty]
        ):
            failures = gate.compare("any", "old", "new")
        self.assertEqual([failure["count"] for failure in failures], [3])

    def test_a_lost_finding_in_a_known_folder_is_judged_apart(self):
        rows = [("F401", path, 1) for path in ("3rdparty/a.py", "b.py", "3rdparty")]
        rows.append(("F401", "a/3rdparty/c/d.py", 1))
        empty = {command: collections.Counter() for command in gate.COMPARED}
        with mock.patch.object(
            gate,
            "collect",
            side_effect=[{**empty, "lint": collections.Counter(rows)}, empty],
        ):
            failures = gate.compare("any", "old", "new", {"3rdparty"})
        self.assertEqual(
            {(row.get("folder"), row["count"]) for row in failures},
            {("3rdparty", 2), (None, 2)},
        )
        entry = {"class": "lost finding", "command": "lint", "issue": 7}
        skipped = {**entry, "folders": ["3rdparty"]}
        plain = {**entry, "rule": "F401", "count": 2}
        for known, new in (
            ([skipped], [None]),
            ([plain], ["3rdparty"]),
            ([plain, skipped], []),
            ([{**skipped, "command": "check"}, plain], ["3rdparty"]),
        ):
            verdict = gate.judge([result("a/a", *failures)], known, ["a/a"])
            self.assertEqual([row.get("folder") for row in verdict["new"]], new)

    def test_a_command_past_a_limit_leaves_the_others_compared(self):
        def answers(limit):
            def answer(command, *_):
                row = {"rule": "secrets", "path": "a.py", "line": 1}
                rows = [row] if command[0] == "old" else []
                stopped = {"timed_out": False, "memory_killed": None}
                if command[1] == "lint":
                    stopped |= limit
                report = gate.json.dumps({"diagnostics": rows}).encode()
                return {**stopped, "stdout": report}

            return answer

        for limit in ({"timed_out": True}, {"memory_killed": 12494}):
            with mock.patch.object(gate.sweep, "execute", side_effect=answers(limit)):
                failures = gate.compare("any", "old", "new")
            self.assertEqual(
                {(row["class"], row["command"], row.get("rule")) for row in failures},
                {
                    ("lost finding", "check", "secrets"),
                    ("lost finding", "spell", "secrets"),
                    ("gate error", "lint", None),
                    ("lost finding", "lint", None),
                },
            )
            entry = {"repo": "a/a", "class": "gate error", "command": "lint"}
            known = [{**entry, "reason": "The last release needs too much"}]
            verdict = gate.judge([result("a/a", *failures)], known, ["a/a"])
            self.assertEqual([row["command"] for row in verdict["known"]], ["lint"])
            self.assertEqual(len(verdict["new"]), 3)

    def test_a_build_without_a_report_fails_even_when_the_last_release_has_none(self):
        empty = {command: collections.Counter() for command in gate.COMPARED}
        neither = {**empty, "lint": None}
        with mock.patch.object(gate, "collect", side_effect=[neither, neither]):
            failures = gate.compare("any", "old", "new")
        self.assertEqual(
            [(row["class"], row["detail"]) for row in failures],
            [("gate error", gate.NO_BASELINE), ("lost finding", gate.UNREADABLE)],
        )

    def test_a_last_release_without_a_report_is_a_failure(self):
        empty = {command: collections.Counter() for command in gate.COMPARED}
        with mock.patch.object(
            gate, "collect", side_effect=[{**empty, "lint": None}, empty]
        ):
            failures = gate.compare("any", "old", "new")
        entry = {"repo": "a/a", **LOST, "command": "lint", "issue": 7}
        verdict = gate.judge([result("a/a", *failures)], [entry], ["a/a"])
        self.assertEqual([row["class"] for row in verdict["new"]], ["gate error"])
        self.assertEqual(verdict["gone"], [])


class RunTest(unittest.TestCase):
    def test_a_repo_that_breaks_the_gate_is_a_failure_and_the_shard_goes_on(self):
        import contextlib
        import io
        import json
        import tempfile
        from pathlib import Path
        from types import SimpleNamespace

        repos = [
            {"name": "a/broken", "url": "u", "commit": "1"},
            {"name": "b/fine", "url": "u", "commit": "2"},
        ]

        def check(repo, baseline, folders, downloads):
            self.assertTrue(downloads)
            if repo["name"] == "a/broken":
                raise subprocess.TimeoutExpired(["rasp", "lint"], 600)
            return []

        with tempfile.TemporaryDirectory() as out:
            args = SimpleNamespace(
                manifest="any.toml",
                shard="1/1",
                only=None,
                out=out,
                baseline="old",
                online=True,
                minutes=float("inf"),
            )
            with (
                mock.patch.object(gate, "load", return_value=(repos, [])) as load,
                mock.patch.object(gate, "check", side_effect=check),
            ):
                printed = io.StringIO()
                with contextlib.redirect_stdout(printed):
                    gate.cmd_run(args)
            self.assertEqual(
                printed.getvalue(), "a/broken: gate error\nb/fine: 0 failures\n"
            )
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

    def test_a_download_that_did_not_finish_is_a_failure(self):
        lost = "go mod download: TimeoutExpired"
        (failure,) = gate.unreached([lost, "cargo fetch: no such crate"])
        self.assertEqual(failure["class"], "download failed")
        self.assertEqual(failure["detail"], lost)
        self.assertEqual(gate.unreached(["cargo fetch: no such crate"]), [])

    def test_repos_left_when_the_time_ran_out_are_failures(self):
        import json
        import tempfile
        from pathlib import Path
        from types import SimpleNamespace
        from unittest import mock

        repos = [{"name": "a/left", "url": "u", "commit": "1"}]
        with tempfile.TemporaryDirectory() as out:
            args = SimpleNamespace(
                manifest="any.toml",
                shard="1/1",
                only=None,
                out=out,
                baseline="old",
                online=True,
                minutes=-1,
            )
            with (
                mock.patch.object(gate, "load", return_value=(repos, [])),
                mock.patch.object(gate, "check") as check,
            ):
                gate.cmd_run(args)
            check.assert_not_called()
            (left,) = Path(out).glob("*.json")
            (failure,) = json.loads(left.read_text())["failures"]
        self.assertEqual(failure["class"], "gate error")
        self.assertIn("not checked", failure["detail"])

    def test_a_known_entry_says_why(self):
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "gate.toml"
            path.write_text('repo = []\n[[known]]\nclass = "panic"\n')
            with self.assertRaisesRegex(ValueError, "no reason"):
                gate.load(path)

    def test_the_wide_manifest_has_every_repo_pinned(self):
        from pathlib import Path

        repos, known = gate.load(Path(gate.__file__).with_name("repos.toml"))
        self.assertGreater(len(repos), 1000)
        names = {repo["name"] for repo in repos}
        self.assertTrue(known)
        self.assertEqual(len({str(entry) for entry in known}), len(known))
        for entry in known:
            self.assertLessEqual(
                {entry.get("repo"), *entry.get("repos", [])}, {None, *names}
            )
            self.assertTrue(entry.get("reason"), entry)
            if entry["class"] in ("tool failure", "high memory"):
                self.assertTrue(entry.get("message"), entry)
            if entry["class"] == "tool failure":
                self.assertTrue(entry.get("tools"), entry)
                self.assertNotRegex(
                    entry.get("message", ""),
                    r"^(go vet|clippy|rubocop) could not lint\s*$",
                )
            if entry["class"] == "lost finding" and "folders" not in entry:
                self.assertIsInstance(entry.get("count"), int, entry)
        unlike = dict.fromkeys(("count", "files", "issue", "reason"))
        keys = [json.dumps({**entry, **unlike}) for entry in known]
        self.assertEqual(len(set(keys)), len(keys))
        lost = [
            (repo, entry["command"], entry.get("rule"))
            for entry in known
            if entry["class"] == "lost finding"
            for repo in entry.get("repos", [entry.get("repo")])
        ]
        self.assertEqual(len(set(lost)), len(lost))
        self.assertTrue(all(len(repo["commit"]) == 40 for repo in repos))
        self.assertEqual(len({repo["name"] for repo in repos}), len(repos))


if __name__ == "__main__":
    unittest.main()
