import argparse
import contextlib
import importlib.util
import io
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


if __name__ == "__main__":
    unittest.main()
