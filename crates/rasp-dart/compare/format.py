import argparse
import collections
import concurrent.futures
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

NEWEST = (3, 14)
UNPARSED = re.compile(r"^line \d+, column \d+ of (.+?): ", re.MULTILINE)


def lower_bound(pubspec):
    text = re.sub(r"\s+#.*", "", pubspec.read_text("utf-8", "replace"))
    sdk = re.search(
        r"^environment:\s*\n(?:[ \t]+.*\n|\s*\n)*?[ \t]+sdk:(.*)$", text, re.MULTILINE
    )
    found = sdk and re.search(r"(?:>=?|\^|^)\s*(\d+)\.(\d+)", sdk[1].strip(" \t\"'"))
    return min((int(found[1]), int(found[2])), NEWEST) if found else None


def package_name(pubspec):
    found = re.search(
        r"^name:\s*[\"']?(\w+)", pubspec.read_text("utf-8", "replace"), re.MULTILINE
    )
    return found[1] if found else None


def configure(root):
    pubspecs = [
        path
        for path in root.rglob("pubspec.yaml")
        if not any(part.startswith(".") for part in path.relative_to(root).parts)
    ]
    top = {package_name(p): p.parent for p in pubspecs if p.parent.parent == root}
    for pubspec in pubspecs:
        name = package_name(pubspec)
        packages = []
        for other, folder in {**top, name: pubspec.parent}.items():
            version = lower_bound(folder / "pubspec.yaml")
            if other is None or version is None and other != name:
                continue
            entry = {
                "name": other,
                "rootUri": os.path.relpath(folder, pubspec.parent / ".dart_tool"),
                "packageUri": "lib/",
            }
            if version:
                entry["languageVersion"] = f"{version[0]}.{version[1]}"
            packages.append(entry)
        tool = pubspec.parent / ".dart_tool"
        tool.mkdir(exist_ok=True)
        config = {"configVersion": 2, "packages": packages}
        (tool / "package_config.json").write_text(json.dumps(config))


def forget(root):
    for tool in list(root.rglob(".dart_tool")):
        (tool / "package_config.json").unlink(missing_ok=True)


def official(dart, folder):
    run = subprocess.run(
        [dart, "format", "."],
        cwd=folder,
        capture_output=True,
        text=True,
        timeout=1800,
        check=False,
    )
    rejected = {str((folder / name).resolve()) for name in UNPARSED.findall(run.stderr)}
    crashed = run.returncode not in (0, 65)
    return folder.name, rejected, run.stderr[-2000:] if crashed else ""


def wants(corpus):
    include = re.compile(r"package:([a-z0-9_]+)/")
    names = set()
    for path in corpus.rglob("*.yaml"):
        if path.name.startswith("analysis_options") and path.is_file():
            text = path.read_text("utf-8", "replace")
            for line in text.splitlines():
                if line.startswith(("include:", "  - package:", "- package:")):
                    names.update(include.findall(line))
    return names


def report(options, title, ours, theirs, rejected):
    run = subprocess.run(
        [options.compare, ours, theirs], capture_output=True, text=True, check=True
    )
    (options.work / f"{title.replace(' ', '-')}.tsv").write_text(run.stdout)
    refused = set(rejected["files"])
    counts = collections.Counter()
    problems = []
    for line in run.stdout.splitlines():
        name, _, _, status = line.split("\t")
        if status == "same":
            kind = "rejected by both" if name in refused else "identical"
        elif status.startswith("rejected") and name in refused:
            kind = "rejected by both"
        elif name.split("/")[0] in rejected["crashes"]:
            kind = "left out, dart format stopped with an error in the package"
        else:
            kind = status.split(" ")[0]
            problems.append(f"{title}\t{name}\t{status}")
        counts[kind] += 1
    for kind, count in sorted(counts.items()):
        print(f"{count:7} {kind}, {title}")
    return problems


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("corpus", type=pathlib.Path)
    parser.add_argument("work", type=pathlib.Path)
    parser.add_argument("--dart", default="dart")
    parser.add_argument("--compare", default="target/release/examples/compare")
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    options = parser.parse_args()
    version = subprocess.run(
        [options.dart, "--version"], capture_output=True, text=True, check=False
    )
    if version.returncode:
        sys.exit("the comparison did not run: there is no Dart SDK")
    ours = (options.work / "ours").resolve()
    theirs = (options.work / "official").resolve()
    rejections = options.work / "rejected.json"
    if not rejections.is_file():
        shutil.copytree(options.corpus, ours, symlinks=True)
        shutil.copytree(options.corpus, theirs, symlinks=True)
        configure(theirs)
        folders = sorted(folder for folder in theirs.iterdir() if folder.is_dir())
        with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
            results = list(
                pool.map(lambda folder: official(options.dart, folder), folders)
            )
        rejected = {
            "files": sorted(
                os.path.relpath(f, theirs) for _, files, _ in results for f in files
            ),
            "crashes": {name: text for name, _, text in results if text},
        }
        rejections.write_text(json.dumps(rejected, indent=1))
    rejected = json.loads(rejections.read_text())
    print(version.stdout.strip())
    problems = []
    configure(ours)
    problems += report(options, "after pub get", ours, theirs, rejected)
    forget(ours)
    problems += report(options, "before pub get", ours, theirs, rejected)
    links = sum(1 for path in ours.rglob("*.dart") if path.is_symlink())
    print(f"{links:7} symbolic links, left out")
    for name, text in rejected["crashes"].items():
        print(
            f"stopped: {name}: {text.strip().splitlines()[0] if text.strip() else ''}"
        )
    print("\n".join(problems[:200]))
    missing = wants(ours) - {f.name.rsplit("-", 1)[0] for f in ours.iterdir()}
    if missing:
        print(
            f"included packages that are not in the corpus: {' '.join(sorted(missing))}"
        )
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
