#!/usr/bin/env python3
import html
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = [
    "aarch64-apple-darwin",
    "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-musl",
]
LICENSE_FILE = re.compile(
    r"(licen[cs]e|copying|notice|unlicense|copyright|third[-_]?party)(?!.*\.(rs|py|js|json|ya?ml|toml|snap)$)",
    re.IGNORECASE,
)
LICENSE_FOLDER = re.compile(r"licen[cs]es", re.IGNORECASE)
NOT_LINKED = {"assets", "test", "test_data", "tests"}
COPYLEFT = re.compile(r"[AL]?GPL", re.IGNORECASE)
SAME_LICENSE_AS = {
    "https://github.com/astral-sh/ruff": "rasp-ruff",
    "https://github.com/servo/stylo": "cssparser",
}
SOURCE_HEADERS = {
    "pcre2-sys": [
        "upstream/src/pcre2_compile.c",
        "upstream/deps/sljit/sljit_src/sljitLir.c",
    ],
}
RULE = "=" * 80


def run(*command: str) -> str:
    return subprocess.run(
        command, cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8"
    ).stdout


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def linked_crates() -> list[dict]:
    platforms = [part for target in TARGETS for part in ("--filter-platform", target)]
    metadata = json.loads(
        run("cargo", "metadata", "--locked", "--format-version", "1", *platforms)
    )
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node["deps"] for node in metadata["resolve"]["nodes"]}
    todo = [key for key, package in packages.items() if package["name"] == "rasp-cli"]
    linked = set()
    while todo:
        key = todo.pop()
        if key in linked:
            continue
        linked.add(key)
        todo += [
            dep["pkg"]
            for dep in nodes[key]
            if any(kind["kind"] != "dev" for kind in dep["dep_kinds"])
        ]
    return sorted(
        (packages[key] for key in linked),
        key=lambda package: (package["name"], package["version"]),
    )


def alternatives(expression: str) -> list[list[str]]:
    tokens = re.findall(r"[()]|[^\s()]+", expression.replace("/", " OR "))

    def either() -> list[list[str]]:
        found = both()
        while tokens[:1] == ["OR"]:
            tokens.pop(0)
            found += both()
        return found

    def both() -> list[list[str]]:
        found = one()
        while tokens[:1] == ["AND"]:
            tokens.pop(0)
            right = one()
            found = [first + second for first in found for second in right]
        return found

    def one() -> list[list[str]]:
        token = tokens.pop(0)
        if token == "(":
            found = either()
            tokens.pop(0)
            return found
        if tokens[:1] == ["WITH"]:
            token = " ".join([token, *tokens[:2]])
            del tokens[:2]
        return [[token]]

    return either()


def permissive(package: dict) -> list[list[str]]:
    return [
        names
        for names in alternatives(package["license"])
        if not any(COPYLEFT.match(name) for name in names)
    ]


def license_files(package: dict) -> list[tuple[str, str]]:
    folder = Path(package["manifest_path"]).parent
    own = package["name"] == "rasp-cli"
    paths = {
        path
        for start in ([folder / "data", folder / "src"] if own else [folder])
        for path in start.rglob("*")
        if "GPL" not in path.name.upper()
        and NOT_LINKED.isdisjoint(path.relative_to(folder).parts)
        and (
            LICENSE_FILE.match(path.name) or LICENSE_FOLDER.fullmatch(path.parent.name)
        )
    }
    if package["license_file"]:
        paths.add(folder / package["license_file"])
    texts = [
        (path.relative_to(folder).as_posix(), read(path))
        for path in paths
        if path.is_file()
    ]
    for name in SOURCE_HEADERS.get(package["name"], []):
        comments = re.findall(r"/\*(.*?)\*/", read(folder / name), re.DOTALL)
        header = next(text for text in comments if "Redistribution" in text)
        texts.append((name, re.sub(r"^ \* ?", "", header, flags=re.MULTILINE)))
    return sorted(texts)


def repository(package: dict) -> str:
    return (package["repository"] or "").split("/tree/")[0].removesuffix(".git")


def standard_text(documents: Path, name: str) -> str | None:
    path = documents / "licenses" / f"{name}.txt"
    if not path.is_file():
        return None
    return re.sub(r"<year> <.*>", "the authors named above", read(path))


