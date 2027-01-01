import collections
import json
import os
import pathlib
import subprocess
import sys

RULES = ["file_length", "function_body_length", "type_body_length"]
repos, work, fmt, lint = (pathlib.Path(value).resolve() for value in sys.argv[1:5])
swiftlint = os.environ["RASP_PARITY_SWIFTLINT"]
swift_format = os.environ["RASP_PARITY_SWIFT_FORMAT"]
work.mkdir()
rules = work / "lint.yml"
rules.write_text(f"only_rules: [{', '.join(RULES)}]\n")
plain = work / "plain.json"
plain.write_text('{"version": 1}')


def rasp_formats(paths, out):
    listing = "\n".join(map(str, paths)) + "\n"
    subprocess.run([fmt, "--configuration", plain, "--out", out], input=listing.encode(), check=True, capture_output=True)


def official_formats(folder):
    command = [swift_format, "format", "--in-place", "--recursive", "--parallel", "--configuration", plain, folder]
    done = subprocess.run(command, capture_output=True, text=True)
    print("swift-format ends with", done.returncode, "and", done.stderr.count(" error: "), "errors")


def by_swiftlint(folder):
    command = [swiftlint, "lint", "--quiet", "--no-cache", "--reporter", "json", "--config", rules, folder]
    done = subprocess.run(command, capture_output=True, text=True)
    found = json.loads(done.stdout)
    return {(pathlib.Path(one["file"]).name, one["line"], one["rule_id"], one["severity"].lower(), one["reason"]) for one in found}


def by_rasp(folder):
    listing = "\n".join(str(path) for path in sorted(folder.iterdir())) + "\n"
    done = subprocess.run([lint, "--config", rules], input=listing.encode(), check=True, capture_output=True)
    lines = [line.split("\t") for line in done.stdout.decode().splitlines()]
    broken = [line for line in lines if line[1] == "failed"]
    print("rasp could not lint", len(broken), "files", broken[:3])
    return {(pathlib.Path(one[0]).name, int(one[1]), one[3], one[4].lower(), one[5]) for one in lines if one[1] != "failed"}


def folder_of(name, texts):
    folder = work / name
    folder.mkdir()
    for index, text in texts.items():
        (folder / f"{index}.swift").write_bytes(text)
    return folder


sources = [path for path in sorted(repos.rglob("*.swift")) if path.is_file()]
rasp_formats(sources, work / "first")
done = [index for index in range(len(sources)) if (work / "first" / f"{index}.out").exists()]
print(len(sources), "files,", len(done), "formatted by rasp")
texts = {index: sources[index].read_bytes() for index in done}
before = folder_of("before", texts)
ours = folder_of("rasp", {index: (work / "first" / f"{index}.out").read_bytes() for index in done})
theirs = folder_of("official", texts)
official_formats(theirs)
same = lambda: sum((ours / f"{index}.swift").read_bytes() == (theirs / f"{index}.swift").read_bytes() for index in done)
once = by_swiftlint(theirs)
print("formatted equally after one run of swift-format:", same(), "of", len(done))
for _ in range(4):
    official_formats(theirs)
print("formatted equally after five runs of swift-format:", same(), "of", len(done))

results = {
    "before, SwiftLint": by_swiftlint(before),
    "before, rasp lint": by_rasp(before),
    "swift-format once, SwiftLint": once,
    "swift-format five times, SwiftLint": by_swiftlint(theirs),
    "rasp fmt, SwiftLint": by_swiftlint(ours),
    "rasp fmt, rasp lint": by_rasp(ours),
}
for name, found in results.items():
    count = collections.Counter(one[2] for one in found)
    print(f"{name:36}", "  ".join(f"{rule} {count[rule]}" for rule in RULES))


def compare(left, right):
    for one, other in ((left, right), (right, left)):
        only = sorted(results[one] - results[other], key=lambda found: (found[2], int(found[0][:-6]), found[1]))
        print(f"\nonly in [{one}], not in [{other}]: {len(only)}", dict(collections.Counter(found[2] for found in only)))
        for found in only[:25]:
            path = sources[int(found[0][:-6])].relative_to(repos)
            print("  ", path, *found[1:])


compare("before, SwiftLint", "before, rasp lint")
compare("rasp fmt, SwiftLint", "rasp fmt, rasp lint")
compare("swift-format once, SwiftLint", "rasp fmt, rasp lint")
compare("swift-format five times, SwiftLint", "rasp fmt, rasp lint")
