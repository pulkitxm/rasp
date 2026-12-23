import unittest

import project_config as config


def package(**fields):
    return {"version": "1.0.0", **fields}


class Files(unittest.TestCase):
    def test_files_rasp_still_reads_are_not_counted_as_gone(self):
        names = [".prettierrc", "a/.eslintrc.json", ".husky/pre-commit", "a/ruff.toml"]
        taken = config.config_files(names)
        self.assertEqual(
            taken, {"ESLint": ["a/.eslintrc.json"], "Husky": [".husky/pre-commit"]}
        )

    def test_only_packages_of_the_replaced_tools_count(self):
        manifest = {
            "dependencies": {"react": "1", "prettier-plugin-x": "1"},
            "devDependencies": {
                "eslint-plugin-react": "1",
                "@typescript-eslint/parser": "1",
                "@next/eslint-plugin-next": "1",
                "prettier": "1",
                "husky": "1",
                "typescript": "1",
            },
        }
        self.assertEqual(
            config.dependencies(manifest),
            {
                "eslint-plugin-react": "ESLint",
                "@typescript-eslint/parser": "ESLint",
                "@next/eslint-plugin-next": "ESLint",
                "prettier": "Prettier",
                "husky": "Husky",
            },
        )


class Lock(unittest.TestCase):
    def lock(self):
        return {
            "lockfileVersion": 3,
            "packages": {
                "": {
                    "dependencies": {"app": "1"},
                    "devDependencies": {"eslint": "1", "husky": "1"},
                },
                "node_modules/app": package(dependencies={"shared": "1"}),
                "node_modules/eslint": package(
                    dependencies={"shared": "1", "deep": "1"}
                ),
                "node_modules/deep": package(dependencies={"shared": "2"}),
                "node_modules/deep/node_modules/shared": package(),
                "node_modules/shared": package(),
                "node_modules/husky": package(),
            },
        }

    def test_only_packages_nothing_else_needs_are_gone(self):
        found = config.lock_change(self.lock(), ["eslint"])
        self.assertEqual(
            config.only_for(self.lock()["packages"], ["eslint"]),
            {
                "node_modules/eslint",
                "node_modules/deep",
                "node_modules/deep/node_modules/shared",
            },
        )
        self.assertGreater(found["lines_gone"], 0)
        self.assertLess(found["lines_gone"], found["lines"])

    def test_nothing_removed_changes_nothing(self):
        found = config.lock_change(self.lock(), [])
        self.assertEqual(found["lines_gone"], 0)

    def test_a_workspace_keeps_its_own_packages(self):
        lock = self.lock()
        lock["packages"]["packages/a"] = {"dependencies": {"deep": "1"}}
        lock["packages"]["node_modules/a"] = {"resolved": "packages/a", "link": True}
        self.assertEqual(
            config.only_for(lock["packages"], ["eslint"]), {"node_modules/eslint"}
        )

    def test_an_old_lock_file_gives_no_number(self):
        self.assertIsNone(config.lock_change({"lockfileVersion": 1}, ["eslint"]))


if __name__ == "__main__":
    unittest.main()
