import tempfile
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

    def test_volatile_timings_do_not_break_determinism(self):
        first = '{"durationMs": 12.5, "diagnostics": []}\nScanned 10 files in 31ms\n'
        second = '{"durationMs": 9.1, "diagnostics": []}\nScanned 10 files in 1.2s\n'
        self.assertEqual(sweep.normalized(first), sweep.normalized(second))
        self.assertNotEqual(
            sweep.normalized(first), sweep.normalized(first.replace("[]", "[1]"))
        )


class OutcomeTest(unittest.TestCase):
    def result(self, **changes):
        base = {
            "exit": 0,
            "seconds": 1.0,
            "peak_rss_mb": 50.0,
            "timed_out": False,
            "orphans": [],
            "stdout": "",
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
            (self.result(timed_out=True, exit=-9), ["timeout"]),
            (self.result(exit=2, stderr="rasp: boom"), ["error exit"]),
            (self.result(exit=1), ["exit 1"]),
            (self.result(orphans=["node prettier"]), ["orphan"]),
            (self.result(peak_rss_mb=4096.0), ["high memory"]),
        ]
        for result, classes in cases:
            self.assertEqual(sweep.outcome("files", result)["classes"], classes)

    def test_a_file_rasp_cannot_parse_is_not_an_error_exit(self):
        text = self.result(
            exit=2,
            stdout="formatted a.js  +1 -1\nfailed stream.json  Expected `,` at 1:3\n",
        )
        record = sweep.outcome("fmt", text)
        self.assertNotIn("classes", record)
        self.assertEqual(record["unformattable"], ["stream.json"])
        report = self.result(
            exit=2,
            stdout='[{"code": "failed-to-format", "filename": "/r/stream.json"}]',
            stderr="error: stream.json: Expected `,` at 1:3\n",
        )
        self.assertEqual(
            sweep.outcome("fmt --check", report)["unformattable"], ["/r/stream.json"]
        )
        crash = self.result(
            exit=2, stdout="failed x.json  bad\n", stderr="rasp: cannot read config\n"
        )
        self.assertEqual(sweep.outcome("fmt", crash)["classes"], ["error exit"])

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


class MissingTest(unittest.TestCase):
    def test_a_benchmarked_repo_without_a_sweep_is_a_failure(self):
        with tempfile.TemporaryDirectory() as root:
            Path(root, "a__b.json").write_text('{"name": "a/b"}')
            Path(root, "c__d.json").write_text('{"name": "c/d"}')
            found = sweep.missing([{"name": "a/b"}], root)
        self.assertEqual([r["name"] for r in found], ["c/d"])
        data = sweep.summary(found)
        self.assertEqual(data["stability"], {"no sweep result": {"sweep": ["c/d"]}})
        self.assertEqual(data["inventory"]["with_ci"], 0)


if __name__ == "__main__":
    unittest.main()
