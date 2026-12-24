import contextlib
import io
import json
import os
import shutil
import stat
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import twice

FAKE = """#!/bin/sh
{body}
{tail}
"""


def run_of(changed=(), skipped=(), seconds=1.0, **more):
    return {
        "seconds": seconds,
        "exit": 0,
        "timed_out": False,
        "changed": len(changed),
        "changed_files": list(changed),
        "skipped": list(skipped),
        **more,
    }


class Parsing(unittest.TestCase):
    def test_every_kind_of_skip_message_is_found(self):
        output = "\n".join(
            (
                "warning: skipped big.js: 12 MiB is over the 10 MiB limit",
                "warning: skipped: a.h (clang-format timed out after 300s)",
                "warning: skipped: b.h (clang-format used more than 300s of processor time)",
                "warning: skipped: x.sh (shfmt used more than 4096 MiB of memory)",
                "warning: a.sh was left as it was: its formatter still changes its own output after 16 runs",
                "warning: src/my file.js could not be read as UTF-8 text, so it was left unformatted",
                "warning: page.html holds template code that a new layout could break, so it was left unformatted",
                "warning: App.svelte holds code that does not parse, so that code stays as written",
                "failed c.go  gofmt: expected declaration",
                "failed d.c  clang-format 23.1.8 could not be installed: offline",
                "formatted ok.js  +1 -1",
            )
        )
        self.assertEqual(
            {(skip["path"], skip["kind"]) for skip in twice.skips(output)},
            {
                ("App.svelte", "other"),
                ("a.h", "time"),
                ("a.sh", "other"),
                ("b.h", "time"),
                ("big.js", "size"),
                ("c.go", "other"),
                ("d.c", "tool"),
                ("page.html", "other"),
                ("src/my file.js", "other"),
                ("x.sh", "memory"),
            },
        )


class Verdict(unittest.TestCase):
    def result(self, *runs):
        return {"name": "a/b", "runs": list(runs)}

    def test_a_change_in_the_first_run_passes(self):
        result = self.result(run_of(["a.js"]), run_of(), run_of())
        self.assertFalse(twice.failed([result]))

    def test_a_change_in_a_later_run_fails(self):
        for runs in (
            (run_of(), run_of(["a.js"]), run_of()),
            (run_of(), run_of(), run_of(["a.js"])),
        ):
            self.assertTrue(twice.failed([self.result(*runs)]))

    def test_a_skip_for_time_memory_or_a_missing_tool_fails_and_size_does_not(self):
        for kind, expected in (
            ("time", True),
            ("memory", True),
            ("tool", True),
            ("size", False),
        ):
            skip = {"path": "a.h", "kind": kind, "reason": "r"}
            result = self.result(run_of(skipped=[skip]), run_of(), run_of())
            self.assertEqual(twice.failed([result]), expected, kind)

    def test_a_run_that_aborted_or_did_not_finish_fails_and_is_named(self):
        for more in ({"aborted": "invalid config"}, {"timed_out": True}):
            result = self.result(run_of(), run_of() | more, run_of())
            self.assertTrue(twice.failed([result]), more)
            self.assertIn("- a/b run 2:", twice.markdown([result]))

    def test_every_changed_and_skipped_file_is_listed(self):
        names = [f"file{number}.js" for number in range(300)]
        skip = {"path": "late.h", "kind": "time", "reason": "r"}
        result = self.result(run_of(), run_of(names, [skip]), run_of())
        report = twice.markdown([result])
        for name in [*names, "late.h"]:
            self.assertIn(f"`{name}`", report)

    def test_a_tool_that_ran_out_of_memory_counts_as_memory(self):
        for line in (
            "failed a.sh  fatal error: runtime: out of memory",
            "failed a.sh  killed by signal 9",
        ):
            self.assertEqual([s["kind"] for s in twice.skips(line)], ["memory"])

    def test_a_project_without_a_result_fails(self):
        self.assertTrue(twice.failed([{"name": "a/b", "error": "clone failed"}]))


