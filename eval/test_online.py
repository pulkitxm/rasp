import subprocess
import tempfile
import time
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

    def test_nested_and_quoted_names_are_read(self):
        for text in (
            "inherit_gem: { rubocop-shopify: rubocop.yml }\n",
            '"plugins":\n  - rubocop-shopify\n',
            "\ufeffplugins: rubocop-shopify\n",
        ):
            self.assertEqual(online.plugins(text), {"rubocop-shopify"}, text)

    def test_a_name_that_is_not_a_known_plugin_is_never_installed(self):
        for name in (
            "evil",
            "rubocop-acme",
            "rubocop-x; rm",
            "--source",
            "../rubocop-x",
            "rubocop",
        ):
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
                if command[1:3] not in (["env", "gempath"], ["toolchain", "list"]):
                    ran.append(
                        (" ".join(command[:3]), str(cwd.relative_to(path.parent)))
                    )
                is_listing = command[:2] in (["gem", "env"], ["rustup", "toolchain"])
                if is_listing and command[2] in ("gempath", "list"):
                    return "/system\n", None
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
                for name in ("GOCACHE", "GOTMPDIR"):
                    folder = Path(online.os.environ[name])
                    self.assertTrue(folder.is_dir())
                    self.assertEqual(folder.parent, online.target(path))
                self.assertEqual(
                    online.os.environ["GEM_PATH"],
                    online.os.pathsep.join([f"{path}-target/gems", "/system"]),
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
                ("gem install --no-document", "."),
                ("go vet ./...", "repo"),
                ("go vet ./...", "repo/with space"),
            ],
        )

    def test_a_download_that_fails_is_told_and_does_not_stop_the_sweep(self):
        here = Path(__file__).parent
        self.assertIn("FileNotFoundError", online.attempt(["no-such-tool"], here)[1])
        self.assertIn(
            "git no-such-command: ", online.attempt(["git", "no-such-command"], here)[1]
        )

    def test_a_command_that_is_stopped_leaves_no_process_behind(self):
        with tempfile.TemporaryDirectory() as folder:
            alive = Path(folder) / "alive"
            script = f"(sleep 2; touch '{alive}') & echo; wait"
            with mock.patch.object(online, "LIMIT_S", 0.5):
                output, note = online.attempt(["sh", "-c", script], folder)
            self.assertIsNone(output)
            self.assertIn("TimeoutExpired", note)
            time.sleep(2.5)
            self.assertFalse(alive.exists())

    def test_a_repo_cannot_use_more_than_its_time_to_download(self):
        with (
            mock.patch.object(online, "_deadline", 0),
            self.assertRaisesRegex(online.OutOfTime, "used up"),
        ):
            online.attempt(["git"], Path(__file__).parent)

    def test_a_slow_first_build_neither_fails_a_repo_nor_uses_up_its_time(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder).resolve() / "repo"
            path.mkdir()
            (path / "go.mod").write_text("")
            for command in (["init", "-q"], ["add", "-A"]):
                subprocess.run(["git", *command], cwd=path, check=True)
            now = [0]

            def attempt(command, _):
                if command[:2] == ["go", "vet"]:
                    now[0] += 500
                    left = Path(online.os.environ["GOTMPDIR"]) / "go-build1" / "b001"
                    left.mkdir(parents=True)
                    (left / "vet.cfg").write_text("")
                    raise online.OutOfTime(online.OUT_OF_TIME)
                return "", None

            with (
                mock.patch.object(online, "attempt", side_effect=attempt),
                mock.patch.object(online, "_spent", 0),
                mock.patch.object(online.time, "monotonic", lambda: now[0]),
                mock.patch.dict(online.os.environ),
            ):
                self.assertEqual(online.prepare(path), [])
                self.assertEqual(now, [500])
                self.assertEqual(online._spent, 0)
                temporary = Path(online.os.environ["GOTMPDIR"])
                self.assertEqual(list(temporary.iterdir()), [])

    def test_what_a_repo_added_is_removed_after_it(self):
        ran = []

        def attempt(command, _):
            ran.append(command)
            return "stable (default)\nnightly-2026-01-01\n", None

        with (
            tempfile.TemporaryDirectory() as folder,
            mock.patch.object(online, "attempt", side_effect=attempt),
            mock.patch.object(online, "_toolchains", {"stable"}),
            mock.patch.object(online, "_before", {"GEM_HOME": "mine", "GOFLAGS": None}),
            mock.patch.dict(online.os.environ, {"GEM_HOME": "x", "GOFLAGS": "y"}),
        ):
            path = Path(folder) / "repo"
            (online.target(path) / "go").mkdir(parents=True)
            online.clean(path)
            self.assertFalse(online.target(path).exists())
            self.assertEqual(online.os.environ["GEM_HOME"], "mine")
            self.assertNotIn("GOFLAGS", online.os.environ)
        self.assertEqual(
            ran[1:], [["rustup", "toolchain", "uninstall", "nightly-2026-01-01"]]
        )

    def test_no_toolchain_is_removed_when_the_first_list_failed(self):
        for listed in ([None, "stable\n"], ["stable\n", None]):
            ran = []

            def attempt(command, _, listed=listed, ran=ran):
                if command[1:3] == ["toolchain", "list"]:
                    return listed.pop(0), "failed"
                ran.append(command)
                return "", None

            with (
                tempfile.TemporaryDirectory() as folder,
                mock.patch.object(online, "attempt", side_effect=attempt),
                mock.patch.object(online, "tracked", return_value=[]),
                mock.patch.dict(online.os.environ),
            ):
                path = Path(folder) / "repo"
                online.prepare(path)
                online.clean(path)
            self.assertEqual(ran, [["gem", "env", "gempath"]])

    def test_a_repo_is_not_checked_after_the_time_to_download_is_used_up(self):
        ran = []

        def done(command, *_):
            ran.append(command[:3])
            return subprocess.CompletedProcess(command, 0, "stable\n", "")

        with (
            tempfile.TemporaryDirectory() as folder,
            mock.patch.object(online, "run", side_effect=done),
            mock.patch.object(online, "tracked", return_value=["go.mod"]),
            mock.patch.object(online, "_spent", online.BUDGET_S + 1),
            mock.patch.dict(online.os.environ),
        ):
            path = Path(folder) / "repo"
            with self.assertRaises(online.OutOfTime):
                online.prepare(path)
            online.clean(path)
        self.assertNotIn(["rustup", "toolchain", "uninstall"], ran)

    def test_a_download_that_the_time_cut_short_stops_the_repo(self):
        slow = subprocess.TimeoutExpired(["go"], 1)
        with mock.patch.object(online, "run", side_effect=slow):
            self.assertIn("TimeoutExpired", online.attempt(["go"], Path())[1])
            with (
                mock.patch.object(online, "_deadline", online.time.monotonic() + 5),
                self.assertRaises(online.OutOfTime),
            ):
                online.attempt(["go"], Path())

    def test_a_failed_connection_is_told_from_a_repo_that_cannot_be_fetched(self):
        for note in (
            "go mod download: TimeoutExpired",
            "cargo fetch: curl: (7) Failed to connect: Connection refused",
            "gem install x: Could not resolve host: rubygems.org",
            "go mod download: reading https://x: 503 Service Unavailable",
            "rustup toolchain install: could not download file from 'https://x'",
            "gem install x: getaddrinfo: Name or service not known",
            "go mod download: unexpected EOF",
            "go mod download: context deadline exceeded",
            "gem install x: bad response Too Many Requests (HTTP 429)",
            "cargo fetch: failed to get successful HTTP response, got 503",
            "cargo fetch: [56] Failure when receiving data from the peer",
        ):
            self.assertTrue(online.UNREACHED.search(note), note)
        for note in (
            "go mod download: x@v1.0.0: invalid version: unknown revision",
            "cargo fetch: error: failed to parse manifest at Cargo.toml",
            "go mod download: x@v1.2.1503 is not known",
            "go mod download: found 503 modules",
        ):
            self.assertFalse(online.UNREACHED.search(note), note)

    def test_the_network_error_is_kept_when_other_lines_follow_it(self):
        told = f"{'x' * 300} connection refused\nerror: could not fetch\n"
        failed = subprocess.CompletedProcess(["cargo"], 1, "", told)
        with mock.patch.object(online, "run", return_value=failed):
            note = online.attempt(["cargo", "fetch"], Path())[1]
        self.assertTrue(online.UNREACHED.search(note), note)
        self.assertLess(len(note), 230)

    def test_a_toolchain_at_a_path_is_never_used(self):
        ran = []

        def attempt(command, folder):
            ran.append((command, folder.name))
            return None, None

        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            for name, text in (("a", 'path = "../bin"'), ("b", 'channel = "stable"')):
                (path / name).mkdir()
                (path / name / "rust-toolchain.toml").write_text(
                    f"[toolchain]\n{text}\n"
                )
            names = ["a/rust-toolchain.toml", "b/rust-toolchain.toml"]
            with (
                mock.patch.object(online, "attempt", side_effect=attempt),
                mock.patch.object(
                    online, "tracked", side_effect=[names, ["a/x/Cargo.toml"]]
                ),
            ):
                self.assertEqual(list(online.rust(path)), [None, None])
        self.assertEqual({folder for _, folder in ran}, {"b"})

    def test_a_download_sees_nothing_of_the_job_and_no_program_of_the_repo(self):
        with mock.patch.dict(
            online.os.environ, {"GITHUB_ENV": "x", "ACTIONS_RUNTIME_TOKEN": "x"}
        ):
            seen = online.environment()
        self.assertFalse(
            [name for name in seen if name.startswith(("GITHUB_", "ACTIONS_"))]
        )
        self.assertEqual((seen["RUSTC"], seen["RUSTC_WRAPPER"]), ("rustc", ""))

    def test_a_config_that_links_nowhere_is_passed_over(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            (path / ".rubocop.yml").symlink_to("gone")
            for command in (["init", "-q"], ["add", "-A"]):
                subprocess.run(["git", *command], cwd=path, check=True)
            self.assertEqual(list(online.ruby(path)), [])


if __name__ == "__main__":
    unittest.main()
