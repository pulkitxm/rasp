#!/usr/bin/env python3
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "THIRD-PARTY-NOTICES.txt"
NAMES = re.compile(r"(licen[sc]e|copying|notice|unlicense|copyright)", re.IGNORECASE)
RULE = "=" * 78


def metadata() -> dict:
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    return json.loads(subprocess.check_output(command, cwd=ROOT))


def shipped(data: dict) -> set[str]:
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    roots = [
        package["id"] for package in data["packages"] if package["name"] == "rasp-cli"
    ]
    seen: set[str] = set()
    while roots:
        package = roots.pop()
        if package in seen:
            continue
        seen.add(package)
        for dep in nodes[package]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                roots.append(dep["pkg"])
    return seen


def texts(package: dict) -> list[str]:
    folder = Path(package["manifest_path"]).parent
    files = {
        path
        for path in folder.iterdir()
        if path.is_file()
        and NAMES.match(path.name)
        and path.suffix.lower() not in {".rs", ".toml", ".py", ".json"}
    }
    if package.get("license_file"):
        named = (folder / package["license_file"]).resolve()
        if named.is_file():
            files.add(named)
    return [clean(path.read_text("utf-8", "replace")) for path in sorted(files)]


def clean(text: str) -> str:
    text = text.replace("\ufeff", "").replace("\N{EM DASH}", "-")
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def render(data: dict) -> str:
    wanted = shipped(data)
    packages = [
        package
        for package in data["packages"]
        if package["id"] in wanted and package["name"] != "rasp-cli"
    ]
    licenses: dict[str, str] = {}
    groups: dict[str, set[str]] = {}
    for package in packages:
        name = package["name"]
        licenses[name] = package.get("license") or "see the text below"
        for text in texts(package):
            groups.setdefault(text, set()).add(name)
    for path in sorted((ROOT / "data").glob("LICENSE-*")):
        text = clean(path.read_text("utf-8", "replace"))
        groups.setdefault(text, set()).add(path.name.removeprefix("LICENSE-"))
    parts = [
        "rasp contains code from the projects below. Each one keeps its own license.",
        "scripts/third-party-notices.py writes this file from Cargo.lock.",
        "",
        *(f"{name}: {license}" for name, license in sorted(licenses.items())),
    ]
    for text, names in sorted(
        groups.items(), key=lambda group: (sorted(group[1]), group[0])
    ):
        parts += ["", RULE, ", ".join(sorted(names)), RULE, "", text]
    return "\n".join(parts) + "\n"


def main() -> int:
    text = render(metadata())
    if "--check" in sys.argv[1:]:
        if TARGET.is_file() and TARGET.read_text("utf-8") == text:
            return 0
        print(
            f"{TARGET.name} is out of date, run scripts/third-party-notices.py",
            file=sys.stderr,
        )
        return 1
    TARGET.write_bytes(text.encode())
    return 0


if __name__ == "__main__":
    sys.exit(main())