def crate_texts(crates: list[dict], documents: Path) -> list[tuple[str, str]]:
    files = {package["id"]: license_files(package) for package in crates}
    by_name = {package["name"]: files[package["id"]] for package in crates}
    by_repository = {}
    for package in crates:
        if files[package["id"]] and repository(package):
            by_repository.setdefault(
                (repository(package), package["license"]), files[package["id"]]
            )
    texts, problems = [], []
    for package in crates:
        name = f"{package['name']} {package['version']}"
        found = files[package["id"]]
        origin = repository(package)
        if package["license"] and not permissive(package):
            problems.append(f"{name} is only available under {package['license']}")
        elif found:
            texts += [(f"{name}: {path}", text) for path, text in found]
        elif package["license"] and package["source"]:
            borrowed = by_repository.get((origin, package["license"])) or by_name.get(
                SAME_LICENSE_AS.get(origin)
            )
            if borrowed:
                texts += [
                    (f"{name}: license of {origin}", text) for _, text in borrowed
                ]
                continue
            choices = (
                [standard_text(documents, license) for license in names]
                for names in permissive(package)
            )
            standard = next((choice for choice in choices if all(choice)), None)
            if standard is None:
                problems.append(f"{name} has no text for {package['license']}")
                continue
            authors = (
                ", ".join(author.split("<")[0].strip() for author in package["authors"])
                or f"the contributors to {origin}"
            )
            texts += [(f"{name}: by {authors}", text) for text in standard]
        else:
            problems.append(f"{name} has no license file")
    if problems:
        sys.exit("\n".join(f"third-party-notices: {problem}" for problem in problems))
    return texts


def standard_library_texts(documents: Path) -> list[tuple[str, str]]:
    page = read(documents / "COPYRIGHT-library.html")
    in_tree, *dependencies = re.split(r"<h3>\W*(.*?)</h3>", page)
    plain = html.unescape(
        re.sub(r"<style.*?</style>|<[^>]*>", "", in_tree, flags=re.DOTALL)
    )
    summary = "\n".join(line.strip() for line in plain.splitlines() if line.strip())
    texts = [("Rust standard library", summary)]
    names = set(
        re.findall(
            r"[\w.-]+", " ".join(re.findall(r"^License: (.*)", summary, re.MULTILINE))
        )
    )
    for name in sorted(names):
        text = standard_text(documents, name)
        if text:
            texts.append((f"Rust standard library: {name}", text))
    for name, section in zip(dependencies[::2], dependencies[1::2]):
        for path, text in re.findall(
            r"<summary><code>(.*?)</code></summary>\s*<pre>(.*?)</pre>",
            section,
            re.DOTALL,
        ):
            texts.append(
                (f"Rust standard library: {name}: {path}", html.unescape(text))
            )
    return texts


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("usage: scripts/third-party-notices.py <out-file>")
    out = Path(sys.argv[1])
    documents = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust"
    crates = linked_crates()
    grouped = {}
    for user, text in crate_texts(crates, documents) + standard_library_texts(
        documents
    ):
        lines = [line.rstrip() for line in text.splitlines()]
        grouped.setdefault(" ".join(text.split()), ("\n".join(lines).strip("\n"), []))[
            1
        ].append(user)
    index = [
        f"{package['name']} {package['version']} | {package['license'] or package['license_file']} | "
        + (
            f"https://crates.io/crates/{package['name']}/{package['version']}"
            if package["source"]
            else package["repository"] or ""
        )
        for package in crates
    ]
    parts = [
        "Third-party notices for rasp\n\n"
        "The rasp binary contains code from the crates below and from the Rust standard library.\n"
        "Each line names a crate, its license and where its source code is.\n"
        "Where a crate offers a choice of licenses, rasp does not choose a GNU license.\n"
        "The license texts follow the list, each one below the names of what it covers.\n\n"
        + "\n".join(index)
    ]
    parts += ["\n".join(users) + "\n\n" + text for text, users in grouped.values()]
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(f"\n\n{RULE}\n\n".join(parts) + "\n", encoding="utf-8", newline="\n")
    print(
        f"{out}: {len(crates)} crates, {len(grouped)} license texts, {out.stat().st_size} bytes"
    )


if __name__ == "__main__":
    main()
