import json
import unittest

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

    def test_counts_what_came_and_what_went(self):
        before = {"a": "1\n2\n", "b": "1\n", "c": "same\n"}
        after = {"b": "1\n2\n3\n", "c": "same\n", "d": "1\n"}
        self.assertEqual(
            migrate.difference(before, after),
            {"removed": ["a"], "added": ["d"], "changed": ["b"], "lines": 1},
        )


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

    def test_names_the_hooks_that_keep_pre_commit(self):
        note = ".pre-commit-config.yaml for the hooks: `check-yaml`, `mypy`"
        found = {"left": ["pre-commit"], "notes": {"kept": [note, ".flake8: 1"]}}
        self.assertEqual(migrate.waiting(found), ["check-yaml", "mypy"])
        self.assertEqual(migrate.waiting({**found, "left": []}), [])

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
