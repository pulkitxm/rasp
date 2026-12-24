"""Time rasp fmt on many files that all change, and the same run when nothing is written.

usage: time-writes.py path/to/rasp [files] [path/to/another/rasp ...]

Runs on the file system of the current folder. Every round starts with files that are on disk.
"""

import os
import pathlib
import statistics
import subprocess
import sys
import tempfile
import time

ROUNDS = 5


def fill(folder, files):
    for n in range(files):
        target = folder / f"d{n % 200}"
        target.mkdir(exist_ok=True)
        lines = (f"const  a{n}_{line} = {{x:{line}}}\n" for line in range(40))
        (target / f"f{n}.js").write_text("".join(lines))
    os.sync() if hasattr(os, "sync") else None


def timed(rasp, folder, *options):
    started = time.perf_counter()
    done = subprocess.run(
        [rasp, "fmt", *options, "."],
        cwd=folder,
        env={**os.environ, "RASP_NO_CACHE": "1"},
        capture_output=True,
        check=False,
    )
    spent = time.perf_counter() - started
    if done.returncode not in (0, 1):
        raise SystemExit(done.stderr.decode())
    return spent


def main():
    count = [int(given) for given in sys.argv[1:] if given.isdigit()] or [20_000]
    binaries = [
        str(pathlib.Path(given).resolve())
        for given in sys.argv[1:]
        if not given.isdigit()
    ]
    spent = {(rasp, git): [] for rasp in binaries for git in (True, False)}
    checks = {rasp: [] for rasp in binaries}
    with tempfile.TemporaryDirectory(dir=".") as scratch:
        for number in range(ROUNDS):
            for (rasp, git), times in spent.items():
                folder = (
                    pathlib.Path(scratch).resolve()
                    / f"{number}-{len(times)}-{git}-{binaries.index(rasp)}"
                )
                folder.mkdir()
                if git:
                    subprocess.run(["git", "init", "-q", folder], check=True)
                fill(folder, count[0])
                if git:
                    checks[rasp].append(timed(rasp, folder, "--check"))
                times.append(timed(rasp, folder))
    for rasp in binaries:
        print(f"{rasp}, {count[0]} files, median of {ROUNDS}")
        print(f"  nothing written     {statistics.median(checks[rasp]):6.2f} s")
        for git, place in (
            (True, "with a git folder   "),
            (False, "without a git folder"),
        ):
            print(f"  {place}{statistics.median(spent[rasp, git]):6.2f} s")


if __name__ == "__main__":
    main()
