import contextlib
import io
import json
import os
import stat
import sys
import tempfile
import tomllib
import unittest
from argparse import Namespace
from pathlib import Path

import sql_dialects

FAKE = """#!{python}
import json, pathlib, sys
files = sys.argv[sys.argv.index("--") + 1:]
ansi = "ansi" in pathlib.Path("rasp.toml").read_text()
if sys.argv[1:3] == ["fmt", "--check"]:
    for name, why in zip(files, [
        "the file could not be parsed as x at line 1, so it was not checked",
        "the file could not be read with certainty: a string",
        "its formatted text could not be formatted again: the file",
    ]):
        print(f"failed {{name}}  {{why}}")
    sys.exit(2)
if sys.argv[1] == "fmt":
    for name in files:
        path = pathlib.Path(name)
        end = "x" if "unstable" in name else ""
        path.write_text(path.read_text().rstrip() + end + chr(10))
    sys.exit(0)
rows = [dict(rule="sqruff/LT01", line=1, column=1, message="m", path=name) for name in files]
print(json.dumps(dict(diagnostics=rows)))
lost = [name for name in files if "none" in name or (ansi and "mysql" in name)]
for name in lost:
    print(f"warning: sqruff could not lint {{name}}: it could not be parsed", file=sys.stderr)
for name in files:
    if "large" in name:
        print(f"warning: skipped {{name}}: 20001 bytes is over the limit", file=sys.stderr)
read = sum("mysql" in name for name in files)
if read and not ansi:
    print(f"note: rasp chose mysql for {{read}} files (the name `mysql`); to set one", file=sys.stderr)
sys.exit(1)
"""


@unittest.skipIf(os.name == "nt", "the binary of this test is a script")
class Measuring(unittest.TestCase):
    def setUp(self):
        self.parent = tempfile.TemporaryDirectory()
        self.addCleanup(self.parent.cleanup)
        self.folder = Path(self.parent.name)
        self.binary = self.folder / "rasp"
        self.binary.write_text(FAKE.format(python=sys.executable))
        self.binary.chmod(self.binary.stat().st_mode | stat.S_IXUSR)

    def row(self, *names):
        repo = self.folder / "repos" / "one"
        repo.mkdir(parents=True)
        for name in names:
            (repo / name).write_text("SELECT 1;\n")
        return sql_dialects.measure(
            {"name": "a/one", "folder": str(repo), "stars": 5, "commit": "c"},
            None,
            str(self.binary),
        )

    def test_a_file_that_becomes_readable_is_counted_once(self):
        row = self.row("a.sql", "mysql.SQL", "none.sql", "b.txt")
        self.assertEqual(row["files"], 3)
        self.assertEqual((row["unread_before"], row["unread_after"]), (2, 1))
        self.assertEqual(row["chosen"], {"mysql": 1})
        self.assertEqual(row["still"], [["none.sql", "it could not be parsed"]])
        for key in ("worse", "other_findings", "unstable", "unread_when_formatted"):
            self.assertEqual(row[key], [], key)

    def test_a_file_that_is_too_large_for_the_lint_is_read_by_the_formatter(self):
        row = self.row("a.sql", "large.sql", "other_large.sql", "very_large.sql")
        self.assertEqual((row["files"], row["only_formatted"]), (4, 3))
        self.assertEqual((row["unread_before"], row["unread_after"]), (3, 3))

    def test_a_second_format_that_changes_a_file_fails_the_report(self):
        row = self.row("mysql_unstable.sql")
        self.assertEqual(row["unstable"], ["mysql_unstable.sql"])
        self.assertEqual(self.report([row])[0], 1)

    def report(self, rows, most=200):
        results = self.folder / "results"
        results.mkdir()
        (results / "1.json").write_text(json.dumps(rows))
        pin = self.folder / "pin.toml"
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            code = sql_dialects.cmd_report(
                Namespace(results=results, most=most, pin=str(pin))
            )
        return code, said.getvalue(), tomllib.loads(pin.read_text()).get("repo", [])

    def test_the_report_takes_the_repos_with_the_most_stars(self):
        row = self.row("mysql.sql")
        rows = [
            {**row, "name": "a/few", "stars": 1},
            {**row, "name": "a/many", "stars": 9},
            {**row, "name": "a/empty", "stars": 99, "files": 0},
        ]
        code, said, pinned = self.report(rows, most=1)
        self.assertEqual(code, 0, said)
        self.assertIn("1 repos with SQL files, 0 could not be measured", said)
        self.assertIn("unread before: 1, unread after: 0", said)
        self.assertEqual(pinned, [{"name": "a/many", "stars": 9, "commit": "c"}])

    def test_a_repo_that_could_not_be_measured_fails_the_report(self):
        code, said, _ = self.report([{"name": "a/b", "error": "no network"}])
        self.assertEqual(code, 1)
        self.assertIn("error a/b: no network", said)


if __name__ == "__main__":
    unittest.main()
