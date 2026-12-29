import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

import sweep

WORKFLOW = """name: ci
on: push
jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: 22
      - run: npm ci
      - run: npx prettier --check .
      - name: Lint
        run: npm run lint
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/setup-python@v5
      - run: pip install -e .
      - run: ruff check . && mypy src
"""


@unittest.skipUnless(sys.platform == "linux", "reads /proc")
class OrphanTest(unittest.TestCase):
    def test_a_child_that_already_exited_is_not_running(self):
        finished = subprocess.Popen([sys.executable, "-c", ""])
        lingering = subprocess.Popen(
            [sys.executable, "-c", "import time; print(flush=True); time.sleep(30)"],
            stdout=subprocess.PIPE,
        )
        self.assertEqual(lingering.stdout.readline(), b"\n")
        os.waitid(os.P_PID, finished.pid, os.WEXITED | os.WNOWAIT)
        found = {pid: command for pid, command in sweep.adopted()}
        self.assertIsNone(found[finished.pid])
        self.assertIn("time.sleep", found[lingering.pid])
        lingering.kill()
        lingering.communicate()
        finished.wait()


class InventoryTest(unittest.TestCase):
    def test_workflows_count_jobs_steps_and_tools(self):
        with tempfile.TemporaryDirectory() as root:
            workflow = Path(root, ".github", "workflows", "ci.yml")
            workflow.parent.mkdir(parents=True)
            workflow.write_text(WORKFLOW)
            ci = sweep.ci_inventory([workflow])
        self.assertEqual(ci["jobs"], 2)
        self.assertEqual(ci["steps"], 8)
        self.assertEqual(ci["setup_steps"], 2)
        self.assertEqual(ci["install_steps"], 2)
        self.assertEqual(ci["quality_steps"], 3)
        self.assertEqual(
            ci["tools"], {"eslint": 1, "mypy": 1, "prettier": 1, "ruff": 1}
        )

    def test_configs_dev_tools_and_hook_managers(self):
        with tempfile.TemporaryDirectory() as root:
            Path(root, ".husky").mkdir()
            Path(root, ".editorconfig").write_text("root = true\n")
            Path(root, "package.json").write_text(
                '{"prettier": {}, "devDependencies": {"eslint": "9", "react": "19"}}'
            )
            Path(root, "pyproject.toml").write_text(
                '[tool.ruff]\nline-length = 100\n[dependency-groups]\ndev = ["ruff>=0.5", "pytest"]\n'
            )
            found = sweep.inventory(Path(root))
        self.assertEqual(
            sorted(found["configs"]), ["editorconfig", "husky", "prettier", "ruff"]
        )
        self.assertEqual(found["hook_managers"], ["husky"])
        self.assertEqual(found["dev_tools"], {"js": ["eslint"], "py": ["ruff"]})


