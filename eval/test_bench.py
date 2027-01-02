import argparse
import ast
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path
from queue import Queue
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent

sys.path.insert(0, str(ROOT / "scripts"))

import bench


class BiomeParityTest(unittest.TestCase):
    def test_a_piece_of_css_never_ends_inside_a_string(self):
        source = (ROOT / "scripts" / "biome-parity.py").read_text()
        found = [
            node
            for node in ast.parse(source).body
            if isinstance(node, ast.FunctionDef) and node.name == "statements"
        ]
        names = {"re": re}
        exec(compile(ast.Module(found, []), "biome-parity.py", "exec"), names)
        rules = ['a { content: "x\\"}y"; }', "\nb { content: 'x\\'}y'; }"]
        self.assertEqual(names["statements"]("".join(rules)), rules)


class SizeTest(unittest.TestCase):
    def sizes(self, head, base):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "head").write_bytes(bytes(head))
            if base is None:
                return bench.size(root / "head", None).split()
            (root / "base").write_bytes(bytes(base))
            return bench.size(root / "head", root / "base").split()

    def test_growth_and_shrinking_are_named(self):
        self.assertEqual(
            self.sizes(1020, 1000), ["binary", "bytes", "1000", "1020", "+2.0%"]
        )
        self.assertEqual(
            self.sizes(900, 1000), ["binary", "bytes", "1000", "900", "-10.0%"]
        )

    def test_a_binary_without_a_base_is_listed_alone(self):
        self.assertEqual(
            self.sizes(1020, None), ["binary", "bytes", "not", "measured", "1020"]
        )


