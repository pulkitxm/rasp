import json
import os
import random
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HADOLINT = os.environ.get("HADOLINT", os.path.expanduser("~/parity/bin/hadolint"))
WHITESPACE = [" ", "  ", "\t", "\r\n", "\n", "\n\n", " \n", "\u00a0", "\ufeff"]
SYMBOLS = list("\\`'\"$#(){}[]<>|&;=:@/,.-!*?~%^+") + [
    "${",
    "$(",
    "<<",
    "&&",
    "||",
    "\\\n",
    "é",
    "漢",
    "a",
    "1",
]


def drop_lines(text, rng):
    lines = text.split("\n")
    start = rng.randrange(len(lines))
    del lines[start : start + rng.randint(1, 3)]
    return "\n".join(lines)


def truncate(text, rng):
    return text[: rng.randrange(len(text) + 1)]


def insert(text, rng, pieces):
    at = rng.randrange(len(text) + 1)
    return text[:at] + rng.choice(pieces) + text[at:]


def remove(text, rng):
    at = rng.randrange(len(text) + 1)
    return text[:at] + text[at + rng.randint(1, 3) :]


def move_line(text, rng):
    lines = text.split("\n")
    line = lines.pop(rng.randrange(len(lines)))
    lines.insert(rng.randrange(len(lines) + 1), line)
    return "\n".join(lines)


MUTATIONS = [
    drop_lines,
    truncate,
    remove,
    move_line,
    lambda text, rng: insert(text, rng, WHITESPACE),
    lambda text, rng: insert(text, rng, SYMBOLS),
    lambda text, rng: text.replace("\n", "\r\n"),
    lambda text, rng: text.replace("    ", "\t"),
    lambda text, rng: text.rstrip("\n"),
]


def reference(folder, names):
    command = [HADOLINT, "--format=json", "--no-color", *names]
    result = subprocess.run(
        command, cwd=folder, capture_output=True, timeout=120, check=False
    )
    try:
        findings = json.loads(result.stdout)
    except ValueError:
        if len(names) == 1:
            return {names[0]: None}
        middle = len(names) // 2
        return reference(folder, names[:middle]) | reference(folder, names[middle:])
    found = {name: [] for name in names}
    for item in findings:
        found[item["file"]].append(
            [item["code"], item["line"], item["column"], item["level"]]
        )
    return found


def main():
    corpus, linter, count, seed = (
        Path(sys.argv[1]),
        sys.argv[2],
        int(sys.argv[3]),
        int(sys.argv[4]),
    )
    keep = Path(sys.argv[5]) if len(sys.argv) > 5 else None
    rng = random.Random(seed)
    files = sorted(path for path in corpus.glob("**/*ockerfile*") if path.is_file())
    with tempfile.TemporaryDirectory() as folder:
        names = []
        while len(names) < count:
            text = rng.choice(files).read_bytes().decode("utf-8", "replace")
            if not text or len(text) > 20000:
                continue
            for _ in range(rng.choice([1, 1, 2])):
                text = rng.choice(MUTATIONS)(text, rng) or "\n"
            names.append(f"f{len(names)}")
            Path(folder, names[-1]).write_bytes(text.encode())
        parts = [names[start : start + 100] for start in range(0, count, 100)]
        expected = {}
        with ThreadPoolExecutor(int(os.environ.get("WORKERS", "1"))) as pool:
            for part in pool.map(lambda part: reference(folder, part), parts):
                expected.update(part)
        output = subprocess.run(
            [linter, "check", *names], cwd=folder, capture_output=True, check=True
        )
        causes = Counter()
        different = crashed = 0
        for name, found in zip(names, json.loads(output.stdout)):
            if expected[name] is None:
                crashed += 1
                continue
            theirs = {tuple(item) for item in expected[name]}
            ours = {tuple(item) for item in found}
            if theirs == ours:
                continue
            different += 1
            kinds = [f"missing {item[0]}" for item in theirs - ours]
            kinds += [f"extra {item[0]}" for item in ours - theirs]
            causes.update(set(kinds))
            if keep:
                keep.mkdir(exist_ok=True)
                target = keep / f"{seed}-{name}"
                target.write_bytes(Path(folder, name).read_bytes())
                print(target.name, sorted(theirs - ours)[:3], sorted(ours - theirs)[:3])
    print(
        f"{count} mutated files, {crashed} crash the reference, {different} different"
    )
    for kind, times in causes.most_common(25):
        print(times, kind)


if __name__ == "__main__":
    main()