class FindingsTest(unittest.TestCase):
    def test_rules_are_counted_from_json_diagnostics(self):
        data = {"diagnostics": [{"rule": "a"}, {"rule": "b"}, {"rule": "a"}]}
        self.assertEqual(sweep.count_rules(data), {"a": 2, "b": 1})
        self.assertIsNone(sweep.count_rules([]))

    def test_deadcode_kinds_cover_both_report_shapes(self):
        data = {
            "python": [{"kind": "function"}, {"kind": "import"}, {"kind": "function"}],
            "js": {"issues": [{"exports": [1, 2], "types": []}], "files": ["a.ts"]},
        }
        self.assertEqual(
            sweep.deadcode_kinds(data),
            {"js:exports": 2, "js:files": 1, "python:function": 2, "python:import": 1},
        )

    def test_long_reports_that_differ_are_compared_at_once(self):
        first = [f'"line": {number % 200}' for number in range(400_000)]
        second = [*first[:1000], '"line": "new"', *first[200_100:]]
        started = time.process_time()
        found = sweep.difference("\n".join(first).encode(), "\n".join(second).encode())
        self.assertLess(time.process_time() - started, 5)
        self.assertIn('-"line": 0', found)

    def test_volatile_timings_do_not_break_determinism(self):
        first = b'{"durationMs": 12.5, "diagnostics": []}\nScanned 10 files in 31ms\n'
        second = b'{"durationMs": 9.1, "diagnostics": []}\nScanned 10 files in 1.2s\n'
        self.assertEqual(sweep.difference(first, second), [])
        self.assertTrue(sweep.difference(first, first.replace(b"[]", b"[1]")))

    def test_a_line_that_only_one_run_prints_is_the_whole_difference(self):
        lines = [b"line %d\n" % number for number in range(5000)]
        shorter = b"".join(lines[:20] + lines[21:])
        self.assertEqual(
            sweep.difference(b"".join(lines), shorter)[:2],
            ["@@ -1 +0,0 @@", "-line 20"],
        )
        self.assertEqual(
            sweep.difference(shorter, shorter + b"last\n"), ["@@ -0,0 +1 @@", "+last"]
        )
        self.assertEqual(sweep.difference(shorter, shorter + b"\n"), [])

    def test_a_change_of_whitespace_does_not_hide_a_later_one(self):
        lines = [b"line %d\n" % number for number in range(5000)]
        moved = [*lines[:5], b"\n", *lines[5:3000], b"lost\n", *lines[3001:]]
        self.assertTrue(sweep.difference(b"".join(lines), b"".join(moved)))
        for first, second in [
            (b"a\n  b\nc", b"a\nb\nc"),
            (b"a\r\nb", b"a\nb"),
            (b"a\n\nb", b"a\nb"),
            (b"a \nb", b"a\nb"),
        ]:
            self.assertTrue(sweep.difference(first, second), first)

    def test_a_finding_keeps_its_place_and_not_its_text(self):
        report = {
            "failed": [{"tool": "x", "message": "\u00e9t\u00e9"}],
            "diagnostics": [
                {"rule": "a", "path": "\u65e5.py", "line": 3, "message": "m" * 99}
            ],
        }
        output = json.dumps(report, ensure_ascii=False).encode()
        self.assertEqual(
            sweep.parse_json(b"noise\n" + output),
            {
                "failed": report["failed"],
                "diagnostics": [{"rule": "a", "path": "\u65e5.py", "line": 3}],
            },
        )
        self.assertEqual(
            sweep.parse_json(json.dumps(report).encode())["failed"], report["failed"]
        )


