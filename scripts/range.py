"""Check that formatting random line ranges of real files never changes code.

range.py PROJECTS --rasp target/release/rasp [--files 400] [--seed 1] [--jobs 3]
    Picks files under PROJECTS, runs `rasp fmt --stdin-filepath F --range A-B` on
    random lines, then formats the result as a whole. That must equal the file
    formatted as a whole. "with its block" means that a statement which starts or
    ends outside the choice was formatted with it.
"""

import argparse
import collections
import concurrent.futures
import random
import subprocess
import sys
from pathlib import Path

ENDINGS = {
    ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".json", ".css", ".scss", ".less", ".vue",
    ".svelte", ".astro", ".html", ".md", ".yml", ".yaml", ".toml", ".graphql", ".sql", ".py",
}  # fmt: skip


def rasp(binary, path, text, *extra):
    command = [binary, "fmt", "--stdin-filepath", str(path), *extra]
    run = subprocess.run(
        command,
        input=text,
        capture_output=True,
        timeout=60,
        cwd=path.parent,
        check=False,
    )
    return run.returncode, run.stdout


def judge(binary, path, seed):
    text = path.read_bytes()
    code, whole = rasp(binary, path, text)
    if code or whole == text:
        return "nothing to format", path, None
    lines = text.count(b"\n") + 1
    pick = random.Random(f"{seed}{path.name}")
    first = pick.randint(1, lines)
    last = min(lines, first + pick.choice([0, 0, 1, 3, 10, 40]))
    chosen = f"--range={first}-{last}"
    code, part = rasp(binary, path, text, chosen)
    if code:
        return "refused", path, chosen
    if part == text:
        return "unchanged", path, chosen
    code, again = rasp(binary, path, part)
    if code or again != whole:
        return "DAMAGED", path, chosen
    old, new = text.split(b"\n"), part.split(b"\n")
    after = len(old) - last
    is_alone = old[: first - 1] == new[: first - 1] and (
        after <= 0 or old[-after:] == new[-after:]
    )
    if is_alone:
        return "formatted", path, chosen
    top = next((at for at, (a, b) in enumerate(zip(old, new)) if a != b), len(old))
    end = next((at for at, (a, b) in enumerate(zip(old[::-1], new[::-1])) if a != b), 0)
    outside = max(0, first - 1 - top) + max(0, after - end)
    return (
        ("over 50 lines more" if outside > 50 else "formatted with its block"),
        path,
        chosen,
    )


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("projects", type=Path)
    parser.add_argument(
        "--rasp", required=True, type=lambda path: str(Path(path).resolve())
    )
    parser.add_argument("--files", type=int, default=400)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--jobs", type=int, default=3)
    options = parser.parse_args()
    groups = collections.defaultdict(list)
    for path in sorted(options.projects.rglob("*")):
        if (
            path.suffix in ENDINGS
            and path.is_file()
            and 0 < path.stat().st_size < 200_000
        ):
            groups[path.suffix].append(path)
    pick = random.Random(options.seed)
    each = max(1, options.files // max(1, len(groups)))
    files = [
        path
        for group in groups.values()
        for path in pick.sample(group, min(each, len(group)))
    ]
    counts = collections.defaultdict(collections.Counter)
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        jobs = pool.map(lambda path: judge(options.rasp, path, options.seed), files)
        for verdict, path, chosen in jobs:
            counts[path.suffix][verdict] += 1
            if verdict == "DAMAGED":
                print(verdict, path, chosen)
    total = collections.Counter()
    for ending, found in sorted(counts.items()):
        total.update(found)
        print(ending, dict(found))
    print("all", dict(total))
    return 1 if total["DAMAGED"] or not total["formatted"] else 0


if __name__ == "__main__":
    sys.exit(main())
