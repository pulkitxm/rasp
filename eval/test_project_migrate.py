import json
import tempfile
import unittest
from pathlib import Path

import project_config
import project_migrate as migrate


class Files(unittest.TestCase):
    def test_a_tool_is_found_by_its_file_or_its_section(self):
        files = {
            "pyproject.toml": "[tool.black]\nline-length = 1\n",
            "setup.cfg": "[isort]\nprofile = black\n",
            ".husky/pre-commit": "npx lint-staged\n",
            "package.json": '{\n  "lint-staged": {}\n}\n',
            "docs/.flake8": "[flake8]\n",
        }
        self.assertEqual(
            migrate.tools_in(files), ["Black", "isort", "Husky", "lint-staged"]
        )

    def test_a_config_inside_package_json_counts_and_a_package_does_not(self):
        inside = {"husky": {"hooks": {}}, "eslintConfig": {"root": True}}
        text = json.dumps(inside, indent=2)
        self.assertEqual(migrate.tools_in({"package.json": text}), ["ESLint", "Husky"])
        text = json.dumps({"devDependencies": {"husky": "9"}}, indent=2)
        self.assertEqual(migrate.tools_in({"package.json": text}), [])

    def test_a_husky_folder_below_the_root_is_left(self):
        files = {"js/.husky/pre-commit": "npm test\n"}
        self.assertEqual(migrate.tools_in(files), [])
        self.assertEqual(migrate.tools_in(files, nested=True), ["Husky"])

    def test_flake8_does_not_read_its_section_in_pyproject(self):
        for name, section, tools in (
            ("pyproject.toml", "[flake8]", []),
            ("pyproject.toml", "[tool.flake8]", ["Flake8"]),
            ("setup.cfg", "[flake8]", ["Flake8"]),
            ("docs/tox.ini", "[flake8]", ["Flake8"]),
        ):
            files = {name: f"[a]\nb = 1\n\n{section}\nc = 1\n"}
            self.assertEqual(migrate.tools_in(files, nested=True), tools, name)

    def test_a_folder_at_another_commit_is_not_used(self):
        with tempfile.TemporaryDirectory() as box:
            folder = Path(box) / "a__b"
            (folder / ".git").mkdir(parents=True)
            (folder / ".git/FETCH_HEAD").write_text("old\tbranch\n")
            migrate.check([{"repo": "a/b", "commit": "old"}], Path(box))
            for row in (
                {"repo": "a/b", "commit": "new"},
                {"repo": "c/d", "commit": "x"},
            ):
                with self.assertRaisesRegex(ValueError, "is not fetched at"):
                    migrate.check([row], Path(box))

    def test_a_config_in_a_folder_below_is_left(self):
        files = {".flake8": "", "docs/.flake8": "", "web/.eslintrc.json": ""}
        self.assertEqual(migrate.tools_in(files), ["Flake8"])
        self.assertEqual(migrate.tools_in(files, nested=True), ["ESLint", "Flake8"])

    def test_counts_what_came_and_what_went(self):
        before = {"a": "1\n2\n", "b": "1\n", "c": "same\n"}
        after = {"b": "1\n2\n3\n", "c": "same\n", "d": "1\n"}
        self.assertEqual(
            migrate.difference(before, after),
            {"removed": ["a"], "added": ["d"], "changed": ["b"], "lines": 1},
        )


class Runs(unittest.TestCase):
    def import_with(self, script):
        with tempfile.TemporaryDirectory() as box:
            rasp = Path(box) / "rasp"
            rasp.write_text(f"#!/bin/sh\n{script}\n")
            rasp.chmod(0o755)
            source = Path(box) / "source"
            source.mkdir()
            (source / ".flake8").write_text("[flake8]\n")
            return migrate.migrate(source, rasp)

    def test_an_import_that_stops_is_a_failure_and_not_an_empty_result(self):
        found = self.import_with('echo "rasp: $PWD/a.yml is broken" >&2; exit 2')
        self.assertEqual(found["failed"], "rasp: a.yml is broken")
        self.assertIsNone(self.import_with("exit 0")["failed"])

    def test_an_import_that_changes_more_the_second_time_is_not_settled(self):
        self.assertFalse(self.import_with("echo x >> rasp.toml")["settled"])
        found = self.import_with("rm -f .flake8")
        self.assertEqual((found["gone"], found["left"]), (["Flake8"], []))
        self.assertTrue(self.import_with("echo x > rasp.toml")["settled"])

    def test_a_crash_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "crashed"):
            self.import_with("kill -11 $$")