class OutcomeTest(unittest.TestCase):
    def result(self, **changes):
        base = {
            "exit": 0,
            "seconds": 1.0,
            "peak_rss_mb": 50.0,
            "timed_out": False,
            "stopped_by_budget": False,
            "orphans": [],
            "stdout": b"",
            "stderr": "",
        }
        return {**base, **changes}

    def test_documented_exits_pass(self):
        self.assertNotIn("classes", sweep.outcome("check", self.result(exit=1)))

    def test_each_failure_class_is_named(self):
        cases = [
            (
                self.result(exit=101, stderr="thread 'main' panicked at src/x.rs"),
                ["panic"],
            ),
            (
                self.result(exit=-6, stderr="thread 'main' panicked at src/x.rs"),
                ["panic"],
            ),
            (self.result(timed_out=True, exit=-9), ["timeout"]),
            (self.result(exit=2, stderr="rasp: boom"), ["error exit"]),
            (self.result(exit=1), ["exit 1"]),
            (self.result(orphans=["node prettier"]), ["orphan"]),
            (self.result(peak_rss_mb=4096.0), ["high memory"]),
        ]
        for result, classes in cases:
            self.assertEqual(sweep.outcome("files", result)["classes"], classes)

    def test_a_child_tool_panic_is_recorded_without_calling_rasp_crashed(self):
        result = self.result(
            exit=2,
            stdout=(
                "failed tests/ui/x.rs  rustfmt failed\n"
                "✗ formatted 0 files, 1 file could not be formatted\n"
            ).encode(),
            stderr="thread 'main' panicked at src/tools/rustfmt/src/lib.rs:1:1:\nboom\n",
        )
        record = sweep.outcome("fmt", result)
        self.assertNotIn("classes", record)
        self.assertEqual(record["unformattable"], ["tests/ui/x.rs"])
        self.assertEqual(
            record["tool_panic"],
            "thread 'main' panicked at src/tools/rustfmt/src/lib.rs:1:1:",
        )

    def test_a_file_rasp_cannot_parse_is_not_an_error_exit(self):
        text = self.result(
            exit=2,
            stdout=(
                "formatted a.js  +1 -1\nfailed stream.json  Expected `,` at 1:3\n"
                "✗ formatted 1 file, 2 files could not be formatted\n"
            ).encode(),
            stderr="error: Failed to parse bad.py:1:7: Simple statements\n",
        )
        record = sweep.outcome("fmt", text)
        self.assertNotIn("classes", record)
        self.assertEqual(record["unformattable"], ["bad.py", "stream.json"])
        report = self.result(
            exit=2,
            stdout=b'[{"code": "failed-to-format", "filename": "/r/stream.json"}]',
            stderr="error: stream.json: Expected `,` at 1:3\n",
        )
        self.assertEqual(
            sweep.outcome("fmt --check", report)["unformattable"], ["/r/stream.json"]
        )
        wrapped = self.result(
            exit=2,
            stdout=b'{"diagnostics": [{"code": "failed-to-format", "filename": "/r/a.ts"}], "skipped": []}',
        )
        self.assertEqual(
            sweep.outcome("fmt --check", wrapped)["unformattable"], ["/r/a.ts"]
        )
        python = self.result(
            exit=2, stdout=b'[{"code": "invalid-syntax", "filename": "/r/bad.py"}]'
        )
        self.assertEqual(
            sweep.outcome("fmt --check", python)["unformattable"], ["/r/bad.py"]
        )
        other = self.result(
            exit=2, stdout=b'[{"code": "unformatted", "filename": "/r/a.py"}]'
        )
        self.assertEqual(sweep.outcome("fmt --check", other)["classes"], ["error exit"])
        crash = self.result(
            exit=2, stdout=b"failed x.json  bad\n", stderr="rasp: cannot read config\n"
        )
        self.assertEqual(sweep.outcome("fmt", crash)["classes"], ["error exit"])

    def test_code_that_fmt_left_because_it_does_not_parse_is_not_an_error_exit(self):
        stderr = (
            "warning: a.svelte holds code that does not parse, so that code stays as written\n"
            "warning: my b.sql could not be parsed as ansi SQL at line 1, so it was left unformatted\n"
            "warning: the same holds for 11 more files; `rasp fmt --check` names each\n"
            "warning: m.mdx is not safe to format: MDX cannot read it: line 3: Unexpected end\n"
            "note: no SQL dialect is set, so rasp tried ansi and could not read them\n"
        )
        record = sweep.outcome("fmt", self.result(exit=2, stderr=stderr))
        self.assertNotIn("classes", record)
        self.assertEqual(record["unformattable"], ["a.svelte", "m.mdx", "my b.sql"])
        for other in (
            stderr + "rasp: cannot write ok.sql\n",
            "error: boom\n" + stderr,
            "warning: a.ts contains a NUL byte, so it was left unformatted\n",
        ):
            record = sweep.outcome("fmt", self.result(exit=2, stderr=other))
            self.assertEqual(record["classes"], ["error exit"], other)

    def test_an_exit_code_comes_with_every_reason_that_rasp_gave(self):
        stderr = (
            "warning: a.kt contains a NUL byte, so it was left unformatted\n"
            "rasp: 2 files were not checked: 1 contains a NUL byte, 1 holds code\n"
            "  a.kt: contains a NUL byte\n"
            "  p.html: holds code\n"
            "to leave a file out, list it in `exclude`\n"
            "note: not changed, because they are lockfiles: a.lock\n"
            "note: to leave these files out, list them\n"
            "rasp: cannot check b.py: Expected a statement\n"
            "  no reason of its own\n"
            "rasp: boom\n"
        )
        record = sweep.outcome("fmt --check", self.result(exit=2, stderr=stderr))
        self.assertEqual(
            record["reasons"],
            [
                "a.kt: contains a NUL byte",
                "p.html: holds code",
                "not changed, because they are lockfiles: a.lock",
                "b.py: Expected a statement",
                "rasp: boom",
            ],
        )
        self.assertNotIn("reasons", sweep.outcome("files", self.result(stderr=stderr)))

    def test_summary_groups_failures_by_class_and_command(self):
        def repo(name, failures):
            return {
                "name": name,
                "failures": failures,
                "inventory": {
                    "configs": {},
                    "hook_managers": [],
                    "dev_tools": {"js": [], "py": []},
                    "ci": {
                        "workflows": 0,
                        "steps": 0,
                        "quality_steps": 0,
                        "setup_steps": 0,
                        "install_steps": 0,
                        "tools": {},
                    },
                },
                "findings": {
                    "check": {"r": 1},
                    "lint": None,
                    "deadcode": None,
                    "fmt": {"files": 3, "rewritten": 1},
                },
                "stability": {
                    "commands": {
                        "fmt --check": {"unformattable": ["x.json"]}
                        if name == "a/b"
                        else {}
                    }
                },
            }

        data = sweep.summary(
            [repo("a/b", [{"class": "panic", "command": "lint"}]), repo("c/d", [])]
        )
        self.assertEqual(data["stability"], {"panic": {"lint": ["a/b"]}})
        self.assertEqual(data["clean_repos"], 1)
        self.assertEqual(data["findings"]["check_rules"], {"r": 2})
        self.assertEqual(data["unformattable"], {"a/b": ["x.json"]})
        self.assertIn("| panic | `lint` | a/b | 1 |", sweep.markdown(data))
        self.assertIn("a/b (1)", sweep.markdown(data))


