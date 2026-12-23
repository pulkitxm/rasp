import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTICES = ROOT / "THIRD-PARTY-NOTICES.txt"

TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
]

HEADER = """rasp contains the work of others. This file lists it with the license of each part.
scripts/third-party-notices.py writes this file. The source code of every crate below is at
https://crates.io/crates/<name>/<version>.
"""

MIT = """MIT License

Copyright (c) {holders}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""

SAME_REPOSITORY = {
    "https://github.com/astral-sh/ruff": "crates/rasp-ruff/LICENSE",
    "https://github.com/oxc-project/oxc": "crates/rasp-oxlint/LICENSE",
}

IN_TREE = {
    "data/LICENSE-knip": "the plugin list of knip",
    "data/LICENSE-tokei": "the language list of tokei",
    "data/LICENSE-vulture": "the whitelists of vulture",
    "src/files/LICENSE-fd": "parts of fd",
}

IS_LICENSE = re.compile(r"(?i)^(un)?licen[cs]e|^copying|^notice|^copyright|^patents")
NOT_TEXT = {".rs", ".yml", ".yaml", ".html", ".json", ".toml", ".png", ".svg"}
SKIPPED_FOLDERS = {
    "tests",
    "test_data",
    "test",
    "testdata",
    "fixtures",
    "assets",
    ".github",
    "examples",
    "benches",
}


def read(path):
    text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
    text = text.replace("\N{EM DASH}", "-")
    lines = [line.rstrip() for line in text.replace("\r\n", "\n").split("\n")]
    return "\n".join(lines).strip("\n") + "\n"


def linked_packages():
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    for target in TARGETS:
        command += ["--filter-platform", target]
    run = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True)
    metadata = json.loads(run.stdout)
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    members = set(metadata["workspace_members"])
    queue = [metadata["resolve"]["root"]]
    linked = set()
    while queue:
        package = queue.pop()
        if package in linked:
            continue
        linked.add(package)
        for dependency in nodes[package]["deps"]:
            kinds = {kind["kind"] for kind in dependency["dep_kinds"]}
            if None in kinds or (package in members and "build" in kinds):
                queue.append(dependency["pkg"])
    return [packages[package] for package in linked - members]


def license_files(folder):
    found = []
    for path in sorted(folder.rglob("*")):
        inner = path.relative_to(folder).parts
        if SKIPPED_FOLDERS.intersection(inner[:-1]) or not path.is_file():
            continue
        is_named = IS_LICENSE.match(path.name) or "LICENSES" in inner[:-1]
        if is_named and path.suffix not in NOT_TEXT:
            found.append(path)
    return found


def is_choice_with_mit(expression):
    parts = re.split(r"\s+OR\s+|\s*/\s*", expression)
    return "MIT" in parts and " AND " not in expression


def chosen(package):
    folder = Path(package["manifest_path"]).parent
    files = license_files(folder)
    expression = package["license"] or ""
    if " OR " in expression and " AND " not in expression:
        files = [path for path in files if "GPL" not in path.name.upper()]
    if not is_choice_with_mit(expression):
        return files
    mit = [
        path for path in files if path.parent == folder and "MIT" in path.name.upper()
    ]
    if not mit:
        return files
    others = ("APACHE", "UNLICENSE", "BSL", "BSD", "ZLIB", "GPL", "ISC", "CC0", "0BSD")
    return [
        path
        for path in files
        if path.parent != folder
        or not any(name in path.name.upper() for name in others)
    ]


def repository(package):
    link = (package["repository"] or "").removesuffix("/").removesuffix(".git")
    return link.split("/tree/")[0].lower()


def standard_text(package, exact):
    expression = package["license"] or ""
    holders = ", ".join(author.split(" <")[0] for author in package["authors"])
    if "MIT" in re.split(r"\s+OR\s+|\s*/\s*", expression):
        return MIT.format(holders=holders or f"the authors of {package['name']}")
    if expression in exact:
        return exact[expression]
    sys.exit(
        f"third-party-notices: no license text for {package['name']} ({expression})"
    )


def collect():
    texts = {}

    def add(name, expression, text):
        texts.setdefault(text, set()).add(f"{name} ({expression})")

    packages = sorted(
        linked_packages(), key=lambda package: (package["name"], package["version"])
    )
    by_repository = {
        (link, "MIT"): read(ROOT / file) for link, file in SAME_REPOSITORY.items()
    }
    exact = {}
    bare = []
    for package in packages:
        files = [read(path) for path in chosen(package)]
        if not files:
            bare.append(package)
        for text in files:
            add(f"{package['name']} {package['version']}", package["license"], text)
        if len(files) == 1:
            exact.setdefault(package["license"], files[0])
            if repository(package):
                source = (repository(package), package["license"])
                by_repository.setdefault(source, files[0])
    for package in bare:
        text = by_repository.get(
            (repository(package), package["license"])
        ) or standard_text(package, exact)
        add(f"{package['name']} {package['version']}", package["license"], text)

    for path in sorted(ROOT.glob("crates/*/LICENSE*")):
        add(path.parent.name, path.name, read(path))
    for file, name in IN_TREE.items():
        add(name, Path(file).name, read(ROOT / file))
    add(
        "the Rust standard library",
        "MIT OR Apache-2.0",
        MIT.format(holders="The Rust Project Contributors"),
    )
    add(
        "musl, in the Linux binaries",
        "MIT and others",
        read(ROOT / "packaging/notices/musl"),
    )
    return texts


def render():
    entries = sorted((sorted(names), text) for text, names in collect().items())
    line = "=" * 80
    blocks = [HEADER]
    for names, text in entries:
        blocks.append(line + "\n" + "\n".join(names) + "\n" + line + "\n\n" + text)
    return "\n".join(blocks)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--check", action="store_true", help="fail when the file is out of date"
    )
    options = parser.parse_args()
    text = render()
    if not options.check:
        NOTICES.write_text(text, encoding="utf-8", newline="\n")
    elif not NOTICES.is_file() or NOTICES.read_text(encoding="utf-8") != text:
        sys.exit(f"{NOTICES.name} is out of date, run scripts/third-party-notices.py")


main()
