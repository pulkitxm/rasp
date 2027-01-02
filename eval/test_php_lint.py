import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

import php_lint


def program(folder, name, findings, fixed):
    path = folder / name
    report = json.dumps({"diagnostics": findings})
    path.write_text(
        f"#!{sys.executable}\n"
        "import pathlib, sys\n"
        "if '--fix' in sys.argv:\n"
        f"    pathlib.Path('a.php').write_text({fixed!r})\n"
        "else:\n"
        f"    print({report!r})\n"
        f"sys.exit({int(bool(findings))})\n"
    )
    path.chmod(0o755)
    return path


FOUND = {
    "rule": "mago/no-eval",
    "path": "a.php",
    "line": 3,
    "column": 1,
    "severity": "error",
}


@unittest.skipIf(sys.platform == "win32", "the programs are scripts")
class Compare(unittest.TestCase):
    def compare(self, after, fixed="<?php\n"):
        with tempfile.TemporaryDirectory() as home:
            home = Path(home)
            project = home / "project"
            project.mkdir()
            (project / "a.php").write_text("<?php\n\neval('a');\n")
            return php_lint.compare(
                program(home, "before", [FOUND, FOUND], "<?php\n"),
                program(home, "after", after, fixed),
                home / "mago",
                project,
                1,
            )

    def test_the_same_answers_are_the_same(self):
        result = self.compare([FOUND, FOUND])
        self.assertTrue(php_lint.is_same(result), result)
        self.assertEqual((result["findings"], result["fixed"]), (2, 1))

    def test_syntax_that_an_older_php_lacks_is_told_by_rasp_alone(self):
        newer = {**FOUND, "message": f"Enums. {php_lint.OLDER_PHP}7.4."}
        result = self.compare([FOUND, FOUND, newer])
        self.assertTrue(php_lint.is_same(result), result)

    def test_a_finding_that_is_told_once_and_not_twice_is_missing(self):
        result = self.compare([FOUND])
        self.assertEqual((result["missing"], result["added"]), (1, 0))
        self.assertFalse(php_lint.is_same(result))

    def test_another_place_or_severity_is_another_finding(self):
        for change in ({"column": 2}, {"severity": "warning"}):
            result = self.compare([FOUND, {**FOUND, **change}])
            self.assertEqual((result["missing"], result["added"]), (1, 1))

    def test_another_fixed_text_is_named(self):
        result = self.compare([FOUND, FOUND], "<?php\n\n")
        self.assertEqual(result["fixed_differently"], ["a.php"])
        self.assertFalse(php_lint.is_same(result))


class Projects(unittest.TestCase):
    def test_every_project_is_pinned_and_free_to_use(self):
        projects = php_lint.tomllib.loads(php_lint.PROJECTS.read_text())["project"]
        self.assertGreaterEqual(len(projects), 15)
        self.assertGreaterEqual(sum(one["has_a_mago_config"] for one in projects), 5)
        for one in projects:
            self.assertRegex(one["commit"], "^[0-9a-f]{40}$")
            self.assertIn(
                one["license"],
                {"MIT", "BSD-3-Clause", "Apache-2.0", "MIT OR Apache-2.0"},
            )


if __name__ == "__main__":
    unittest.main()