class Manifests(unittest.TestCase):
    def test_every_project_is_pinned_and_each_shard_is_disjoint(self):
        repos = twice.load(
            [twice.EVAL / name for name in ("repos.toml", "gate.toml", "twice.toml")]
        )
        self.assertGreaterEqual(len(repos), 300)
        for repo in repos:
            self.assertTrue(repo.get("commit") or repo.get("tag"), repo["name"])
        names = [r["name"] for i in (1, 2, 3) for r in twice.shard(repos, i, 3)]
        self.assertEqual(sorted(names), sorted(repo["name"] for repo in repos))

    def test_the_pull_request_set_has_thirty_known_projects(self):
        repos = twice.load(
            [twice.EVAL / name for name in ("repos.toml", "gate.toml", "twice.toml")]
        )
        names = tomllib.loads((twice.EVAL / "twice-pr.toml").read_text())["names"]
        self.assertEqual(len(set(names)), 30)
        self.assertEqual(set(names) - {repo["name"] for repo in repos}, set())


@unittest.skipIf(os.name == "nt" or not shutil.which("git"), "needs sh and git")
class EndToEnd(unittest.TestCase):
    def sweep(self, body, files=None, scanned=True):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            rasp = root / "rasp"
            tail = 'echo "Scanned 2 files in 1ms" >&2' if scanned else ""
            rasp.write_text(FAKE.format(body=body, tail=tail))
            rasp.chmod(rasp.stat().st_mode | stat.S_IEXEC)
            project = root / "project"
            project.mkdir()
            (project / "a.txt").write_text("one\n")
            for name, text in (files or {}).items():
                (project / name).write_text(text)
            out = root / "out"
            with contextlib.redirect_stdout(io.TextIOWrapper(io.BytesIO())):
                twice.main(
                    ["run", "--rasp", str(rasp), "--dir", str(project)]
                    + ["--out", str(out)]
                )
                code = twice.main(["report", "--results", str(out)])
            self.assertEqual((project / "a.txt").read_text(), "one\n")
            result = json.loads((out / "project.json").read_text())
        return result, code

    def test_a_formatter_that_never_stops_changing_a_file_fails(self):
        result, code = self.sweep("echo more >> a.txt")
        self.assertEqual([run["changed"] for run in result["runs"]], [1, 1, 1])
        self.assertIn("a.txt", result["runs"][1]["diffs"])
        self.assertEqual(code, 1)

    def test_a_change_of_line_endings_is_seen_despite_gitattributes(self):
        body = (
            "if grep -q \"$(printf '\\r')\" a.txt; then printf 'one\\n' > a.txt; "
            "else printf 'one\\r\\n' > a.txt; fi"
        )
        attributes = "* text=auto eol=lf\n"
        result, code = self.sweep(body, {".gitattributes": attributes})
        self.assertEqual([run["changed"] for run in result["runs"]], [1, 1, 1])
        self.assertEqual(code, 1)

    def test_a_run_that_formats_nothing_and_fails_is_not_clean(self):
        result, code = self.sweep("echo invalid config >&2; exit 2", scanned=False)
        self.assertIn("aborted", result["runs"][0])
        self.assertEqual(code, 1)

    def test_a_broken_config_that_stops_one_language_is_not_clean(self):
        body = "echo 'error: Failed to parse /p/pyproject.toml: TOML parse error' >&2; exit 2"
        result, code = self.sweep(body)
        self.assertIn("aborted", result["runs"][0])
        self.assertEqual(code, 1)

    def test_a_source_file_that_does_not_parse_is_listed_and_is_not_an_abort(self):
        body = "echo 'error: Failed to parse bad.py:1:5: Expected an identifier' >&2; exit 2"
        result, code = self.sweep(body, scanned=False)
        self.assertNotIn("aborted", result["runs"][0])
        self.assertEqual(result["runs"][0]["skipped"][0]["path"], "bad.py")
        self.assertEqual(code, 0)

    def test_a_formatter_that_settles_passes(self):
        result, code = self.sweep("echo two > a.txt")
        self.assertEqual([run["changed"] for run in result["runs"]], [1, 0, 0])
        self.assertEqual(result["runs"][0]["files"], 2)
        self.assertEqual(code, 0)


if __name__ == "__main__":
    unittest.main()
