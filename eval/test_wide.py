import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import wide
import wide_report

PYTHON = sys.executable


def variant(tool, cache, runs, status="ok", **extra):
    handled = {"handled": 10} if tool == "rasp" else {}
    return {
        "tool": tool,
        "cache": cache,
        "status": status,
        "runs_ms": runs,
        **handled,
        **extra,
    }


def repo(name, *groups):
    return {"name": name, "language": "Go", "url": "u", "commit": "c", "groups": groups}


def group(*variants, files=10, scope="repo", case="fmt-go"):
    return {
        "scope": scope,
        "case": case,
        "files": files,
        "listed": files,
        "variants": list(variants),
    }


class SelectionTest(unittest.TestCase):
    def test_shards_cover_every_repo_exactly_once(self):
        everything = [r["name"] for r in wide.select(None, 0, "1/1")]
        sharded = [
            r["name"] for k in range(1, 8) for r in wide.select(None, 0, f"{k}/7")
        ]
        self.assertEqual(sorted(sharded), sorted(everything))
        self.assertEqual(len(set(sharded)), len(sharded))

    def test_the_first_repos_take_one_of_every_language(self):
        first = wide.select(None, 18, "1/1")
        self.assertGreaterEqual(len({r["language"] for r in first}), 17)

    def test_a_renamed_repo_is_measured_once(self):
        repos = [
            {"name": "facebook/react", "language": "JavaScript", "commit": "1"},
            {"name": "react/react", "language": "JavaScript", "commit": "2"},
        ]
        self.assertEqual([r["name"] for r in wide.distinct(repos)], ["facebook/react"])

    def test_an_unknown_repo_and_a_bad_shard_are_refused(self):
        with self.assertRaises(SystemExit):
            wide.select(["nobody/nothing"], 0, "1/1")
        with self.assertRaises(SystemExit):
            wide.select(None, 0, "3/2")

    def test_the_package_has_the_median_size_and_no_fixture_counts(self):
        tracked = [
            f"packages/{name}/{part}"
            for name, size in (("a", 5), ("b", 9), ("c", 30))
            for part in ["package.json", *(f"{n}.ts" for n in range(size))]
        ]
        tracked += [f"tests/x/{part}" for part in ("package.json", "1", "2", "3", "4")]
        self.assertEqual(wide.package_of(tracked), "packages/b")
        self.assertIsNone(wide.package_of(["package.json", "src/a.ts"]))


class PlanTest(unittest.TestCase):
    def test_a_plan_names_every_shard_of_every_runner(self):
        jobs, targets = wide.plan("linux=300/3, windows=60/2")
        self.assertEqual(
            [job["id"] for job in jobs],
            ["linux-1", "linux-2", "linux-3", "windows-1", "windows-2"],
        )
        self.assertEqual(jobs[4]["shard"], "2/2")
        self.assertEqual(jobs[4]["image"], "windows-latest")
        self.assertEqual(
            targets, ["x86_64-unknown-linux-musl", "x86_64-pc-windows-msvc"]
        )

    def test_a_plan_that_cannot_run_is_refused(self):
        for text in (
            "",
            "linux",
            "bsd=3/1",
            "linux=2/3",
            "linux=300/300",
            "linux=2/1,linux=2/1",
        ):
            with self.assertRaises(SystemExit, msg=text):
                wide.plan(text)


