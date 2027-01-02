#!/usr/bin/env python3
import argparse
import collections
import itertools
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

LANGUAGES = {
    "py": "python",
    "pyi": "python",
    "rs": "rust",
    "go": "go",
    "c": "c",
    "h": "c",
    "cc": "c",
    "cpp": "c",
    "cxx": "c",
    "hpp": "c",
    "hh": "c",
    "hxx": "c",
    "inc": "c",
    "ipp": "c",
    "cu": "c",
    "ino": "c",
    "m": "c",
    "mm": "c",
    "java": "java",
    "kt": "kotlin",
    "kts": "kotlin",
    "swift": "swift",
    "dart": "dart",
    "rb": "ruby",
    "rake": "ruby",
    "gemspec": "ruby",
    "php": "php",
    "sql": "sql",
    "sh": "shell",
    "bash": "shell",
    "zsh": "shell",
    "ksh": "shell",
    "bats": "shell",
    "toml": "toml",
    "tf": "terraform",
    "tfvars": "terraform",
    "hcl": "terraform",
    "proto": "proto",
}
WORD = re.compile(rb"[0-9A-Za-z_\x80-\xff]+")
MARK = re.compile(rb"[^0-9A-Za-z_\x80-\xff\s]")
NUMBER = re.compile(
    rb"(?<![0-9A-Za-z_\x80-\xff])(?:0[xX][0-9A-Fa-f_]+|\.?[0-9][0-9_]*(?:\.[0-9_]*)?)"
    rb"(?:[eEpP][+-]?[0-9_]+)?[0-9A-Za-z_]*"
)
ESCAPE = re.compile(rb"\\(?:x|u|U|N\{)[0-9A-Fa-f]+")
JOINED = (rb"""["'][ \t\r\n]*(?:\\\r?\n[ \t]*)*[fFbBuUrRtT]{0,2}["']""", b"")
ALLOWED = {
    "python": {
        "marks": {
            b"'": "strings get double quotes, adjacent strings are joined",
            b'"': "strings get double quotes, adjacent strings are joined",
            b"\\": "an escape goes with its quote, a continued line gets parentheses",
            b"(": "long expressions get parentheses, needless ones go",
            b")": "long expressions get parentheses, needless ones go",
            b",": "the last comma of a list comes and goes with its line breaks",
            b";": "every statement gets its own line",
        },
        "rewrites": ((rb"\\N\{[^}\n]*\}", lambda name: name[0].upper()),
            (rb"""(?<![0-9A-Za-z_\x80-\xff])[fFbBuUrRtT]{1,2}(?=["'])""", b""),
            JOINED,
            (rb"#\xc2\xa0", b"# "),
            (rb"(?<![0-9A-Za-z_.])\.(?=[0-9])", b"0."),
            (rb"(?<![0-9A-Za-z_.])([0-9][0-9_]*\.)(?![0-9_])", rb"\g<1>0"),
        ),
    },
    "rust": {
        "marks": {
            b",": "the last comma of a list comes and goes with its line breaks",
            b"{": "one import loses its braces, a closure or arm body gets them",
            b"}": "one import loses its braces, a closure or arm body gets them",
            b";": "a last return, break or macro call gets one, an empty one goes",
            b"(": "needless ones around a value go",
            b")": "needless ones around a value go",
            b"|": "the first one of a pattern goes",
        },
    },
    "go": {
        "marks": {
            b";": "every statement gets its own line",
            b",": "the last comma of a list comes and goes with its line breaks",
            b"(": "needless ones around a type or value go",
            b")": "needless ones around a type or value go",
        },
    },
    "java": {
        "marks": {
            b";": "an empty statement goes",
            b"{": "",
            b"}": "",
        },
    },
}
BATCH = 2000
SHOWN = 12


def lower(found):
    return found[0].lower()


def read(text, language):
    for pattern, replacement in ALLOWED.get(language, {}).get("rewrites", ()):
        text = re.sub(pattern, replacement, text)
    ignored = ALLOWED.get(language, {}).get("marks", b"")
    text = ESCAPE.sub(lower, NUMBER.sub(lower, text))
    words = Counter(WORD.findall(text))
    marks = Counter(mark for mark in MARK.findall(text) if mark not in ignored)
    return words + marks


def difference(before, after, language):
    if before == after:
        return None
    old, new = read(before, language), read(after, language)
    lost, added = old - new, new - old
    return (lost, added) if lost or added else None


def shown(counter):
    return {
        word.decode("utf-8", "backslashreplace"): count
        for word, count in counter.most_common(SHOWN)
    }


def compare(job):
    original, formatted, language, before = job
    try:
        before = Path(original).read_bytes() if before is None else before
        after = Path(formatted).read_bytes()
    except OSError as error:
        return {"file": original, "language": language, "error": str(error)}
    found = difference(before, after, language)
    result = {"file": original, "language": language, "changed": before != after}
    if found:
        result["lost"], result["added"] = map(shown, found)
    return result