class BudgetTest(unittest.TestCase):
    def setUp(self):
        self.saved = sweep.TIMEOUT_S, sweep.DEADLINE[0]

    def tearDown(self):
        sweep.TIMEOUT_S, sweep.DEADLINE[0] = self.saved

    def run_shell(self, script):
        with tempfile.TemporaryDirectory() as root:
            marker = Path(root, "alive")
            command = ["sh", "-c", script.replace("MARKER", str(marker))]
            result = sweep.execute(command, root, dict(os.environ), track_orphans=False)
            time.sleep(1.5)
            return result, marker.exists()

    def test_a_command_over_its_limit_is_a_timeout_and_its_group_is_killed(self):
        sweep.TIMEOUT_S = 1
        sweep.DEADLINE[0] = float("inf")
        result, survived = self.run_shell("(sleep 1.2; touch MARKER) & sleep 30")
        self.assertTrue(result["timed_out"])
        self.assertFalse(survived)
        self.assertEqual(sweep.outcome("files", result)["classes"], ["timeout"])

    def test_a_timed_out_command_gets_a_grace_period_and_survivors_are_orphans(self):
        saved = sweep.GRACE_S
        sweep.GRACE_S = 1
        try:
            sweep.TIMEOUT_S = 1
            sweep.DEADLINE[0] = float("inf")
            polite, _ = self.run_shell("sleep 30")
            stubborn, _ = self.run_shell("trap '' TERM; sleep 30; true")
        finally:
            sweep.GRACE_S = saved
        self.assertTrue(polite["timed_out"])
        self.assertFalse(polite["orphans"])
        self.assertTrue(stubborn["timed_out"])
        self.assertIn("sleep 30", " ".join(stubborn["orphans"]))
        self.assertEqual(
            sweep.outcome("files", stubborn)["classes"], ["timeout", "orphan"]
        )

    def test_the_repo_budget_stops_a_command_and_skips_the_rest(self):
        sweep.TIMEOUT_S = 600
        sweep.DEADLINE[0] = time.monotonic() + 1
        result, _ = self.run_shell("sleep 30")
        self.assertTrue(result["stopped_by_budget"])
        self.assertNotIn("classes", sweep.outcome("files", result))
        self.assertIsNone(sweep.execute(["true"], ".", dict(os.environ), False))
        self.assertEqual(sweep.outcome("files", None), {"skipped": "repo budget"})


class WatchdogTest(unittest.TestCase):
    def setUp(self):
        self.saved = sweep.MEMORY_LIMIT_MB, sweep.TIMEOUT_S, sweep.DEADLINE[0]
        sweep.TIMEOUT_S = 60
        sweep.DEADLINE[0] = float("inf")

    def tearDown(self):
        sweep.MEMORY_LIMIT_MB, sweep.TIMEOUT_S, sweep.DEADLINE[0] = self.saved

    def grow(self, megabytes):
        script = (
            f"import time; block = bytearray({megabytes} * 1024 * 1024); "
            "block[::4096] = b'x' * len(block[::4096]); time.sleep(5)"
        )
        with tempfile.TemporaryDirectory() as root:
            return sweep.execute(
                ["sh", "-c", f'python3 -c "{script}"; true'],
                root,
                dict(os.environ),
                track_orphans=False,
            )

    def test_a_tree_over_the_memory_limit_is_killed_and_its_heaviest_process_named(
        self,
    ):
        sweep.MEMORY_LIMIT_MB = 100
        start = time.monotonic()
        result = self.grow(300)
        self.assertLess(time.monotonic() - start, 4)
        self.assertGreater(result["memory_killed"], 100)
        self.assertIn("bytearray(300", result["heaviest"]["command"])
        record = sweep.outcome("lint", result)
        self.assertEqual(record["classes"], ["memory limit"])
        self.assertEqual(record["heaviest"], result["heaviest"])
        self.assertFalse(sweep.usable(result))

    def test_a_tree_under_the_limit_runs_to_the_end(self):
        sweep.MEMORY_LIMIT_MB = 4096
        result = self.grow(50)
        self.assertIsNone(result["memory_killed"])
        self.assertEqual(result["exit"], 0)
        self.assertGreater(result["heaviest"]["mb"], 40)
        self.assertNotIn("heaviest", sweep.outcome("lint", result))


