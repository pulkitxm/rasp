import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ci_times
import release_times as times


def repository(folder, files):
    for name, text in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    subprocess.run(["git", "init", "-q"], cwd=folder, check=True)
    subprocess.run(["git", "add", "-A"], cwd=folder, check=True)


class Plan(unittest.TestCase):
    def setUp(self):
        self.steps = ci_times.load()

    def test_every_step_is_named_once_at_a_full_commit(self):
        keys = [(step["repo"], step["job"]) for step in self.steps]
        self.assertEqual(len(keys), len(set(keys)))
        for step in self.steps:
            self.assertRegex(step["commit"], "^[0-9a-f]{40}$")
            self.assertRegex(step["job"], r"^[\w.-]+\.ya?ml#[\w-]+$")
            self.assertIn(step["install"], ci_times.KINDS)

    def test_every_command_has_a_counterpart_or_a_reason(self):
        for step in self.steps:
            if len(step["runs"]) > len(step["rasp"]):
                self.assertTrue(step.get("merged"), step["job"])

    def test_a_job_left_out_has_a_reason_and_is_not_measured(self):
        measured = {(step["repo"], step["job"]) for step in self.steps}
        for row in ci_times.load("left_out"):
            self.assertTrue(row["reason"])
            self.assertNotIn((row["repo"], row["job"]), measured)

    def test_covers_at_least_thirty_repositories(self):
        self.assertGreaterEqual(len({step["repo"] for step in self.steps}), 30)

    def test_no_step_runs_code_of_the_repository(self):
        runs = [run for step in self.steps for run in step["runs"]]
        for run in runs:
            self.assertNotRegex(
                run,
                r"\b(?:npm|pnpm|yarn|npx|bun|make|eslint|clippy|pytest|cargo build)\b",
            )
            self.assertNotRegex(run, r"--(?:fix|write)\b")

    def test_every_tool_of_a_step_is_used_and_has_an_exact_version(self):
        for step in self.steps:
            for tool in step["tools"]:
                if tool == "rustfmt":
                    self.assertTrue(any("cargo fmt" in run for run in step["runs"]))
                    continue
                self.assertRegex(tool, r"@\d+\.\d+\.\d+$")
                name = ci_times.name_of(tool).split("/")[-1]
                self.assertTrue(any(name in run for run in step["runs"]), step)


