import argparse
import base64
import concurrent.futures
import hashlib
import io
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent
PACKAGES = ROOT / "markup/packages.json"
HOME = Path(os.environ.get("RASP_MARKUP_HOME", ROOT / "results/markup"))
ENDINGS = {
    "svelte": {".svelte"},
    "styles": {".scss", ".less", ".css", ".html", ".htm"},
    "vue": {".vue"},
    "astro": {".astro"},
}
LARGEST_FILE = 600_000
FILES_PER_PACKAGE = 400
WORKERS = 4


def is_wanted(kind, name, size):
    path = Path(name)
    return (
        path.suffix.lower() in ENDINGS[kind]
        and ".min." not in name
        and size <= LARGEST_FILE
        and ".." not in path.parts
        and not path.is_absolute()
    )


def matches(data, integrity):
    kind, _, digest = integrity.partition("-")
    return base64.b64encode(hashlib.new(kind, data).digest()).decode() == digest


def files_of(kind, archive):
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        for member in tar:
            if member.isfile() and is_wanted(kind, member.name, member.size):
                yield member.name.split("/", 1)[-1], tar.extractfile(member).read()


def selected(archives):
    seen = set()
    for package, archive in archives:
        taken = 0
        for name, data in files_of(package["kind"], archive):
            digest = hashlib.sha256(data).digest()
            if digest in seen or taken == FILES_PER_PACKAGE:
                continue
            seen.add(digest)
            taken += 1
            folder = f"{package['name'].replace('/', '+')}@{package['version']}"
            yield Path(package["kind"], folder, name), data


def download(package):
    name, version = package["name"], package["version"]
    file = f"{name.rsplit('/', 1)[-1]}-{version}.tgz"
    url = f"https://registry.npmjs.org/{name}/-/{file}"
    with urllib.request.urlopen(url, timeout=120) as answer:
        data = answer.read()
    if not matches(data, package["integrity"]):
        raise ValueError(f"{name}@{version} does not have the recorded content")
    return data


def recorded(listed):
    for kind, packages in listed.items():
        for name, integrity in packages.items():
            name, _, version = name.rpartition("@")
            yield dict(kind=kind, name=name, version=version, integrity=integrity)


def fetch():
    packages = list(recorded(json.loads(PACKAGES.read_text())))
    with concurrent.futures.ThreadPoolExecutor(WORKERS * 2) as pool:
        archives = zip(packages, pool.map(download, packages))
        count = Counter()
        for path, data in selected(archives):
            target = HOME / "source" / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            count[path.parts[0]] += 1
    print("files", dict(count))
    tools = HOME / "tools"
    tools.mkdir(parents=True, exist_ok=True)
    for file in ("package.json", "package-lock.json", "compare.mjs"):
        shutil.copyfile(ROOT / "markup" / file, tools / file)
    subprocess.run(["npm", "ci", "--ignore-scripts"], cwd=tools, check=True)


def node(step, *arguments):
    shutil.copyfile(ROOT / "markup/compare.mjs", HOME / "tools/compare.mjs")
    command = ["node", "compare.mjs", step, *map(str, arguments)]
    done = subprocess.run(
        command, cwd=HOME / "tools", check=True, capture_output=True, text=True
    )
    print(done.stdout, end="", flush=True)
    return done.stdout


def summary(rows, changed):
    lines = ["| files | same as Prettier | different | refused by Prettier |"]
    lines.append("| --- | ---: | ---: | ---: |")
    total = Counter()
    for ending, row in rows:
        total.update(row)
        lines.append(table_row(f"`{ending}`", row))
    lines.append(table_row("all", total))
    lines.append(f"\nChanged by a second run: {changed}\n\n")
    return "\n".join(lines)


def table_row(name, row):
    counts = (row["same"], row["different"], row["refused by Prettier"])
    return f"| {name} | " + " | ".join(map(str, counts)) + " |"


def report(text):
    target = os.environ.get("GITHUB_STEP_SUMMARY")
    if target:
        with open(target, "a", encoding="utf-8") as file:
            file.write(text)


def contents(folder):
    return {
        str(path.relative_to(folder)): path.read_bytes()
        for path in sorted(folder.rglob("*"))
        if path.is_file()
    }


def identical(ours, theirs):
    count = {}
    for name, data in ours.items():
        row = count.setdefault(Path(name).suffix, Counter())
        if name not in theirs:
            row["refused by Prettier"] += 1
        else:
            row["same" if data == theirs[name] else "different"] += 1
    return count


def formatted(rasp, files):
    environment = {**os.environ, "RASP_NO_CACHE": "1", "NO_COLOR": "1"}
    with tempfile.TemporaryDirectory(dir=HOME) as folder:
        plain = {
            name: Path(folder, plain_name(at, name)) for at, name in enumerate(files)
        }
        for name, path in plain.items():
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(files[name])
        command = [rasp, "fmt", "."]
        done = subprocess.run(command, cwd=folder, env=environment, capture_output=True)
        print("rasp fmt", done.stdout.decode().strip().splitlines()[-1])
        return {name: path.read_bytes() for name, path in plain.items()}


def plain_name(at, name):
    return f"p{at // 500}/f{at}{Path(name).suffix}"


def check(rasp, name):
    folder = HOME / "formatted" / name
    if folder.exists():
        raise SystemExit(f"{folder} exists, choose another name")
    once = formatted(rasp, contents(HOME / "source"))
    again = formatted(rasp, once)
    changed = [name for name in once if once[name] != again[name]]
    print("changed by a second run", len(changed), *changed[:10])
    theirs = contents(HOME / "prettier")
    rows = sorted(identical(once, theirs).items())
    for ending, row in rows:
        print("against Prettier", ending, dict(row), flush=True)
    report(summary(rows, len(changed)))
    for path, data in once.items():
        target = folder / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    compiled = node("compile", HOME / "source", folder, HOME / f"{name}.json")
    report(f"```text\n{compiled}```\n")


def main():
    parser = argparse.ArgumentParser(
        description="Format the pages and styles of public packages, compare them"
        " with Prettier and compile them before and after",
    )
    steps = parser.add_subparsers(dest="step", required=True)
    steps.add_parser("fetch", help="download the packages and the tools")
    steps.add_parser("prettier", help="format every file with Prettier")
    checked = steps.add_parser("check", help="format every file with rasp and judge it")
    checked.add_argument("rasp", type=Path)
    checked.add_argument("name")
    arguments = parser.parse_args()
    if arguments.step == "fetch":
        fetch()
    elif arguments.step == "prettier":
        node("prettier", HOME / "source", HOME / "prettier")
    else:
        check(arguments.rasp.resolve(), arguments.name)


if __name__ == "__main__":
    main()
