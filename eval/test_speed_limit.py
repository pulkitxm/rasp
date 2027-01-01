import argparse
import contextlib
import importlib.util
import io
import sys
import tempfile
import tomllib
import unittest
from itertools import count
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).resolve().parent.parent / "scripts" / "bench.py"
spec = importlib.util.spec_from_file_location("speed", SCRIPT)
speed = importlib.util.module_from_spec(spec)
spec.loader.exec_module(speed)

BASE = 1_000_000


class SpeedLimit(unittest.TestCase):
    def compare(
        self, head: int, noise: int, quiet_every: int, broken: str = ""
    ) -> tuple[int, str, int]:
        runs = {"head": count(), "base": count(), "broken": count()}
        total = count()

        def instructions(command: list, *_: object) -> int | None:
            next(total)
            which = Path(command[0]).name
            if which == broken and next(runs["broken"]) == 5:
                return None
            quiet = which == "base" or next(runs[which]) % quiet_every == (
                quiet_every - 1
            )
            return (head if which == "head" else BASE) + (0 if quiet else noise)

        options = argparse.Namespace(
            head=Path("head"),
            base=Path("base"),
            files=1,
            only=["files", "loc"],
            repeat=2,
            jobs=1,
            limit=3,
        )
        said = io.StringIO()
        with (
            mock.patch.object(speed, "instructions", instructions),
            mock.patch.object(speed, "settle"),
            mock.patch.object(
                speed.os, "sched_getaffinity", return_value={0}, create=True
            ),
            mock.patch.object(speed, "size", return_value=""),
            mock.patch.object(speed.shutil, "which", return_value="valgrind"),
            contextlib.redirect_stdout(io.StringIO()),
            contextlib.redirect_stderr(said),
        ):
            code = speed.count(options)
        return code, said.getvalue(), next(total)

    def test_threads_that_run_in_another_order_do_not_fail_the_check(self):
        code, said, _ = self.compare(head=BASE, noise=BASE // 20, quiet_every=8)
        self.assertEqual((code, said), (0, ""))

    def test_a_slower_command_fails_although_the_counts_differ(self):
        code, said, _ = self.compare(
            head=BASE * 104 // 100, noise=BASE // 20, quiet_every=8
        )
        self.assertEqual(code, 1)
        self.assertIn("files needs 4.0% more instructions, the limit is 3%", said)
        self.assertIn("loc needs 4.0% more instructions, the limit is 3%", said)

    def test_a_command_within_the_limit_is_not_counted_again(self):
        code, said, runs = self.compare(head=BASE, noise=0, quiet_every=1)
        self.assertEqual((code, said), (0, ""))
        self.assertEqual(runs, 2 * 2 * 2)

    def test_an_old_rasp_that_fails_once_hides_no_slower_command(self):
        code, said, _ = self.compare(
            head=BASE * 3 // 2, noise=0, quiet_every=1, broken="base"
        )
        self.assertEqual(code, 1)
        self.assertIn("files needs 50.0% more instructions, the limit is 3%", said)

    def test_a_new_rasp_that_fails_once_fails_the_check(self):
        code, said, _ = self.compare(
            head=BASE * 3 // 2, noise=0, quiet_every=1, broken="head"
        )
        self.assertEqual(code, 1)
        self.assertIn("files fails, so nothing was measured", said)


WATCHES = """import signal, sys
signal.signal(signal.SIGINT, lambda *_: sys.exit(0))
print({said!r}, flush=True)
{after}
"""


class Application(unittest.TestCase):
    def test_packages_of_the_machine_are_not_looked_for(self):
        with mock.patch.dict("os.environ", {"NODE_PATH": "/elsewhere"}):
            self.assertNotIn("NODE_PATH", speed.environment(Path("cache")))

    def test_a_run_writes_nothing_into_a_folder_above_the_project(self):
        before = tempfile.gettempdir()
        seen = []

        def instructions(command: list, root: Path, cache: Path, *_: object) -> int:
            used = (cache.resolve(), Path(speed.environment(cache)["TMPDIR"]).resolve())
            seen.extend((root.resolve(), path) for path in used)
            return 100

        with (
            mock.patch.object(speed, "instructions", instructions),
            mock.patch.object(speed, "settle"),
            mock.patch.object(speed.shutil, "which", return_value="valgrind"),
            mock.patch.object(
                speed.os, "sched_getaffinity", return_value={0}, create=True
            ),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            speed.count(
                argparse.Namespace(
                    head=Path(speed.__file__),
                    base=None,
                    limit=3,
                    files=9,
                    repeat=1,
                    jobs=1,
                    only=["lint cold"],
                )
            )
        self.assertEqual(len(seen), 2)
        for root, path in seen:
            folder = path if path.name == "runs" else path.parent
            self.assertEqual(folder, root.parent / "runs")
        self.assertEqual(tempfile.gettempdir(), before)

    def test_a_watch_is_stopped_after_its_first_look(self):
        for said, after, expected in [
            ("0 remaining, checked the whole project", "signal.pause()", 0),
            ("0 remaining", "", 2),
        ]:
            with self.subTest(said=said), tempfile.TemporaryDirectory() as folder:
                script = WATCHES.format(said=said, after=after)
                command = [sys.executable, "-c", script]
                done = speed.first_look(command, Path(folder), Path(folder))
                self.assertEqual(done.returncode, expected)

    def test_the_application_has_something_for_every_command(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            speed.app(root)
            settings = tomllib.loads((root / "rasp.toml").read_text())
            self.assertEqual(settings["rules"]["actionlint/shellcheck"], "off")
            listed = settings["pipelines"]["ci"]["tasks"]
            self.assertEqual(listed, list(settings["tasks"]))
            self.assertEqual(len(listed), speed.PACKAGES)
            for pattern, least in {
                "packages/*/package.json": speed.PACKAGES,
                "packages/*/src/*.ts": speed.PACKAGES * speed.MODULES,
                "tools/*.py": speed.PACKAGES,
                "services/*.*": 2 * speed.PACKAGES,
                ".github/workflows/*.yml": speed.PACKAGES,
                "dist/*/index.html": speed.PACKAGES,
                "messages/*.json": len(speed.LOCALES),
            }.items():
                with self.subTest(pattern=pattern):
                    self.assertGreaterEqual(len(list(root.glob(pattern))), least)


if __name__ == "__main__":
    unittest.main()
