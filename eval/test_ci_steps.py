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
            ("pnpm prettier --check .", "prettier"),
            ("yarn eslint .", "eslint"),
            ("uvx ruff==0.14.10 format --check a", "ruff format"),
            ("uv run --frozen --group lint ruff check .", "ruff check"),
            (".venv/bin/ruff check a", "ruff check"),
            ('"$bin/shfmt" -d scripts', "shfmt"),
            ("if ! rustfmt --check a.rs", "rustfmt"),
            ("find a -name '*.sh' -exec shellcheck {} +", "shellcheck"),
            ("git grep -l '' | grep -v x | xargs codespell -I a", "codespell"),
            ("cp target/release/biome dist/biome", None),
            ("terraform validate", None),
            ("npm test", None),
            ("blackbox run", None),
            ("eslint-doc-generator", None),
        ):
            found = ci.TOOLS.intersection(ci.classify(command, {}, []))
            self.assertEqual(found, {tool} - {None}, command)

    def test_a_script_is_followed_to_its_tools(self):
        scripts = {
            "lint": "npm run lint:js && tsc --noEmit",
            "lint:js": "eslint . && prettier --check .",
            "loop": "npm run loop",
        }
        self.assertEqual(
            ci.classify("npm run lint", {".": scripts}, []),
            ["eslint", "prettier", "keep"],
        )
        self.assertEqual(ci.classify("npm run loop", {".": scripts}, []), ["unclear"])
        self.assertEqual(ci.classify("yarn missing", {".": scripts}, []), ["unclear"])


class Jobs(unittest.TestCase):
    def report(self, steps, scripts=None, hooks=None):
        return ci.job_report({"steps": steps}, {".": scripts or {}}, hooks or [], {})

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
        self.assertEqual(found["tools"], ["eslint", "prettier"])

    def test_a_job_with_tests_keeps_them(self):
        found = self.report([{"run": "npx eslint ."}, {"run": "npm test"}])
        self.assertEqual(found["verdict"], "part")

    def test_a_type_check_in_the_same_step_is_not_replaced(self):
        found = self.report([{"run": "npx eslint . && npx tsc"}])
        self.assertEqual(found["verdict"], "part")

    def test_nothing_is_replaced_where_nothing_is_known(self):
        self.assertEqual(self.report([{"run": "npx vitest"}])["verdict"], "keep")
        self.assertEqual(self.report([{"uses": "a/b@v1"}])["verdict"], "keep")
        self.assertEqual(self.report([{"run": "npm ci"}])["verdict"], "setup")

    def test_a_command_that_hides_its_work_is_not_called_irreplaceable(self):
        for step in (
            {"run": "make lint"},
            {"run": "./scripts/check.sh"},
            {"run": "bash ci/lint.sh"},
            {"run": "pnpm --filter web lint"},
            {"uses": "./.github/actions/lint"},
        ):
            self.assertEqual(self.report([step])["verdict"], "unclear", step)
        called = ci.job_report({"uses": "a/b/.github/workflows/c.yml@v1"}, {}, [], {})
        self.assertEqual(called["verdict"], "unclear")

    def test_an_action_that_sets_something_up_is_no_work(self):
        for uses in (
            "./.github/actions/setup-node",
            "actions-rust-lang/setup-rust-toolchain@v1",
        ):
            found = self.report([{"uses": uses}, {"run": "cargo fmt --check"}])
            self.assertEqual(found["verdict"], "whole", uses)

    def test_a_command_inside_a_loop_or_a_test_is_found(self):
        for run, tool in (
            ('for f in *.sh; do shellcheck "$f"; done', "shellcheck"),
            ('test -z "$(gofmt -l .)"', "gofmt"),
            ("OUTPUT=$(cargo clippy 2>&1)", "clippy"),
            ('"${RUNNER_TEMP}/typos" --format json', "typos"),
            ('"$(python -m site --user-base)/bin/codespell"', "codespell"),
            ("ruff docker tests", "ruff check"),
            ("pnpm exec oxfmt . --check", "oxfmt"),
        ):
            found = ci.job_report({"steps": [{"run": run}]}, {}, [], {})
            self.assertEqual(found["tools"], [tool])

    def test_a_script_runner_hides_what_it_starts(self):
        for script in ("run-s private::lint.*", "concurrently 'pnpm:lint:*(!fix)'"):
            steps = [{"run": "npm run lint"}]
            found = ci.job_report({"steps": steps}, {".": {"lint": script}}, [], {})
            self.assertEqual(found["verdict"], "unclear")

    def test_a_quoted_or_wrapped_script_is_not_readable(self):
        for run in (
            'bash "scripts/lint.sh"',
            '"$GITHUB_WORKSPACE/lint.sh"',
            "if ! make lint; then\n  exit 1\nfi",
            "uv run tox -e lint",
            "THREADS=$(nproc) LOW=1 bash ./ci/run.sh",
            'python3 "${SCRIPT}" --apply',
            "$TEST_COMMAND",
        ):
            found = ci.job_report({"steps": [{"run": run}]}, {}, [], {})
            self.assertEqual(found["verdict"], "unclear", run)

    def test_the_shape_of_a_shell_script_is_no_work(self):
        run = 'NAME="a.sh b $C"\nif [ -z "$f" ]; then\n  exit 1\nfi\nfor f in *.sh; do\n  shellcheck "$f"\ndone'
        found = ci.job_report({"steps": [{"run": run}]}, {}, [], {})
        self.assertEqual(found["verdict"], "whole")

    def test_asking_for_a_version_is_no_check(self):
        found = ci.job_report({"steps": [{"run": "clang-tidy --version"}]}, {}, [], {})
        self.assertEqual(found["verdict"], "setup")

    def test_an_action_of_the_project_counts_by_its_own_steps(self):
        actions = {
            ".github/actions/ready": [{"run": "npm ci"}],
            ".github/actions/setup": [{"run": "npm ci"}, {"run": "cargo build"}],
            ".github/actions/loop": [{"uses": "./.github/actions/loop"}],
        }
        for name, verdict in (("ready", "whole"), ("setup", "part"), ("loop", "part")):
            steps = [{"uses": f"./.github/actions/{name}"}, {"run": "eslint ."}]
            found = ci.job_report({"steps": steps}, {}, [], actions)
            self.assertEqual(found["verdict"], verdict, name)

    def test_a_script_is_read_from_the_folder_of_the_step(self):
        scripts = {".": {"lint": "tsc"}, "web": {"lint": "eslint ."}}
        for job in (
            {"steps": [{"run": "npm run lint", "working-directory": "web"}]},
            {"steps": [{"run": "cd web\nnpm run lint"}]},
            {"steps": [{"run": "pnpm -C web lint"}]},
            {
                "defaults": {"run": {"working-directory": "./web"}},
                "steps": [{"run": "yarn lint"}],
            },
        ):
            self.assertEqual(
                ci.job_report(job, scripts, [], {}),
                {"verdict": "whole", "tools": ["eslint"]},
                job,
            )
        root = ci.job_report({"steps": [{"run": "npm run lint"}]}, scripts, [], {})
        self.assertEqual(root["verdict"], "keep")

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
            self.assertEqual(ci.workflow_report(text, {}, [], {}), {})


if __name__ == "__main__":
    unittest.main()
