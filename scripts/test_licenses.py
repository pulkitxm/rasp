import contextlib
import importlib.util
import io
import json
import lzma
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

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
        path.write_bytes(
            b"!<arch>\n" + header.encode() + body + b"\n" * (len(body) % 2)
        )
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
            "GPL",
            "GPLv3",
            "AGPL3",
            "gpl-2.0+",
            "mit and gpl-3.0-only",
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

    def test_an_expression_that_cannot_be_read_is_refused(self):
        for expression in [
            "MIT , GPL-3.0",
            "MIT GPL-3.0-only",
            "(MIT) GPL-3.0",
            "MIT & GPL-3.0",
        ]:
            with self.subTest(expression), self.assertRaises(SystemExit):
                licenses.refused(expression)

    def test_a_header_with_more_than_a_copyright_is_kept(self):
        terms = "Permission is hereby granted, free of charge.\n"
        self.assertEqual(
            licenses.parts(f"MIT License\n\nCopyright (c) 2020 A\n\n{terms}"),
            (["Copyright (c) 2020 A"], terms.strip()),
        )
        text = (
            f"Files under x/ are taken from another project.\nCopyright (c) B\n{terms}"
        )
        self.assertEqual(licenses.parts(text), ([], text))

    def test_a_package_without_an_spdx_license_is_refused(self):
        with self.assertRaises(SystemExit):
            licenses.refuse([{"name": "a", "version": "1", "license": None}])

    def test_the_script_refuses_a_workspace_with_a_gpl_dependency(self):
        for kind in ["dependencies", "build-dependencies"]:
            with self.subTest(kind=kind), workspace(kind, "GPL-3.0-only") as root:
                result = generate(root)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("bad 1.0.0 is under `GPL-3.0-only`", result.stderr)