class Commands(unittest.TestCase):
    def test_the_name_of_a_tool_keeps_its_scope(self):
        self.assertEqual(ci_times.name_of("@biomejs/biome@2.5.1"), "@biomejs/biome")
        self.assertEqual(ci_times.name_of("black@24.8.0"), "black")
        self.assertEqual(ci_times.name_of("rustfmt"), "rustfmt")

    def test_installs_the_exact_version_from_its_own_source(self):
        box = Path("/box")
        self.assertIn("black==24.8.0", ci_times.install_script("black@24.8.0", box))
        self.assertIn(
            "/v0.11.0/shellcheck-v0.11.0.",
            ci_times.install_script("shellcheck@0.11.0", box),
        )
        biome = ci_times.install_script("@biomejs/biome@2.5.1", box)
        self.assertIn("--ignore-scripts", biome)
        self.assertIn("npm ci", biome)
        self.assertIn("sha256sum -c", ci_times.install_script("rasp@0.1.6", box))

    def test_rasp_gets_the_tracked_files_of_the_pattern(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            repository(folder, {"src/a b.py": "", "src/c.js": "", "d.py": ""})
            (folder / "src/untracked.py").write_text("")
            self.assertEqual(
                ci_times.rasp_command("rasp", "lint --select E9 -- src/*.py", folder),
                "rasp lint --select E9 'src/a b.py'",
            )
            self.assertEqual(
                ci_times.rasp_command("rasp", "spell", folder), "rasp spell"
            )
            with self.assertRaises(ValueError):
                ci_times.rasp_command("rasp", "lint -- *.rb", folder)

    def test_a_failing_command_does_not_stop_the_next_one(self):
        with tempfile.TemporaryDirectory() as folder:
            command = ci_times.together(["sh -c 'exit 3'", "echo second"], Path(folder))
            done = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual((done.returncode, done.stdout), (3, "second\n"))

    def test_a_command_longer_than_one_argument_may_be_is_reported(self):
        with tempfile.TemporaryDirectory() as folder:
            said = "3 files need formatting. Scanned 3 files in 1ms"
            command = f"printf '{said}' # " + "x" * 200_000
            found = ci_times.report(
                command, folder, {"PATH": os.environ["PATH"]}, Path(folder)
            )
            self.assertEqual(found, {"exit": 0, "found": 3})


class Results(unittest.TestCase):
    def test_reads_what_rasp_reports(self):
        for output, count in [
            ("✗ 1,630 errors and 2 warnings in 117 files", 1632),
            ("✗ 238 files need formatting, 1 file could not be formatted", 238),
            ("1 file would be reformatted, 231 files already formatted", 1),
            ("✓ no problems", None),
        ]:
            self.assertEqual(ci_times.findings(output), count)

    def test_adds_an_install_only_where_the_step_takes_it_away(self):
        installs = {
            "rasp@1": {"s": 2.0},
            "shellcheck@1": {"s": 0.5},
            "rasp@1 for shellcheck": {"s": 1.0},
        }
        step = {"tools": ["shellcheck@1"], "tool": {"s": 0.1}, "rasp": {"s": 0.2}}
        for kind, tool in [("goes", 0.6), ("ready", 0.1), ("stays", 0.1)]:
            row = {**step, "install": kind}
            self.assertEqual(ci_times.total(row, "tool", installs, "1"), tool)
            self.assertEqual(ci_times.total(row, "rasp", installs, "1"), 3.2)
        for gone in installs:
            left = {name: value for name, value in installs.items() if name != gone}
            side = "tool" if gone == "shellcheck@1" else "rasp"
            with self.assertRaisesRegex(ValueError, "was not measured"):
                ci_times.total({**step, "install": "goes"}, side, left, "1")

    def test_a_run_that_did_not_finish_is_no_result(self):
        step = {"repo": "a/b", "commit": "0" * 40, "job": "c.yml#d"}
        step |= {"tools": ["rustfmt"], "install": "stays"}
        good = {"s": 1, "exit": 0}
        for side in ("tool", "rasp"):
            found = {"tool": good, "rasp": good, "exits": [0], "reports": []}
            found |= {side: {"over_s": 60}}
            with self.assertRaisesRegex(ValueError, f"{side} did not finish"):
                ci_times.collected(
                    [step], {"a/b c.yml#d": found}, {"rasp@1": {"s": 1}}, "1"
                )

    def test_a_failure_rasp_does_not_explain_is_not_clean(self):
        with tempfile.TemporaryDirectory() as folder:
            env = {"PATH": os.environ["PATH"]}
            with self.assertRaisesRegex(ValueError, "rasp stopped with 2"):
                ci_times.report("sh -c 'exit 2'", folder, env, Path(folder))

    def test_a_run_that_checked_nothing_is_not_clean(self):
        nothing = "0 files could not be formatted because buf could not be installed"
        with tempfile.TemporaryDirectory() as folder:
            env = {"PATH": os.environ["PATH"]}

            def report(script):
                return ci_times.report(f"sh -c '{script}'", folder, env, Path(folder))

            with self.assertRaisesRegex(ValueError, "missed a tool"):
                report(f"echo {nothing}; exit 2")
            for said in ("", "echo Checked 0 files in 1ms"):
                with self.assertRaisesRegex(ValueError, "checked no file"):
                    report(said)
            self.assertEqual(report("echo Checked 2 files in 1ms")["exit"], 0)

    def test_every_install_is_kept_with_its_machine(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "installs.json"
            out = {}
            ci_times.once_measured("a", out, path, lambda: {"s": 1, "exit": 0})
            with self.assertRaisesRegex(ValueError, "b was not installed"):
                ci_times.once_measured("b", out, path, lambda: {"s": 1, "exit": 22})
            self.assertEqual(list(json.loads(path.read_text())), ["a"])
            self.assertEqual(ci_times.one_machine(out.values()), times.machine())
            with self.assertRaisesRegex(ValueError, "different machines"):
                ci_times.one_machine([*out.values(), {"machine": {"cores": 0}}])

    def test_a_result_counts_only_for_the_inputs_it_was_measured_with(self):
        step = {"commit": "c", "tools": ["a@1"], "runs": ["a"], "rasp": ["lint"]}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "a.json"
            self.assertIsNone(ci_times.measured(path, step, "1"))
            path.write_text(json.dumps({"inputs": ci_times.inputs(step, "1")}))
            self.assertIsNotNone(ci_times.measured(path, step, "1"))
            self.assertIsNone(ci_times.measured(path, step, "2"))
            for change in ({"commit": "d"}, {"tools": ["a@2"]}, {"rasp": ["fmt"]}):
                self.assertIsNone(ci_times.measured(path, {**step, **change}, "1"))

    def test_a_crash_is_no_time(self):
        step = {"repo": "a/b", "commit": "0" * 40, "job": "c.yml#d"}
        step |= {"tools": ["rustfmt"], "install": "stays"}
        found = {
            "tool": {"s": 1, "exit": 0},
            "rasp": {"s": 1, "exit": -11},
            "exits": [0],
            "reports": [],
        }
        with self.assertRaisesRegex(ValueError, "rasp crashed"):
            ci_times.collected(
                [step], {"a/b c.yml#d": found}, {"rasp@1": {"s": 1}}, "1"
            )

    def test_a_tool_may_only_fail_as_the_plan_says(self):
        step = {"repo": "a/b", "commit": "0" * 40, "job": "c.yml#d"}
        step |= {"tools": ["codespell@1"], "install": "goes", "runs": ["codespell"]}
        found = {
            "tool": {"s": 1, "exit": 65},
            "rasp": {"s": 1, "exit": 1},
            "exits": [65],
            "reports": [{"exit": 1, "found": 7}],
        }
        installs = {"rasp@1": {"s": 1}, "codespell@1": {"s": 1}}
        results = {"a/b c.yml#d": found}
        for other in (step, {**step, "exits": [127]}):
            with self.assertRaisesRegex(ValueError, "the step of the project ends"):
                ci_times.collected([other], results, installs, "1")
        rows = ci_times.collected([{**step, "exits": [65]}], results, installs, "1")
        self.assertEqual(
            (rows[0]["tool_s"], rows[0]["rasp_s"], rows[0]["rasp_found"]), (2, 2, 7)
        )

    def test_counts_jobs_by_what_rasp_can_replace(self):
        repos = [
            {
                "jobs": {"a": {"verdict": "whole"}, "b": {"verdict": "unclear"}},
                "unread": ["x.yml"],
            },
            {"jobs": {"a": {"verdict": "setup"}}, "unread": []},
            {"jobs": {}, "unread": []},
        ]
        found = ci_times.survey_counts({"repos": repos, "missing": ["a/b"]})
        self.assertEqual(found["missing"], 1)
        self.assertEqual(
            (found["repos"], found["with_workflows"], found["unread"]), (3, 2, 1)
        )
        self.assertEqual(
            found["kinds"],
            {"whole": 1, "part": 0, "keep": 0, "unclear": 1, "setup": 1},
        )


if __name__ == "__main__":
    unittest.main()
