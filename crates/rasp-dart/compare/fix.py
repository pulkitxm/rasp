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

from format import configure

HEADER = re.compile(r"(\d+)(?:,(\d+))?([acd])(\d+)(?:,(\d+))?")


def fixable():
    lint = pathlib.Path(__file__).parent.parent / "src/lint"
    found = set()
    for name in ("fixes.rs", "rename.rs"):
        source = (lint / name).read_text()
        listed = re.search(r"match finding\.rule \{(.*?)_ => None", source, re.DOTALL)
        found.update(re.findall(r'"(\w+)"', listed[1]))
    return sorted(found)


def options_with(rules):
    lines = "".join(f"    - {rule}\n" for rule in rules)
    return f"linter:\n  rules:\n{lines}"


def prepare(corpus, base):
    shutil.copytree(
        corpus,
        base,
        symlinks=True,
        ignore=shutil.ignore_patterns("analysis_options.yaml"),
    )
    configure(base)
    for folder in base.iterdir():
        if folder.is_dir():
            (folder / "analysis_options.yaml").write_text(options_with(fixable()))


def count(tool, base):
    run = subprocess.run([tool, base], capture_output=True, text=True, check=True)
    found = collections.defaultdict(collections.Counter)
    for line in run.stdout.splitlines():
        rule, file, number = line.split("\t")
        found[rule][pathlib.Path(file).relative_to(base).parts[0]] += int(number)
    return found


def copy(base, target, rule):
    shutil.copytree(base, target, symlinks=True)
    (target / "analysis_options.yaml").write_text(options_with([rule]))
    root = base.parent.resolve()
    for file in target.rglob(".dart_tool/package_config.json"):
        original = base / file.parent.relative_to(target)
        config = json.loads(file.read_text())
        for package in config["packages"]:
            folder = pathlib.Path(os.path.normpath(original / package["rootUri"]))
            if not folder.is_relative_to(base):
                package["rootUri"] = (root / folder.relative_to(base.parent)).as_uri()
        file.write_text(json.dumps(config))