TOKEN = re.compile(
    rb"//[^\n]*|/\*.*?\*/|\"(?:\\\\.|[^\"\\\\\n])*\"|'(?:\\\\.|[^'\\\\\n])*'|"
    rb"[0-9A-Za-z_$\x80-\xff]+|[^\s0-9A-Za-z_$\x80-\xff]",
    re.DOTALL,
)
SLASHES = (b" /* %s */ ", b" // %s\n", b" %s ")
HASHES = (b" # %s\n", b" %s ")
MARKS = {
    "python": HASHES,
    "ruby": HASHES,
    "shell": HASHES,
    "toml": HASHES,
    "php": (*SLASHES, b" # %s\n"),
    "terraform": (*SLASHES, b" # %s\n"),
    "sql": (b" /* %s */ ", b" -- %s\n", b" %s "),
}


def marked(path, language):
    text = Path(path).read_bytes()
    places = sorted({0, *(found.end() for found in TOKEN.finditer(text))})
    for place in places:
        for kind, form in enumerate(MARKS.get(language, SLASHES)):
            mark = b"k%dk" % (1000 + place)
            yield f"{path}@{place}:{kind}", text[:place] + form % mark + text[place:]


def sources(folders):
    for folder in folders:
        for place, folders_inside, names in os.walk(folder):
            folders_inside.sort()
            for name in sorted(names):
                language = LANGUAGES.get(name.rpartition(".")[2].lower())
                if language and "." in name:
                    yield os.path.join(place, name), language


def run_batch(job):
    rasp, batch, scratch = job
    with tempfile.TemporaryDirectory(dir=scratch) as home:
        root = Path(home)
        jobs = []
        for number, (path, language, text) in enumerate(batch):
            suffix = re.sub(r"@\d+:\d$", "", path).rsplit(".", 1)[-1].lower()
            target = root / f"d{number // 200}" / f"f{number}.{suffix}"
            target.parent.mkdir(exist_ok=True)
            if text is None:
                shutil.copyfile(path, target)
            else:
                target.write_bytes(text)
            jobs.append((path, str(target), language, text))
        ended = subprocess.run(
            [rasp, "fmt", "."], cwd=root, capture_output=True, text=True, check=False
        )
        names = {
            os.path.relpath(target, root): (path, language)
            for path, target, language, _ in jobs
        }
        results = [compare(job) for job in jobs]
        output = ended.stdout + ended.stderr
        refused = {}
        for line in output.splitlines():
            for name in re.findall(r"d\d+/f\d+\.\w+", line):
                if name in names and line.startswith(("failed", "warning", "error")):
                    refused[names[name][0]] = line
        for result in results:
            if result["file"] in refused:
                result["refused"] = refused[result["file"]]
        return ended.returncode, output[-2000:], results


def spread(pool, jobs, count):
    waiting = collections.deque()
    for job in jobs:
        waiting.append(pool.submit(run_batch, job))
        if len(waiting) > count:
            yield waiting.popleft().result()
    while waiting:
        yield waiting.popleft().result()


def marked_cases(files, args):
    chosen = random.Random(args.seed)
    chosen.shuffle(files)
    taken = Counter()
    for path, language in files:
        if taken[language] < args.marks and 0 < os.path.getsize(path) <= args.largest:
            taken[language] += 1
            for name, text in marked(path, language):
                yield name, language, text


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("rasp")
    parser.add_argument("folders", nargs="+")
    parser.add_argument("--only")
    parser.add_argument("--out")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--marks", type=int, default=0)
    parser.add_argument("--largest", type=int, default=1500)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--part", default="1/1")
    parser.add_argument("--scratch")
    args = parser.parse_args()
    wanted = set(args.only.split(",")) if args.only else set(LANGUAGES.values())
    files = [found for found in sources(args.folders) if found[1] in wanted]
    part, parts = map(int, args.part.split("/"))
    files = files[part - 1 :: parts]
    cases = ((*found, None) for found in files)
    if args.marks:
        cases = marked_cases(files, args)
    batches = itertools.batched(cases, BATCH)
    totals, changed, refused, faults = Counter(), Counter(), Counter(), []
    with ProcessPoolExecutor(args.jobs) as pool:
        jobs = ((os.path.abspath(args.rasp), batch, args.scratch) for batch in batches)
        for code, output, results in spread(pool, jobs, args.jobs):
            if code not in (0, 1, 2):
                print(f"exit {code}: {output}", file=sys.stderr)
            for result in results:
                language = result["language"]
                totals[language] += 1
                changed[language] += result.get("changed", False)
                refused[language] += "refused" in result
                if "lost" in result or "error" in result:
                    faults.append(result)
    for language in sorted(totals):
        bad = sum(fault["language"] == language for fault in faults)
        print(
            f"{language}: {totals[language]} files, {changed[language]} changed, "
            f"{refused[language]} refused, {bad} with a difference"
        )
    if args.out:
        Path(args.out).write_text("".join(json.dumps(fault) + "\n" for fault in faults))
    sys.exit(bool(faults))


if __name__ == "__main__":
    main()