class Shown(unittest.TestCase):
    def test_only_the_changed_part_of_a_package_json_is_shown(self):
        before = {"name": "x", "scripts": {"prepare": "husky", "test": "t"}}
        after = {"name": "x", "scripts": {"test": "t"}}
        text = [json.dumps(value) for value in (before, after)]
        self.assertEqual(
            json.loads(migrate.part("package.json", *text)),
            {"scripts": {"prepare": "husky"}},
        )
        self.assertEqual(migrate.part("package.json", *reversed(text)), "")

    def test_only_the_changed_sections_of_a_toml_file_are_shown(self):
        before = "[project]\nname = 1\n\n[tool.black]\nline-length = 1\n"
        after = "[project]\nname = 1\n\n[tool.ruff]\nline-length = 1\n"
        self.assertEqual(
            migrate.part("pyproject.toml", before, after),
            "[tool.black]\nline-length = 1",
        )


class Rows(unittest.TestCase):
    def test_a_repository_that_changes_again_is_an_error(self):
        row = {"repo": "a/b", "commit": "c", "packages": {}}
        found = {"settled": False, "hooks": 0}
        with self.assertRaisesRegex(ValueError, "a/b is not settled"):
            migrate.collected([row], {"a/b": found}, None)

    def test_both_scripts_name_the_tools_alike(self):
        names = {name.lower(): name for name in migrate.TOOLS}
        for tool in project_config.TAKEN_OVER:
            self.assertEqual(names.get(tool.lower(), tool), tool)

    def test_names_the_hooks_that_keep_pre_commit(self):
        note = ".pre-commit-config.yaml for the hooks: `check-yaml`, `mypy`"
        found = {"left": ["pre-commit"], "notes": {"kept": [note, ".flake8: 1"]}}
        self.assertEqual(migrate.waiting(found), ["check-yaml", "mypy"])
        self.assertEqual(migrate.waiting({**found, "left": []}), [])

    def test_a_hook_that_loses_the_rules_of_the_project_is_named(self):
        found = {
            "left": ["ESLint"],
            "before": {"lefthook.yml": "run: npx eslint {staged_files}"},
            "after": {"rasp.toml": 'run = "rasp lint {staged_files}"'},
        }
        self.assertTrue(migrate.swapped(found))
        imported = {**found["after"], ".oxlintrc.json": "{}"}
        self.assertFalse(migrate.swapped({**found, "after": imported}))
        other = {"lefthook.yml": "run: npx oxlint # see eslint.config.js"}
        self.assertFalse(migrate.swapped({**found, "before": other}))
        inside = {"package.json": '{"lint-staged": {"*.js": "eslint --fix"}}'}
        self.assertTrue(migrate.swapped({**found, "before": inside}))

    def test_a_lock_file_counts_only_with_packages_that_can_go(self):
        lock = {"lines": 10, "lines_gone": 4}
        none = {"taken": {}, "packages": {}, "scripts": 0, "lock": None}
        rows = [
            {**none, "repo": "a/b", "packages": {"eslint": "ESLint"}, "lock": lock},
            {**none, "repo": "c/d", "lock": lock},
            {**none, "repo": "e/f", "taken": {"ESLint": ["x", "y"]}},
        ]
        found = migrate.weight(rows)
        self.assertEqual(
            (found["repos"], found["files"], found["lock_repos"]), (2, 2, 1)
        )
        self.assertEqual(found["lock_most"], {"repo": "a/b", "lines": 10, "gone": 4})


if __name__ == "__main__":
    unittest.main()
