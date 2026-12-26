import contextlib
import importlib.util
import io
import json
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "test-parts.py"
spec = importlib.util.spec_from_file_location("test_parts", SCRIPT)
test_parts = importlib.util.module_from_spec(spec)
spec.loader.exec_module(test_parts)

TESTS = ["a", "b", "c", "d"]


def listed(names, ignored=()):
    cases = {name: {"ignored": name in ignored} for name in [*names, *ignored]}
    return json.dumps({"rust-suites": {"rasp::cli": {"testcases": cases}}})


def report(names, broken=()):
    cases = "".join(f'<testcase name="{name}"/>' for name in names)
    cases += "".join(
        f'<testcase name="{name}"><failure/></testcase>' for name in broken
    )
    return f'<testsuites><testsuite name="rasp::cli">{cases}</testsuite></testsuites>'


class Parts(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def part(self, name, ran, known=TESTS, ignored=(), broken=(), once=False):
        part = self.folder / name
        part.mkdir()
        (part / "tests.json").write_text(listed(known, ignored), encoding="utf-8")
        (part / "junit.xml").write_text(report(ran, broken), encoding="utf-8")
        if once:
            (part / "once").touch()

    def problems(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return test_parts.problems(self.folder)

    def test_parts_that_add_up(self):
        self.part("1", ["a", "c"], ignored=["slow"], once=True)
        self.part("2", ["b", "d"], ignored=["slow"])
        self.assertEqual(self.problems(), [])

    def test_no_part(self):
        self.assertEqual(self.problems(), ["no part has reported"])

    def test_a_missing_part(self):
        self.part("1", ["a", "c"], once=True)
        self.assertEqual(
            self.problems(),
            ["no part passed rasp::cli b", "no part passed rasp::cli d"],
        )

    def test_a_test_that_ran_twice(self):
        self.part("1", ["a", "b", "c"], once=True)
        self.part("2", ["b", "d"])
        self.assertEqual(self.problems(), ["2 parts ran rasp::cli b"])

    def test_a_test_that_failed_or_was_never_listed(self):
        self.part("1", ["a", "c", "e"], once=True)
        self.part("2", ["b"], broken=["d"])
        self.assertEqual(
            self.problems(), ["no part passed rasp::cli d", "nobody listed rasp::cli e"]
        )

    def test_parts_that_know_other_tests(self):
        self.part("1", ["a", "b", "c", "d"], once=True)
        self.part("2", [], known=["a", "b", "c"])
        self.assertEqual(self.problems(), ["2 does not know rasp::cli d"])

    def test_the_steps_that_run_once(self):
        self.part("1", ["a", "c"])
        self.part("2", ["b", "d"])
        said = "the steps that run once per system ran in 0 parts, not in 1"
        self.assertEqual(self.problems(), [said])

    def test_a_list_without_tests(self):
        self.part("1", [], known=[], once=True)
        self.assertEqual(self.problems(), ["no part has listed a test"])

    def test_a_part_without_a_report(self):
        self.part("1", TESTS, once=True)
        (self.folder / "2").mkdir()
        with self.assertRaises(FileNotFoundError):
            self.problems()


if __name__ == "__main__":
    unittest.main()