class LintTest(unittest.TestCase):
    def test_lint_is_given_every_python_and_typescript_file_and_no_other(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "project"
            bench.project(root, 80, list(bench.SOURCES))
            cpus = Queue()
            cpus.put(0)
            with mock.patch.object(bench, "instructions", return_value=1) as counted:
                bench.measure(Path("rasp"), "lint", root, 1, cpus)
            command = counted.call_args.args[0]
        self.assertEqual(command[:2], [Path("rasp"), "lint"])
        self.assertEqual(len(command[2:]), 20)
        self.assertEqual({path.suffix for path in command[2:]}, {".py", ".ts"})

    def test_no_typescript_file_declares_a_name_twice(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "project"
            bench.project(root, 80, list(bench.SOURCES))
            files = sorted(root.glob("area*/**/*.ts"))
            self.assertEqual(len(files), 10)
            for path in files:
                names = re.findall(
                    r"(?:interface|function|import \{(?: \w+ as)?) (\w+)",
                    path.read_text(encoding="utf-8"),
                )
                self.assertEqual(len(names), len(set(names)), path.name)


class TsxTest(unittest.TestCase):
    def test_every_page_holds_comments_and_text_that_looks_like_one(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "tsx"
            bench.tsx_project(root)
            files = sorted(root.glob("*.tsx"))
            self.assertEqual(len(files), bench.TSX_FILES)
            self.assertEqual(len({path.read_text() for path in files}), len(files))
            for part in ("{/* TODO", "Don't miss https://", "src/*.ts", "// one row"):
                self.assertIn(part, files[0].read_text())
            rules = (root / "rasp.toml").read_text()
        for rule in ("no-comments", "todo-comments"):
            self.assertIn(f'{rule} = "warn"', rules)


class LimitTest(unittest.TestCase):
    def code(self, name, head):
        def measure(binary, *_):
            return head if binary.name == "head" else 1000

        with (
            tempfile.TemporaryDirectory() as folder,
            mock.patch.object(bench, "measure", side_effect=measure),
            mock.patch.object(bench, "settle"),
            mock.patch.object(bench, "install_tools"),
            mock.patch.object(bench.shutil, "which", return_value="valgrind"),
            mock.patch("sys.stdout", io.StringIO()),
            mock.patch("sys.stderr", io.StringIO()),
        ):
            root = Path(folder)
            for binary in ("head", "base"):
                (root / binary).write_bytes(b"rasp")
            options = argparse.Namespace(
                head=root / "head",
                base=root / "base",
                limit=3,
                files=8,
                repeat=1,
                jobs=1,
                only=[name],
            )
            return bench.count(options)

    def test_a_command_over_the_limit_fails(self):
        self.assertEqual(self.code("check cold", 1030), 0)
        self.assertEqual(self.code("check cold", 1031), 1)

    def test_only_spell_cold_has_room_for_the_place_of_a_text(self):
        self.assertEqual(self.code("spell cold", 1050), 0)
        self.assertEqual(self.code("spell cold", 1051), 1)
        self.assertEqual(self.code("spell warm", 1042), 1)


class RustTest(unittest.TestCase):
    def test_only_fmt_rust_and_watch_count_the_programs_that_rasp_starts(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for name in bench.COMMANDS:
                cpus = Queue()
                cpus.put(0)
                with (
                    mock.patch.object(bench, "run"),
                    mock.patch.object(bench, "instructions", return_value=1) as counted,
                ):
                    bench.measure(Path("rasp"), name, root, 1, cpus)
                children, looks = counted.call_args.args[4:]
                self.assertEqual(children, name in ("fmt rust", "watch"), name)
                self.assertEqual(looks, name == "watch", name)

    def test_a_count_far_from_the_others_does_not_decide_about_fmt_rust(self):
        def measured(name):
            counts = iter([900, 900, 1000, 1000, 1000, 1000, 1000, 1000, 1400])
            cpus = Queue()
            cpus.put(0)
            with (
                tempfile.TemporaryDirectory() as folder,
                mock.patch.object(bench, "instructions", lambda *_: next(counts)),
            ):
                return bench.measure(Path("rasp"), name, Path(folder), 2, cpus)

        self.assertEqual(measured("fmt rust"), 1000)
        self.assertEqual(measured("fmt cold"), 900)

    def test_the_work_of_every_program_is_added_up(self):
        def run(command, root, cache):
            log = next(word for word in command if str(word).startswith("--log-file="))
            for pid, refs in (("1", "1,000"), ("2", "234")):
                path = Path(log.removeprefix("--log-file=").replace("%p", pid))
                path.write_text(f"=={pid}== I   refs:      {refs}\n")
            return subprocess.CompletedProcess(command, 0)

        with mock.patch.object(bench, "run", side_effect=run):
            counted = bench.instructions(["rasp"], Path("."), Path("."), 0, True)
        self.assertEqual(counted, 1234)


class SummaryTest(unittest.TestCase):
    def step(self, code):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        body = workflow.split("- name: Compare instructions and size\n", 1)[1]
        body = body.split("run: |\n", 1)[1].split("\n\n", 1)[0]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            stubs = {
                "python3": f"echo first\necho last\nexit {code}",
                "sed": f'sleep 0.3\nexec {shutil.which("sed")} "$@"',
            }
            for name, lines in stubs.items():
                (root / name).write_text(f"#!/bin/sh\n{lines}\n", encoding="utf-8")
                (root / name).chmod(0o755)
            summary = root / "summary.md"
            summary.touch()
            done = subprocess.run(
                ["bash", "-eo", "pipefail", "-c", textwrap.dedent(body)],
                env=os.environ
                | {
                    "PATH": f"{root}:{os.environ['PATH']}",
                    "RUNNER_TEMP": folder,
                    "GITHUB_STEP_SUMMARY": str(summary),
                },
                stdout=subprocess.DEVNULL,
                check=False,
            )
            return done.returncode, summary.read_text(encoding="utf-8")

    def test_the_summary_is_complete_when_the_step_ends(self):
        self.assertEqual(self.step(0), (0, "    first\n    last\n"))

    def test_a_slower_command_fails_the_step_and_keeps_the_table(self):
        self.assertEqual(self.step(1), (1, "    first\n    last\n"))


if __name__ == "__main__":
    unittest.main()
