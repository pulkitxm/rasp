import argparse
import concurrent.futures
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

from format import configure


def rules():
    source = pathlib.Path(__file__).parent.parent / "src/lint/rules.rs"
    listed = re.search(r"RULES: &\[&str\] = &\[(.*?)\]", source.read_text(), re.S)
    return re.findall(r'"(\w+)"', listed[1])


def prepare(corpus, root):
    if root.exists():
        shutil.rmtree(root)
    shutil.copytree(
        corpus,
        root,
        symlinks=True,
        ignore=shutil.ignore_patterns("analysis_options.yaml"),
    )
    configure(root)
    lines = "".join(f"    - {rule}\n" for rule in rules())
    for folder in root.iterdir():
        if folder.is_dir():
            options = folder / "analysis_options.yaml"
            options.write_text(f"linter:\n  rules:\n{lines}")


def analyze(dart, folders):
    run = subprocess.run(
        [dart, "analyze", "--format=machine", *folders],
        capture_output=True,
        text=True,
        timeout=3600,
    )
    lines = [line for line in run.stdout.splitlines() if line.count("|") >= 7]
    if run.returncode not in (0, 1, 2, 3) or "crash" in run.stderr.lower():
        return {"units": folders, "error": run.stderr[-2000:]}
    kinds = [(line.split("|", 2)[1], line) for line in lines]
    return {
        "units": folders,
        "lints": [line for kind, line in kinds if kind == "LINT"],
        "syntax": [line for kind, line in kinds if kind == "SYNTACTIC_ERROR"],
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("corpus", type=pathlib.Path)
    parser.add_argument("work", type=pathlib.Path)
    parser.add_argument("--dart", default="dart")
    parser.add_argument("--compare", default="target/release/examples/lint_compare")
    parser.add_argument("--jobs", type=int, default=max(1, os.cpu_count() // 2))
    parser.add_argument("--batch", type=int, default=20)
    options = parser.parse_args()
    version = subprocess.run(
        [options.dart, "--version"], capture_output=True, text=True
    )
    if version.returncode:
        sys.exit("the comparison did not run: there is no Dart SDK")
    print(version.stdout.strip())
    packages = sorted(folder.name for folder in options.corpus.iterdir())
    made_with = {
        "dart": version.stdout.strip(),
        "rules": rules(),
        "packages": packages,
    }
    options.work.mkdir(parents=True, exist_ok=True)
    root = (options.work / "lint").resolve()
    found = options.work / "analyzed.json"
    if not found.is_file():
        prepare(options.corpus, root)
        folders = sorted(str(folder) for folder in root.iterdir() if folder.is_dir())
        batches = [
            folders[at : at + options.batch]
            for at in range(0, len(folders), options.batch)
        ]
        with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
            results = list(pool.map(lambda some: analyze(options.dart, some), batches))
        found.write_text(json.dumps(made_with | {"results": results}))
    known = json.loads(found.read_text())
    if made_with != {key: known.get(key) for key in made_with}:
        sys.exit(f"{found} is from another SDK or other rules; delete it and {root}")
    left_out = [result["units"] for result in known["results"] if "error" in result]
    for units in left_out:
        print(f"left out, dart analyze stopped: {' '.join(units)}")
    compared = subprocess.run([options.compare, found]).returncode
    sys.exit(compared or bool(left_out))


if __name__ == "__main__":
    main()