class ToolFailureTest(unittest.TestCase):
    def test_engines_that_could_not_run_are_recorded_with_their_messages(self):
        stdout = (
            b'{"summary": {"complete": false}, "failed": [{"tool": "clang-tidy", '
            b'"problem": "failed", "message": "clang-tidy exited with signal 9"}], '
            b'"diagnostics": []}'
        )
        result = {
            "exit": 1,
            "seconds": 1.0,
            "peak_rss_mb": 10.0,
            "rss_source": "time",
            "orphans": None,
            "timed_out": False,
            "stopped_by_budget": False,
            "stdout": stdout,
            "stderr": "",
        }
        record = sweep.outcome("lint", result)
        self.assertEqual(record["classes"], ["tool failure"])
        failed = sweep.outcome("lint", {**result, "exit": 2})
        self.assertEqual(failed["classes"], ["tool failure"])
        silent = sweep.outcome("lint", {**result, "exit": 2, "stdout": b""})
        self.assertEqual(silent["classes"], ["error exit"])
        self.assertEqual(
            record["tool_failures"],
            [
                {
                    "tool": "clang-tidy",
                    "problem": "failed",
                    "message": "clang-tidy exited with signal 9",
                }
            ],
        )

    def test_every_tool_failure_is_kept_for_the_known_list(self):
        failed = [{"tool": "sqruff", "message": f"{i}.sql"} for i in range(30)]
        failed.append({"tool": "rubocop", "message": "the last one"})
        kept = sweep.tool_failures({"stdout": json.dumps({"failed": failed}).encode()})
        self.assertEqual(len(kept), 31)
        self.assertEqual(kept[-1]["message"], "the last one")


class PeakMemoryTest(unittest.TestCase):
    def test_gnu_time_reports_are_read_after_a_failing_exit(self):
        with tempfile.TemporaryDirectory() as root:
            report = Path(root, "rss")
            report.write_text("Command exited with non-zero status 1\n2097152\n")
            self.assertEqual(sweep.peak_rss_mb(str(report), None), (2048.0, "time"))
            report.write_text("")
            self.assertEqual(sweep.peak_rss_mb(str(report), None), (None, "time"))


class IdempotenceTest(unittest.TestCase):
    def test_a_second_run_that_rewrites_a_file_is_not_idempotent(self):
        self.assertFalse(sweep.is_idempotent(["a.kt"], 0, 0))
        self.assertFalse(sweep.is_idempotent(["a.kt"], 1, 1))

    def test_a_check_that_fails_after_a_fmt_that_passed_is_not_idempotent(self):
        self.assertFalse(sweep.is_idempotent([], 0, 1))

    def test_files_that_rasp_leaves_alone_do_not_change_on_a_second_run(self):
        self.assertTrue(sweep.is_idempotent([], 1, 1))
        self.assertTrue(sweep.is_idempotent([], 0, 0))


class MissingTest(unittest.TestCase):
    def test_a_benchmarked_repo_without_a_sweep_is_a_failure(self):
        with tempfile.TemporaryDirectory() as root:
            planned = Path(root, "planned.json")
            planned.write_text('["a/b", "c/d"]')
            found = sweep.missing([{"name": "a/b"}], planned)
        self.assertEqual([r["name"] for r in found], ["c/d"])
        data = sweep.summary(found)
        self.assertEqual(data["stability"], {"no sweep result": {"sweep": ["c/d"]}})
        self.assertEqual(data["inventory"]["with_ci"], 0)


if __name__ == "__main__":
    unittest.main()