def run(command, folder):
    try:
        found = subprocess.run(
            command,
            cwd=folder,
            capture_output=True,
            text=True,
            timeout=1800,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return 1, "stopped after 30 minutes"
    return found.returncode, found.stdout + found.stderr


def changes(before, after):
    told = subprocess.run(
        ["diff", "-a", before, after], capture_output=True, check=False
    ).stdout
    lines = read(after)
    found = set()
    for line in told.decode("utf-8", "replace").split("\n"):
        header = HEADER.fullmatch(line)
        if header:
            start, end, kind, first, last = header.groups()
            start, first = int(start), int(first)
            end, last = int(end or start), int(last or first)
            start -= kind != "a"
            text = "" if kind == "d" else "".join(lines[first - 1 : last])
            found.add((start, end, text))
    return found


def touches(change, others):
    return any(change[0] <= end and start <= change[1] for start, end, _ in others)


def sort_changes(before, ours, theirs):
    is_same = ours.read_bytes() == theirs.read_bytes()
    ours = changes(before, ours)
    theirs = ours if is_same else changes(before, theirs)
    kinds = collections.Counter(same=len(ours & theirs))
    alone, wanted = ours - theirs, theirs - ours
    for change in alone:
        kinds["different" if touches(change, wanted) else "only rasp"] += 1
    for change in wanted:
        if not touches(change, alone):
            kinds["only dart fix"] += 1
    return kinds


def read(path):
    return path.read_bytes().decode("utf-8", "replace").splitlines(keepends=True)


def errors(dart, folder):
    _, text = run([dart, "analyze", "--format=machine", "."], folder)
    found = collections.Counter()
    for line in text.splitlines():
        parts = line.split("|")
        if len(parts) > 7 and parts[0] == "ERROR":
            found[parts[2], os.path.relpath(parts[3], folder), parts[7]] += 1
    return found


def compare(options, base, rule, name):
    work = options.work.resolve() / "rules" / rule
    ours, theirs = work / "ours" / name, work / "theirs" / name
    for target in (ours, theirs):
        shutil.rmtree(target, ignore_errors=True)
        copy(base / name, target, rule)
    code, told = run([options.dart, "fix", "--apply", f"--code={rule}"], theirs)
    if code:
        return {"error": told[-500:]}
    _, listed = run([options.tool.resolve(), ours, "--apply"], ours)
    result = {"unstable": listed.count("unstable"), "problems": []}
    exact, formatted = collections.Counter(), collections.Counter()
    files = [
        path.relative_to(ours)
        for path in ours.rglob("*.dart")
        if path.is_file() and not path.is_symlink()
    ]
    for file in files:
        paths = [at / file for at in (base / name, ours, theirs)]
        before, left, right = (path.read_bytes() for path in paths)
        if before != left or before != right:
            exact += sort_changes(*paths)
        if left != right:
            result["problems"].append(str(file))
    if result["problems"]:
        added = errors(options.dart, ours) - errors(options.dart, base / name)
        result["errors"] = ["|".join(key) for key in added]
        plain = work / "plain" / name
        shutil.rmtree(plain, ignore_errors=True)
        copy(base / name, plain, rule)
        for target in (plain, ours, theirs):
            run([options.dart, "format", *map(str, result["problems"])], target)
        for file in result["problems"]:
            formatted += sort_changes(*(at / file for at in (plain, ours, theirs)))
        shutil.rmtree(plain)
        result["problems"] = [
            file
            for file in result["problems"]
            if (ours / file).read_bytes() != (theirs / file).read_bytes()
        ]
    if not result["problems"] and not result.get("errors"):
        shutil.rmtree(ours)
        shutil.rmtree(theirs)
    return result | {"exact": exact, "formatted": formatted}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("corpus", type=pathlib.Path)
    parser.add_argument("work", type=pathlib.Path)
    parser.add_argument("--dart", default="dart")
    parser.add_argument("--tool", type=pathlib.Path)
    parser.add_argument("--jobs", type=int, default=max(1, os.cpu_count() // 2))
    parser.add_argument("--packages", type=int, default=0)
    parser.add_argument("--rule", action="append")
    options = parser.parse_args()
    options.tool = options.tool or pathlib.Path("target/release/examples/fix_files")
    code, version = run([options.dart, "--version"], ".")
    if code:
        sys.exit("the comparison did not run: there is no Dart SDK")
    print(version.strip(), flush=True)
    base = options.work.resolve() / "base"
    if not base.exists():
        prepare(options.corpus, base)
    found = count(options.tool, base)
    rules = options.rule or fixable()
    pairs = []
    for rule in rules:
        packages = [name for name, _ in found[rule].most_common()]
        pairs += [(rule, name) for name in packages[: options.packages or None]]
    totals = collections.defaultdict(collections.Counter)
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        results = pool.map(lambda pair: compare(options, base, *pair), pairs)
        for (rule, name), result in zip(pairs, results):
            total = totals[rule]
            if "error" in result:
                total["stopped"] += 1
                print(f"stopped\t{rule}\t{name}\t{result['error']!r}", flush=True)
                continue
            total["packages"] += 1
            total["findings"] += found[rule][name]
            total["unstable"] += result["unstable"]
            total["errors"] += len(result.get("errors", []))
            for kind, number in result["exact"].items():
                total[kind] += number
            for kind, number in result["formatted"].items():
                total[f"formatted {kind}"] += number
            for error in result.get("errors", []):
                print(f"error\t{rule}\t{name}\t{error}", flush=True)
            for file in result["problems"]:
                print(f"differs\t{rule}\t{name}/{file}", flush=True)
    for rule in rules:
        print(rule, json.dumps(totals[rule], sort_keys=True))


if __name__ == "__main__":
    main()
