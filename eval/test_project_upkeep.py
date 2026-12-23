import json
import subprocess
import tempfile
import unittest
from pathlib import Path

import project_upkeep as upkeep

REPORT = {
    "filesChecked": 1,
    "failed": [],
    "diagnostics": [{"rule": "a"}],
    "summary": {"errors": 0, "warnings": 1, "complete": True},
}


class Strings(unittest.TestCase):
    def test_a_changed_value_is_seen_and_a_changed_layout_is_not(self):
        before = 'a = """x  \ny"""\n'
        self.assertTrue(upkeep.other_strings(before, 'a = """x\ny"""\n'))
        self.assertFalse(upkeep.other_strings(before, 'a  =  """x  \ny"""\n\n'))

    def test_a_docstring_is_not_counted(self):
        before = 'def f():\n    """x  \n    y"""\n'
        after = before.replace("  \n", "\n")
        self.assertNotEqual(before, after)
        self.assertFalse(upkeep.other_strings(before, after))

    def test_a_file_python_cannot_read_is_not_counted(self):
        self.assertFalse(upkeep.other_strings("print 'a'", "print 'b'"))
        with self.assertRaises(SyntaxError):
            upkeep.other_strings("print('a')", "print('a'")


class Reports(unittest.TestCase):
    def rasp(self, box, script):
        path = Path(box) / "rasp"
        path.write_text(f"#!/bin/sh\n{script}\n")
        path.chmod(0o755)
        return path

    def test_an_incomplete_report_is_no_result(self):
        with tempfile.TemporaryDirectory() as box:

            def found(**change):
                text = json.dumps({**REPORT, **change})
                script = f"cat <<'X'\n{text}\nX\nexit 1"
                return upkeep.findings(self.rasp(box, script), box, box)

            self.assertEqual(found()["rules"], {"a": 1})
            summary = REPORT["summary"]
            with self.assertRaisesRegex(ValueError, "not complete"):
                found(summary={**summary, "complete": False})
            with self.assertRaisesRegex(ValueError, "not complete"):
                found(failed=["a.py"])
            with self.assertRaisesRegex(ValueError, "does not add up"):
                found(summary={**summary, "warnings": 2})

    def test_a_fix_that_stops_or_crashes_is_an_error(self):
        with tempfile.TemporaryDirectory() as box:
            with self.assertRaisesRegex(ValueError, "ended with 2"):
                upkeep.fixed(self.rasp(box, "exit 2"), box, box)
            with self.assertRaisesRegex(ValueError, "crashed"):
                upkeep.fixed(self.rasp(box, "kill -11 $$"), box, box)

    def test_a_partial_score_is_no_score(self):
        with tempfile.TemporaryDirectory() as box:

            def health(code, partial, **engines):
                rows = [{"name": k, "status": v} for k, v in engines.items()]
                report = {"score": 3, "partial": partial, "engines": rows}
                script = f"echo '{json.dumps(report)}'; exit {code}"
                return upkeep.health(self.rasp(box, script), box, box)

            self.assertEqual(health(0, False, oxlint="ran"), 3)
            self.assertIsNone(health(2, False, oxlint="ran", swiftlint="failed"))
            for code, partial, oxlint in (
                (2, False, "ran"),
                (0, True, "ran"),
                (2, False, "failed"),
            ):
                with self.assertRaisesRegex(ValueError, "no whole score"):
                    health(code, partial, oxlint=oxlint)

    def test_only_the_result_lines_are_kept(self):
        text = "a.py\n  1:1 warn x\n\n! 0 errors and 1 warning\nChecked 1 file in 5ms\n"
        self.assertEqual(upkeep.said(text), ["! 0 errors and 1 warning"])
        with self.assertRaisesRegex(ValueError, "no result"):
            upkeep.said("a.py\n")


class Clones(unittest.TestCase):
    def test_only_a_clean_clone_at_the_planned_commit_is_measured(self):
        with tempfile.TemporaryDirectory() as box:
            folder = Path(box) / "repo"
            subprocess.run(["git", "init", "-q", folder], check=True)
            (folder / "a").write_text("a")
            upkeep.git(folder, box, "add", "-A")
            upkeep.git(folder, box, "commit", "-q", "-m", "x")
            at = upkeep.git(folder, box, "rev-parse", "HEAD").strip()
            upkeep.ready(folder, at, box)
            with self.assertRaisesRegex(ValueError, "not at"):
                upkeep.ready(folder, "0" * 40, box)
            (folder / "a").write_text("b")
            with self.assertRaisesRegex(ValueError, "has changes"):
                upkeep.ready(folder, at, box)


class Measure(unittest.TestCase):
    def test_counts_changed_files_strings_and_the_second_fix(self):
        script = """case "$1" in
--fix) [ -e again ] && echo x > b.txt
  printf 'a = \"\"\"x\\ny\"\"\"\\n' > a.py; [ -e again ] || echo x > again ;;
doctor) echo '{"score": 5, "partial": false, "engines": []}' ;;
*) cat <<'X'
%s
X
esac""" % json.dumps(REPORT)
        with tempfile.TemporaryDirectory() as box:
            folder = Path(box) / "repo"
            folder.mkdir()
            (folder / "a.py").write_text('a = """x  \ny"""\n')
            (folder / "b.txt").write_text("b\n")
            subprocess.run(["git", "init", "-q", folder], check=True)
            upkeep.git(folder, box, "add", "-A")
            upkeep.git(folder, box, "commit", "-q", "-m", "x")
            rasp = Path(box) / "rasp"
            rasp.write_text("#!/bin/sh\n" + script + "\n")
            rasp.chmod(0o755)
            found = upkeep.measure(rasp, folder, box)
            self.assertEqual(
                [found[key] for key in ("changed", "python", "strings", "again")],
                [1, 1, 1, 1],
            )
            self.assertEqual((found["score"], found["blank_ends"]), (5, 0))


if __name__ == "__main__":
    unittest.main()
