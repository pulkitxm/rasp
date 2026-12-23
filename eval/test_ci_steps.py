import unittest

import ci_steps as ci


class Commands(unittest.TestCase):
    def test_a_tool_is_found_behind_its_runner(self):
        for command, tool in (
            ("npx prettier --check .", "prettier"),
            ("npx --yes prettier@3 -c .", "prettier"),
            ("pnpm exec eslint src", "eslint"),
            ("uv run --frozen ruff format --check", "ruff format"),
            ("ruff check .", "ruff check"),
            ("python -m black --check .", "black"),
            ("cargo +nightly fmt --all -- --check", "rustfmt"),
            ("bundle exec rubocop -P", "rubocop"),
            ("git ls-files '*.sh' | xargs -n 1 shellcheck", "shellcheck"),
            ("terraform fmt -check -recursive", "terraform fmt"),
            ("terraform validate", None),
            ("npm test", None),
            ("blackbox run", None),
            ("eslint-doc-generator", None),
        ):
            self.assertEqual(ci.tool_of(command), tool, command)

    def test_a_script_is_followed_to_its_tools(self):
        scripts = {
            "lint": "npm run lint:js && tsc --noEmit",
            "lint:js": "eslint . && prettier --check .",
            "loop": "npm run loop",
        }
        self.assertEqual(
            ci.classify("npm run lint", scripts, []), ["eslint", "prettier", "keep"]
        )
        self.assertEqual(ci.classify("npm run loop", scripts, []), ["keep"])
        self.assertEqual(ci.classify("yarn missing", scripts, []), ["keep"])


class Jobs(unittest.TestCase):
    def report(self, steps, scripts=None, hooks=None):
        return ci.job_report({"steps": steps}, scripts or {}, hooks or [])

    def test_a_job_that_only_lints_can_go(self):
        found = self.report(
            [
                {"uses": "actions/checkout@v6"},
                {"uses": "actions/setup-node@v6"},
                {"run": "npm ci"},
                {"run": "npx eslint .\nnpx prettier --check ."},
            ]
        )
        self.assertEqual(found["verdict"], "whole")
        self.assertEqual(found["whole_steps"], 1)
        self.assertEqual(found["tools"], ["eslint", "prettier"])

    def test_a_job_with_tests_keeps_them(self):
        found = self.report([{"run": "npx eslint ."}, {"run": "npm test"}])
        self.assertEqual((found["verdict"], found["whole_steps"]), ("part", 1))

    def test_a_type_check_in_the_same_step_is_not_replaced(self):
        found = self.report([{"run": "npx eslint . && npx tsc"}])
        self.assertEqual((found["verdict"], found["whole_steps"]), ("part", 0))

    def test_nothing_is_replaced_where_nothing_is_known(self):
        self.assertEqual(self.report([{"run": "make lint"}])["verdict"], "keep")
        self.assertEqual(self.report([{"uses": "a/b@v1"}])["verdict"], "keep")
        self.assertEqual(self.report([{"run": "npm ci"}])["verdict"], "setup")

    def test_pre_commit_stands_for_its_hooks(self):
        config = {
            "repos": [
                {"hooks": [{"id": "ruff"}, {"id": "shellcheck-py"}, {"id": "mypy"}]}
            ]
        }
        hooks = ci.hook_tools(config)
        self.assertEqual(hooks, ["ruff check", "shellcheck", "keep"])
        found = self.report([{"uses": "pre-commit/action@v3.0.1"}], hooks=hooks)
        self.assertEqual(found["verdict"], "part")

    def test_a_workflow_without_jobs_is_empty(self):
        for text in (None, [], {"jobs": None}, {"jobs": {"a": None}}):
            self.assertEqual(ci.workflow_report(text, {}, []), {})


if __name__ == "__main__":
    unittest.main()