class FileListTest(unittest.TestCase):
    def test_a_long_list_is_thinned_evenly_and_fits(self):
        files = [f"src/{n:04}.py" for n in range(1000)]
        kept = wide.spread_evenly(files, 10_000, 0)
        self.assertLessEqual(sum(len(f) + 3 for f in kept), 10_000)
        self.assertGreater(len(kept), 450)
        self.assertLess(kept[len(kept) // 2], "src/0550.py")
        self.assertGreater(kept[len(kept) // 2], "src/0450.py")
        self.assertEqual(len(wide.spread_evenly(files, 10**9, 7)), 7)
        self.assertEqual(wide.spread_evenly(files, 10**9, 0), files)

    def test_symlinks_and_spaces_are_listed_right(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "a b é.py").write_text("x = 1\n")
            (root / "link.py").symlink_to("a b é.py")
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            subprocess.run(["git", "add", "."], cwd=root, check=True)
            self.assertEqual(wide.tracked_files(root), ["a b é.py"])


class HandledFilesTest(unittest.TestCase):
    def test_every_summary_rasp_prints_is_counted(self):
        for text, count in (
            ("Linted 1,243 files in 76ms", 1243),
            ("Scanned 1 file in 8ms", 1),
            ("Checked 154 files in 77ms", 154),
            ("2 files would be reformatted, 1,000 files already formatted", 1002),
            ("nothing here", None),
        ):
            self.assertEqual(wide.handled_files(text), count, text)

    def test_files_rasp_could_not_format_are_not_handled(self):
        text = "✗ 20 files need formatting, 13 files could not be formatted\nScanned 133 files in 4.77s"
        self.assertEqual(wide.handled_files(text), 120)

    def test_files_rasp_left_to_another_formatter_are_not_handled(self):
        text = "warning: left the Kotlin files that build.gradle formats with ktfmt as they are; set `ktlint_code_style` in .editorconfig to format them with ktlint\n✓ 0 files need formatting\nScanned 9 files in 21ms"
        self.assertEqual(wide.handled_files(text), 0)


class MeasureTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.bench = {
            "rasp": PYTHON,
            "tools": {"gofmt": [PYTHON]},
            "env": wide.os.environ.copy(),
            "runs": 10,
            "limit": 5,
            "target": 4,
            "scratch": None,
        }

    def case(self, ours, theirs, **tool):
        return wide.Case(
            "fmt-go", ["-c", ours], {"gofmt": wide.Tool(["-c", theirs], **tool)}
        )

    def test_every_number_has_ten_runs(self):
        made = wide.measure(
            self.case("print('Scanned 2 files')", ""), ["a", "b"], self.root, self.bench
        )
        self.assertEqual(
            [(v["tool"], v["cache"]) for v in made["variants"]],
            [("rasp", "cold"), ("rasp", "warm"), ("gofmt", "none")],
        )
        for made_variant in made["variants"]:
            self.assertEqual(len(made_variant["runs_ms"]), 10)
        self.assertEqual(made["variants"][0]["handled"], 2)

    def test_a_crash_is_a_failure_without_numbers(self):
        made = wide.measure(
            self.case("", "raise SystemExit(7)"), ["a"], self.root, self.bench
        )
        self.assertEqual(made["variants"][-1]["status"], "failed")
        self.assertFalse([v for v in made["variants"] if "runs_ms" in v])

    def test_a_tool_that_could_not_start_is_a_failure_whatever_it_exits_with(self):
        for fields, script, status in (
            ({"broken": "^ruff failed"}, "print('ruff failed'); exit(1)", "failed"),
            ({"finished": "^Checked"}, "print('[error] no plugin'); exit(1)", "failed"),
            ({"finished": "^Checked"}, "print('Checked 3 files'); exit(1)", "ok"),
            ({"finished": "^Checked"}, "", "ok"),
        ):
            made = wide.measure(
                self.case("", script, **fields), ["a"], self.root, self.bench
            )
            self.assertEqual(made["variants"][-1]["status"], status, script)

    def test_knip_without_the_config_of_the_repo_is_a_failure(self):
        cases = {case.name: case for case in wide.tree_cases({"js"})}
        knip = vars(cases["deadcode-js"].tools["knip"])
        found = "Unused files (198)\na.js\n"
        lost = "ERROR: Error loading vitest.config.js (Cannot find module)\n"
        self.assertEqual(wide.status_of(knip, 1, False, found), "ok")
        self.assertEqual(wide.status_of(knip, 2, False, lost + found), "failed")

    def test_an_incomplete_lint_is_a_failure_of_rasp(self):
        case = wide.Case("lint-go", ["-c", "print('incomplete: x'); exit(2)"], {})
        made = wide.measure(case, ["a"], self.root, self.bench)
        self.assertEqual({v["status"] for v in made["variants"]}, {"failed"})

    def test_runs_with_different_exits_give_no_number(self):
        script = "import pathlib; p = pathlib.Path('n'); n = int(p.read_text()) if p.exists() else 0; p.write_text(str(n + 1)); exit(n > 5)"
        made = wide.measure(self.case("", script), ["a"], self.root, self.bench)
        self.assertEqual(made["variants"][-1]["status"], "unstable")
        self.assertNotIn("runs_ms", made["variants"][-1])

    def test_a_timed_run_over_the_limit_is_not_called_unstable(self):
        self.bench["limit"] = 1
        script = "import pathlib, time; p = pathlib.Path('n'); n = int(p.read_text()) if p.exists() else 0; p.write_text(str(n + 1)); time.sleep(5 if n == 5 else 0)"
        made = wide.measure(self.case("", script), ["a"], self.root, self.bench)
        self.assertEqual(made["variants"][-1]["status"], "over limit")
        self.assertNotIn("runs_ms", made["variants"][-1])

    def test_a_run_over_the_limit_is_stopped_and_named(self):
        self.bench["limit"] = 0.3
        made = wide.measure(
            self.case("", "import time; time.sleep(30)"), ["a"], self.root, self.bench
        )
        self.assertEqual(made["variants"][-1]["status"], "over limit")

    def test_a_slow_list_is_shortened_for_both_tools(self):
        self.bench |= {"target": 0.4, "runs": 1}
        slow = "import sys, time; time.sleep(0.1 * len(sys.argv[1:]))"
        made = wide.measure_within_target(
            self.case(slow, slow), [str(n) for n in range(8)], self.root, self.bench
        )
        self.assertLess(made["files"], 5)
        self.assertGreaterEqual(made["files"], 1)
        self.assertEqual({v["status"] for v in made["variants"]}, {"ok"})

    def test_a_cold_run_finds_an_empty_user_cache_and_a_warm_run_its_own(self):
        script = "import os, pathlib; seen = pathlib.Path(os.environ['XDG_CACHE_HOME']); seen.mkdir(exist_ok=True); old = len(list(seen.iterdir())); (seen / str(old)).write_text(''); print('Scanned', old, 'files')"
        made = wide.measure(self.case(script, ""), ["a"], self.root, self.bench)
        cold, warm = made["variants"][:2]
        self.assertEqual((cold["cache"], cold["handled"]), ("cold", 0))
        self.assertEqual((warm["cache"], warm["handled"]), ("warm", wide.WARMUPS - 1))

    def test_a_cold_swift_run_finds_no_cache_of_swiftlint(self):
        kept = self.root / "swiftlint"
        script = f"import os; print('Scanned', int(os.path.isdir({str(kept)!r})), 'files'); os.makedirs({str(kept)!r}, exist_ok=True)"
        case = wide.Case("lint-swift", ["-c", script], {"gofmt": wide.Tool(["-c", ""])})
        with mock.patch.object(wide, "SWIFTLINT_CACHES", (str(kept),)):
            made = wide.measure(case, ["a"], self.root, self.bench)
        self.assertEqual([v.get("handled") for v in made["variants"][:2]], [0, 1])

    def test_a_list_is_not_shortened_to_measure_only_start_up(self):
        self.bench |= {"target": 0.3, "runs": 1}
        start_up = "import sys, time; time.sleep(0.4 + 0.02 * len(sys.argv[1:]))"
        made = wide.measure_within_target(
            self.case("print('Scanned 1 files')", start_up),
            [str(n) for n in range(20)],
            self.root,
            self.bench,
        )
        self.assertGreater(made["files"], 1)
        self.assertEqual(made["variants"][-1]["status"], "ok")

    def test_a_list_that_stays_over_the_limit_never_stops_the_shard(self):
        self.bench |= {"target": 0.2, "limit": 0.3, "runs": 1}
        endless = "import time; time.sleep(5)"
        made = wide.measure_within_target(
            self.case("print('Scanned 1 files')", endless),
            [str(n) for n in range(30)],
            self.root,
            self.bench,
        )
        self.assertEqual(made["variants"][-1]["status"], "over limit")

    def test_the_edition_is_read_like_rasp_reads_it(self):
        for name, text in {
            "Cargo.toml": '[workspace]\n[workspace.package]\nedition = "2024"\n',
            "a/Cargo.toml": "[package]\nedition.workspace = true\n",
            "b/Cargo.toml": '[package]\nedition = "2018"\n',
            "c/Cargo.toml": '[package]\nname = "c"\n',
        }.items():
            (self.root / name).parent.mkdir(exist_ok=True)
            (self.root / name).write_text(text)
        files = ["a/src/x.rs", "a/y.rs", "b/z.rs", "c/w.rs", "top.rs"]
        self.assertEqual(
            wide.rust_files(self.root, files),
            ("2024", {"a/src/x.rs", "a/y.rs", "top.rs"}),
        )
        self.assertEqual(wide.rust_files(self.root, ["b/z.rs"]), ("2018", {"b/z.rs"}))
        self.assertEqual(wide.rust_files(self.root, ["c/w.rs"]), (None, {"c/w.rs"}))
        self.assertEqual(wide.rust_files(self.root, ["a.go"]), (None, set()))

    def test_a_whole_repository_run_that_reads_nothing_is_a_failure(self):
        for script, status in (
            ("print('Required version does not match'); exit(2)", "failed"),
            ("print('Scanned 9 files'); exit(2)", "partial"),
        ):
            made = wide.measure(
                wide.Case("fmt", ["-c", script], {}), [], self.root, self.bench
            )
            self.assertEqual({v["status"] for v in made["variants"]}, {status})

    def test_the_findings_of_a_spelling_run_are_counted(self):
        self.assertEqual(
            wide.findings("\u2717 1,036 errors and 2 warnings in 13 files"), 1038
        )
        self.assertEqual(wide.findings("error: `a` should be `b`\n  | error: c\n"), 1)
        self.assertEqual(wide.findings("no problems"), 0)

    def test_a_config_that_ruff_refuses_is_an_error_of_the_list(self):
        refuse = self.root / "ruff"
        refuse.write_text("#!/bin/sh\necho 'ruff failed' >&2\nexit 2\n")
        refuse.chmod(0o755)
        cases = [
            wide.Case("lint-ruff", [], {}, lister="python"),
            wide.Case("fmt-go", [], {}, (".go",)),
        ]
        found, errors = wide.lists(
            self.root, ["a.go", "a.py"], cases, {"ruff": [str(refuse)]}
        )
        self.assertEqual(found, {"lint-ruff": [], "fmt-go": ["a.go"]})
        self.assertEqual(errors, dict.fromkeys(["python", "lint-ruff"], "ruff failed"))

    def test_only_files_that_swiftlint_lints_are_given_to_both(self):
        script = "import pathlib; pathlib.Path('benchmark_files_1.txt').write_text(f'0.1: {pathlib.Path.cwd()}/Sources/A.swift\\n'); pathlib.Path('benchmark_rules_1.txt').write_text('')"
        listed = wide.swiftlint_files([PYTHON, "-c", script], self.root)
        self.assertEqual(listed, ["Sources/A.swift"])
        self.assertEqual(list(self.root.glob("benchmark_*")), [])
        with self.assertRaises(subprocess.CalledProcessError):
            wide.swiftlint_files([PYTHON, "-c", "raise SystemExit(1)"], self.root)

    def test_cargo_and_go_of_the_system_are_kept_off_the_path(self):
        system = self.root / "bin"
        system.mkdir()
        for name in ("go", "cargo", "sh"):
            (system / name).write_text("")
            (system / name).chmod(0o755)
        with mock.patch.object(wide, "SYSTEM_FOLDERS", (str(system),)):
            path = wide.base_env(self.root / "tools")["PATH"]
        self.assertTrue(shutil.which("sh", path=path))
        self.assertIsNone(shutil.which("go", path=path))
        self.assertIsNone(shutil.which("cargo", path=path))

    def test_results_of_another_binary_are_not_kept_in_silence(self):
        about = {key: "old" for key in wide_report.SHARED}
        manifest = {"name": "a/b", "language": "Go", "url": "u", "commit": "c"}
        (self.root / "a__b.json").write_text(json.dumps({"machine": about}))
        args = mock.Mock(out=str(self.root), force=False, keep=False)
        with (
            mock.patch.object(wide, "base_env"),
            mock.patch.object(wide, "missing_tools", return_value=set()),
            mock.patch.object(wide.run, "rasp_binary", return_value="rasp"),
            mock.patch.object(wide, "select", return_value=[manifest]),
            mock.patch.object(wide, "machine", return_value=about) as machine,
        ):
            wide.cmd_bench(args)
            machine.return_value = {**about, "rasp_commit": "new"}
            with self.assertRaisesRegex(SystemExit, "another rasp_commit"):
                wide.cmd_bench(args)

    def test_every_tool_that_is_not_installed_is_named(self):
        missing = wide.missing_tools({"prettier": [], "ruff": []})
        self.assertTrue({"rubocop", "ktlint", "rustfmt", "knip"} <= missing)
        self.assertNotIn("prettier", missing)


class ReportTest(unittest.TestCase):
    def test_cold_and_warm_are_paired_with_the_same_mode(self):
        rows = wide_report.compare(
            [
                repo(
                    "a",
                    group(
                        variant("rasp", "cold", [10, 11, 12]),
                        variant("rasp", "warm", [1, 1, 1]),
                        variant("prettier", "cold", [100, 110, 120]),
                        variant("prettier", "warm", [50, 50, 50]),
                        variant("biome", "none", [22, 22, 22]),
                    ),
                )
            ]
        )
        self.assertEqual(
            {(r["tool"], r["cache"]): r["speedup"] for r in rows},
            {
                ("prettier", "cold"): 10,
                ("prettier", "warm"): 50,
                ("biome", "cold"): 2,
                ("biome", "warm"): 22,
            },
        )

    def test_overlapping_runs_are_the_same_speed(self):
        self.assertEqual(wide_report.verdict([10, 11, 12], [11, 12, 13]), "same")
        self.assertEqual(wide_report.verdict([10, 11, 12], [20, 21, 22]), "faster")
        self.assertEqual(wide_report.verdict([20, 21, 22], [10, 11, 12]), "slower")

    def test_failures_and_skipped_files_are_counted_not_dropped(self):
        bad = {"tool": "gofmt", "cache": "none", "status": "failed"}
        over = {"tool": "rasp", "cache": "cold", "status": "over limit"}
        warm = variant("rasp", "warm", [1])
        rows = wide_report.compare(
            [
                repo("a", group(variant("rasp", "cold", [1]), warm, bad)),
                repo("b", group(over, warm, variant("gofmt", "none", [1]))),
                repo(
                    "c",
                    group(
                        variant("rasp", "cold", [1], handled=3),
                        warm,
                        variant("gofmt", "none", [1]),
                    ),
                ),
            ]
        )
        cold = next(r for r in rows if r["cache"] == "cold")
        self.assertEqual(cold["repos"], 0)
        self.assertEqual(
            cold["left_out"],
            {"rasp over limit": 1, "rasp skipped files": 1, "tool failed": 1},
        )

    def test_a_run_that_names_no_files_is_not_a_win(self):
        silent = variant("rasp", "none", [1], handled=None)
        theirs = variant("gofmt", "none", [100])
        lint, grep = (
            wide_report.compare([repo("a", group(silent, theirs, case=case))])[0]
            for case in ("lint-go", "grep")
        )
        self.assertEqual(lint["repos"], 0)
        self.assertEqual(lint["left_out"], {"rasp skipped files": 1})
        self.assertEqual(grep["repos"], 1)

    def test_spelling_that_found_other_typos_is_left_out(self):
        ours = variant("rasp", "none", [1], findings=1204)
        made = {}
        for count in (1210, 4664):
            theirs = variant("typos", "none", [9], findings=count)
            rows = wide_report.compare([repo("a", group(ours, theirs, case="spell"))])
            made[count] = (rows[0]["repos"], rows[0]["left_out"])
        self.assertEqual(
            made, {1210: (1, {}), 4664: (0, {"rasp found other typos": 1})}
        )

    def test_a_long_list_cut_to_a_few_files_is_left_out(self):
        made = {}
        for files, listed in ((1, 1), (9, 1061), (10, 1061)):
            cut = group(
                variant("rasp", "none", [1]), variant("gofmt", "none", [1]), files=files
            )
            rows = wide_report.compare([repo("a", {**cut, "listed": listed})])
            made[files] = rows[0]["repos"]
        self.assertEqual(made, {1: 1, 9: 0, 10: 1})

    def test_planned_repos_without_a_result_are_named(self):
        with tempfile.TemporaryDirectory() as folder:
            runner = Path(folder) / "linux-x64"
            runner.mkdir()
            machine = dict.fromkeys(
                (
                    "runner",
                    "rasp",
                    "rasp_commit",
                    "runs",
                    "limit_s",
                    "target_s",
                    "max_files",
                    "tools",
                    "cpu",
                    "cores",
                    "date",
                ),
                "x",
            )
            good = repo("a", group(variant("rasp", "none", [1])))
            for made in (good, {**repo("b"), "error": "CalledProcessError"}):
                text = wide_report.dump({"machine": machine, **made})
                (runner / f"{made['name']}.json").write_text(text)
            planned = {"linux": ["a", "b", "c"], "macos": ["a"]}
            summary = wide_report.summarize(Path(folder), planned)
            unplanned = wide_report.summarize(Path(folder), {})
        self.assertEqual(unplanned["missing"], {"linux": ["b"]})
        self.assertEqual([r["name"] for r in summary["runners"][0]["repos"]], ["a"])
        self.assertEqual(summary["missing"], {"linux": ["b", "c"], "macos": ["a"]})
        self.assertIn(
            "Not measured on linux: 2 repos, b, c.",
            wide_report.markdown(summary),
        )

    def test_results_mix_only_when_their_settings_have_the_same_value(self):
        self.assertEqual(wide_report.one([10.0, 10], "limit_s", "linux"), 10)
        with self.assertRaisesRegex(SystemExit, "different limit_s: 10 and 5"):
            wide_report.one([10, 10, 5], "limit_s", "linux")

    def test_a_warm_run_says_whether_the_tool_had_a_cache(self):
        rows = wide_report.compare(
            [
                repo(
                    "a",
                    group(
                        variant("rasp", "warm", [1]),
                        variant("rasp", "cold", [1]),
                        variant("gofmt", "none", [1]),
                    ),
                )
            ]
        )
        self.assertEqual({r["tool_cache"] for r in rows}, {"none"})

    def test_a_result_file_reads_back_as_written(self):
        result = {"name": "é", "groups": [group(variant("rasp", "cold", [1.5]))]}
        self.assertEqual(json.loads(wide_report.dump(result)), result)
        self.assertEqual(
            json.loads(wide_report.dump({**result, "groups": []}))["groups"], []
        )

    def test_results_of_two_binaries_are_not_mixed(self):
        with self.assertRaises(SystemExit):
            wide_report.one(["rasp 1", "rasp 2"], "rasp", "linux-x64")


if __name__ == "__main__":
    unittest.main()
