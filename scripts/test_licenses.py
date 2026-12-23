import contextlib
import importlib.util
import io
import lzma
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(
        name.replace("-", "_"), SCRIPTS / f"{name}.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


licenses = load("licenses")
checker = load("check-package-licenses")
EXPECTED = {"LICENSE": b"own\n", "THIRD-PARTY-LICENSES.txt": b"others\n"}


def tar_bytes(files):
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w") as archive:
        for name, content in files.items():
            member = tarfile.TarInfo(name)
            member.size = len(content)
            archive.addfile(member, io.BytesIO(content))
    return buffer.getvalue()


def write_package(path, folder, files):
    named = {folder + name: content for name, content in files.items()}
    if path.name.endswith((".zip", ".whl")):
        with zipfile.ZipFile(path, "w") as archive:
            for name, content in named.items():
                archive.writestr(name, content)
    elif path.name.endswith(".deb"):
        body = lzma.compress(tar_bytes({f"./{name}": named[name] for name in named}))
        header = f"{'data.tar.xz':<16}{'0':<12}{'0':<6}{'0':<6}{'100644':<8}{len(body):<10}`\n"
        path.write_bytes(b"!<arch>\n" + header.encode() + body + b"\n" * (len(body) % 2))
    elif path.name.endswith(".tgz"):
        with tarfile.open(path, "w:gz") as archive:
            for name, content in named.items():
                member = tarfile.TarInfo(name)
                member.size = len(content)
                archive.addfile(member, io.BytesIO(content))
    else:
        path.write_bytes(lzma.compress(tar_bytes(named)))


KINDS = {
    "rasp-x86_64-unknown-linux-musl.tar.xz": "",
    "rasp-x86_64-pc-windows-msvc.zip": "",
    "rasp_cli-1.2.3-py3-none-any.whl": "rasp_cli-1.2.3.dist-info/licenses/",
    "pulkitxm-rasp-linux-x64-1.2.3.tgz": "package/",
    "rasp_1.2.3.orig.tar.xz": "rasp-1.2.3/",
    "rasp-x86_64.deb": "usr/share/licenses/rasp/",
}


class Packages(unittest.TestCase):
    def setUp(self):
        self.work = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.work)

    def test_every_kind_passes_with_both_files(self):
        for name, folder in KINDS.items():
            path = self.work / name
            write_package(path, folder, EXPECTED)
            self.assertEqual(checker.problems(path, EXPECTED), [], name)

    def test_a_missing_or_changed_file_is_reported(self):
        for name, folder in KINDS.items():
            path = self.work / name
            write_package(path, folder, {"LICENSE": b"own\n"})
            self.assertEqual(len(checker.problems(path, EXPECTED)), 1, name)
            write_package(
                path, folder, {**EXPECTED, "THIRD-PARTY-LICENSES.txt": b"old\n"}
            )
            self.assertIn("differs", checker.problems(path, EXPECTED)[0], name)

    def test_a_file_in_the_wrong_folder_does_not_count(self):
        path = self.work / "rasp-x86_64.deb"
        write_package(path, "usr/share/doc/rasp/", EXPECTED)
        self.assertEqual(len(checker.problems(path, EXPECTED)), 2)

    def test_an_installed_folder_is_read(self):
        folder = self.work / "rasp"
        folder.mkdir()
        (folder / "LICENSE").write_bytes(b"own\n")
        self.assertEqual(len(checker.problems(folder, EXPECTED)), 1)
        (folder / "THIRD-PARTY-LICENSES.txt").write_bytes(b"others\n")
        self.assertEqual(checker.problems(folder, EXPECTED), [])


class Refusal(unittest.TestCase):
    def test_copyleft_and_source_available_licenses_are_refused(self):
        for expression in [
            "GPL-2.0-only",
            "GPL-3.0-or-later",
            "LGPL-2.1-or-later",
            "AGPL-3.0-only",
            "SSPL-1.0",
            "BUSL-1.1",
            "MIT AND GPL-2.0-only",
            "(MIT OR Apache-2.0) AND LGPL-3.0-only",
            "GPL-2.0-only WITH Classpath-exception-2.0",
        ]:
            self.assertTrue(licenses.refused(expression), expression)

    def test_a_permissive_choice_is_not_refused(self):
        for expression in [
            "MIT",
            "MIT OR GPL-2.0-only",
            "LGPL-2.1-or-later OR Apache-2.0 OR MIT",
            "(MIT OR Apache-2.0) AND Unicode-3.0",
        ]:
            self.assertFalse(licenses.refused(expression), expression)

    def test_the_chosen_license_of_a_choice(self):
        self.assertEqual(licenses.choose("GPL-2.0-only OR MIT", []), ["MIT"])
        self.assertEqual(
            licenses.choose("(MIT OR Apache-2.0) AND Unicode-3.0", []),
            ["MIT", "Unicode-3.0"],
        )

    def test_a_package_without_an_spdx_license_is_refused(self):
        with contextlib.suppress(SystemExit):
            licenses.refuse([{"name": "a", "version": "1", "license": None}])
            self.fail("accepted a package without a license")

    def test_the_script_refuses_a_workspace_with_a_gpl_dependency(self):
        for kind in ["dependencies", "build-dependencies"]:
            with self.subTest(kind=kind):
                result = run_in_workspace(kind, "GPL-3.0-only")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("bad 1.0.0 is under `GPL-3.0-only`", result.stderr)


def run_in_workspace(kind, license_name):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        for crate, manifest in {
            ".": (
                '[package]\nname = "top"\nversion = "1.0.0"\nedition = "2021"\n'
                f'license = "MIT"\n[{kind}]\nbad = {{ path = "bad" }}\n'
            ),
            "bad": (
                '[package]\nname = "bad"\nversion = "1.0.0"\nedition = "2021"\n'
                f'license = "{license_name}"\n'
            ),
        }.items():
            (root / crate / "src").mkdir(parents=True, exist_ok=True)
            (root / crate / "src" / "lib.rs").write_text("")
            (root / crate / "Cargo.toml").write_text(manifest)
        (root / "scripts").mkdir()
        shutil.copy(SCRIPTS / "licenses.py", root / "scripts")
        subprocess.run(
            ["cargo", "generate-lockfile", "--offline"],
            cwd=root,
            check=True,
            capture_output=True,
            timeout=300,
        )
        return subprocess.run(
            [sys.executable, str(root / "scripts" / "licenses.py")],
            capture_output=True,
            encoding="utf-8",
            timeout=600,
        )


if __name__ == "__main__":
    unittest.main()