class Components(unittest.TestCase):
    def test_a_vendored_crate_that_no_component_lists_is_refused(self):
        with workspace("dependencies", "MIT", manifest="") as root:
            vendor(root, "MIT")
            result = generate(root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("crates/ported is in neither a component", result.stderr)

    def test_the_license_field_of_a_vendored_crate_must_be_exact(self):
        with workspace("dependencies", "MIT", manifest=PORTED) as root:
            vendor(root, "MIT")
            result = generate(root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("crates/ported/Cargo.toml says `MIT`", result.stderr)

    def test_a_choice_of_licenses_is_not_the_same_as_all_of_them(self):
        for field in ["MIT OR LicenseRef-Lab", "LicenseRef-Lab OR MIT"]:
            with (
                self.subTest(field=field),
                workspace("dependencies", "MIT", manifest=PORTED) as root,
            ):
                vendor(root, field)
                result = generate(root)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(f"crates/ported/Cargo.toml says `{field}`", result.stderr)

    def test_a_component_under_a_copyleft_license_is_refused(self):
        manifest = PORTED.replace("LicenseRef-Lab", "LGPL-2.1-only")
        with workspace("dependencies", "MIT", manifest=manifest) as root:
            vendor(root, "MIT AND LGPL-2.1-only")
            result = generate(root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("must not be part of rasp", result.stderr)

    def test_a_component_for_a_crate_that_is_gone_is_refused(self):
        manifest = PORTED + 'stands_for = ["gone"]\n'
        with workspace("dependencies", "MIT", manifest=manifest) as root:
            vendor(root, "MIT AND LicenseRef-Lab")
            result = generate(root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("stands for gone, which is not linked", result.stderr)

    def test_a_component_needs_the_text_of_its_license(self):
        manifest = PORTED.replace("LicenseRef-Lab", "Apache-2.0")
        with workspace("dependencies", "MIT", manifest=manifest) as root:
            vendor(root, "MIT AND Apache-2.0")
            result = generate(root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("no text of Apache-2.0 for Lab port 1.0", result.stderr)

    def test_an_acknowledgement_reaches_the_file_and_the_site(self):
        with workspace("dependencies", "MIT", manifest=PORTED) as root:
            vendor(root, "MIT AND LicenseRef-Lab")
            result = generate(root)
            self.assertEqual(result.returncode, 0, result.stderr)
            text = (root / "THIRD-PARTY-LICENSES.txt").read_text("utf-8")
            site = json.loads((root / "site/src/data/licenses.json").read_text("utf-8"))
            self.assertLess(text.index("Acknowledgements"), text.index("The Lab text"))
            self.assertIn("This product includes software of the Lab.", text)
            self.assertEqual(
                site["acknowledgements"],
                [
                    {
                        "name": "Lab port 1.0",
                        "text": "This product includes software of the Lab.",
                    }
                ],
            )
            self.assertEqual(site["expression"], "MIT AND LicenseRef-Lab")
            self.assertEqual(generate(root, "--check").returncode, 0)
            (root / "crates/ported/LICENSE").write_text("The Lab text, changed\n")
            stale = generate(root, "--check")
            self.assertNotEqual(stale.returncode, 0)
            self.assertIn("is out of date", stale.stderr)


class Holders(unittest.TestCase):
    def test_a_crate_without_its_license_file_is_refused(self):
        with self.assertRaises(SystemExit) as stopped:
            notices_of({"LICENSE": MIT_TEXT}, {})
        self.assertIn("no text of MIT for leaf", str(stopped.exception))

    def test_copyright_files_and_third_party_notices_are_carried(self):
        text = notices_of(
            {
                "LICENSE-MIT": MIT_TEXT,
                "COPYING": "Copyright 2016 A Holder\n",
                "THIRD_PARTY": "Adapted from the work of B Holder\n",
            }
        )
        self.assertIn("Copyright 2016 A Holder", text)
        self.assertIn("Adapted from the work of B Holder", text)

    def test_a_repository_covers_only_its_own_crates(self):
        components = [{"name": "Mono", "repository": "https://github.com/lab/mono"}]
        for address, found in [
            ("https://github.com/lab/mono", True),
            ("https://github.com/lab/mono.git", True),
            ("https://github.com/lab/mono-tools", False),
            ("https://github.com/lab/other", False),
        ]:
            with self.subTest(address=address):
                package = {"name": "leaf", "repository": address}
                self.assertEqual(
                    licenses.stand_in(components, package) is not None, found
                )


MIT_TEXT = """Permission is hereby granted, free of charge, to any person, provided
that the above copyright notice is kept.
"""


def notices_of(*crates):
    with tempfile.TemporaryDirectory() as folder:
        packages = []
        for at, files in enumerate(crates):
            name = "leaf" if at == len(crates) - 1 else f"other{at}"
            (Path(folder) / name).mkdir()
            for file_name, content in files.items():
                (Path(folder) / name / file_name).write_text(content)
            packages.append(
                {
                    "name": name,
                    "version": "1.0.0",
                    "license": "MIT",
                    "repository": f"https://github.com/lab/{name}",
                    "authors": ["Somebody"],
                    "manifest_path": str(Path(folder) / name / "Cargo.toml"),
                }
            )
        with (
            mock.patch.object(
                licenses, "resolved_packages", return_value=(packages, [])
            ),
            mock.patch.object(licenses, "manifest", return_value=([], [])),
            mock.patch.object(licenses, "check_crates"),
            mock.patch.object(licenses, "check_kept"),
        ):
            return licenses.generate()[0]


PORTED = """
[[component]]
name = "Lab port"
url = "https://example.org/lab"
version = "1.0"
commit = "0123456789012345678901234567890123456789"
license = "LicenseRef-Lab"
paths = ["crates/ported"]
files = ["crates/ported/LICENSE"]
acknowledgement = "This product includes software of the Lab."
"""


def write_crate(folder, name, license_name, extra=""):
    (folder / "src").mkdir(parents=True, exist_ok=True)
    (folder / "src" / "lib.rs").write_text("")
    (folder / "Cargo.toml").write_text(
        f'[package]\nname = "{name}"\nversion = "1.0.0"\nedition = "2021"\n'
        f'license = "{license_name}"\n{extra}'
    )


@contextlib.contextmanager
def workspace(kind, license_name, manifest=""):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        write_crate(root, "top", "MIT", f'[{kind}]\nbad = {{ path = "bad" }}\n')
        write_crate(root / "bad", "bad", license_name)
        (root / "packaging" / "licenses").mkdir(parents=True)
        (root / "packaging" / "licenses" / "components.toml").write_text(manifest)
        (root / "LICENSE").write_text("own\n")
        (root / "scripts").mkdir()
        shutil.copy(SCRIPTS / "licenses.py", root / "scripts")
        yield root


def vendor(root, license_name):
    write_crate(root / "crates" / "ported", "ported", license_name)
    (root / "crates" / "ported" / "LICENSE").write_text("The Lab text\n")
    manifest = root / "Cargo.toml"
    manifest.write_text(
        manifest.read_text().replace(
            'bad = { path = "bad" }',
            'bad = { path = "bad" }\nported = { path = "crates/ported" }',
        )
    )


def generate(root, *arguments):
    subprocess.run(
        ["cargo", "generate-lockfile", "--offline"],
        cwd=root,
        check=True,
        capture_output=True,
        timeout=300,
    )
    return subprocess.run(
        [sys.executable, str(root / "scripts" / "licenses.py"), *arguments],
        capture_output=True,
        encoding="utf-8",
        timeout=600,
        check=False,
    )


if __name__ == "__main__":
    unittest.main()
