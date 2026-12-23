import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import online


class PluginsTest(unittest.TestCase):
    def test_only_the_gems_a_config_loads_are_named(self):
        self.assertEqual(
            online.plugins(
                "plugins:\n  - rubocop-rails\n  - rubocop-md:\n      plugin_class_name: X\n"
                "require:\n- ./lib/cop.rb\n- 'rubocop/require_tools' # why\n"
                "inherit_gem:\n  rubocop-rails-omakase: rubocop.yml\n"
                "AllCops:\n  Exclude:\n    - rubocop-not-a-gem\n"
            ),
            {
                "rubocop-rails",
                "rubocop-md",
                "rubocop-require_tools",
                "rubocop-rails-omakase",
            },
        )

    def test_a_single_name_and_a_list_on_one_line_are_read(self):
        self.assertEqual(online.plugins("require: rubocop-rake\n"), {"rubocop-rake"})
        self.assertEqual(
            online.plugins("plugins: [rubocop-rake, rubocop-rspec]\n"),
            {"rubocop-rake", "rubocop-rspec"},
        )

    def test_a_name_that_is_not_a_known_plugin_is_never_installed(self):
        for name in ("evil", "rubocop-acme", "rubocop-x; rm", "--source", "../rubocop-x", "rubocop"):
            self.assertEqual(online.plugins(f"plugins:\n  - {name}\n"), set(), name)


class PrepareTest(unittest.TestCase):
    def test_every_module_workspace_and_plugin_is_downloaded_once(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder).resolve() / "repo"
            for name, text in {
                "go.mod": "",
                "with space/go.mod": "",
                "vendor/x/go.mod": "",
                "Cargo.toml": "",
                "a/Cargo.toml": "",
                "a/rust-toolchain.toml": "",
                ".rubocop.yml": "require: rubocop-rake\n",
                "b/.rubocop.yml": "require: rubocop-rake\n",
            }.items():
                (path / name).parent.mkdir(parents=True, exist_ok=True)
                (path / name).write_text(text)
            for command in (["init", "-q"], ["add", "-A"]):
                subprocess.run(["git", *command], cwd=path, check=True)
            ran = []

            def attempt(command, cwd):
                ran.append((" ".join(command[:3]), str(cwd.relative_to(path.parent))))
                if command[1] == "locate-project":
                    return f"{path / 'Cargo.toml'}\n", None
                return None, "no network" if command[0] == "gem" else None

            with (
                mock.patch.object(online, "attempt", side_effect=attempt),
                mock.patch.dict(online.os.environ),
            ):
                notes = online.prepare(path)
                self.assertEqual(
                    online.os.environ["CARGO_TARGET_DIR"], f"{path}-target/build"
                )
        self.assertEqual(notes, ["no network"])
        self.assertEqual(
            [entry for entry in ran if "locate" not in entry[0]],
            [
                ("go mod download", "repo"),
                ("go mod tidy", "repo"),
                ("go mod download", "repo/with space"),
                ("go mod tidy", "repo/with space"),
                ("rustup toolchain install", "repo/a"),
                ("rustup component add", "repo/a"),
                ("cargo fetch", "repo"),
                ("gem install --user-install", "."),
            ],
        )

    def test_a_download_that_fails_is_told_and_does_not_stop_the_sweep(self):
        here = Path(__file__).parent
        self.assertIn("FileNotFoundError", online.attempt(["no-such-tool"], here)[1])
        self.assertIn(
            "git no-such-command: ", online.attempt(["git", "no-such-command"], here)[1]
        )

    def test_a_repo_cannot_use_more_than_its_time_to_download(self):
        with mock.patch.object(online, "_deadline", 0):
            self.assertIn("used up", online.attempt(["git"], Path(__file__).parent)[1])

    def test_a_config_that_links_nowhere_is_passed_over(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            (path / ".rubocop.yml").symlink_to("gone")
            for command in (["init", "-q"], ["add", "-A"]):
                subprocess.run(["git", *command], cwd=path, check=True)
            self.assertEqual(list(online.ruby(path)), [])


if __name__ == "__main__":
    unittest.main()
