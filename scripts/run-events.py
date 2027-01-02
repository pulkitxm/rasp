#!/usr/bin/env python3
import argparse
import multiprocessing
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

USAGE = """Count how often rasp run is wrong about a change during a run.

  run-events.py --rasp target/release/rasp [--runs 600] [--jobs 1]

Every core is kept busy all the time. First the pipeline of tests/pipelines.rs
runs in a new project each time: nobody else changes a file, so each line "files
it reads changed during the run" is a doubt without a reason, and the second run
must find all three tasks in the cache. Then another program makes a file that a
task reads and removes it again while the task runs, right before the task ends.
Every second time the task itself then makes a file in the same folder, which
hides the change from a comparison of times. Each run without that line has
missed a change. The program fails when either number is not zero.
"""

CHAIN = """
[tasks.gen]
run = "mkdir -p gen && cp src/input.txt gen/out.txt"
inputs = ["src/**"]
outputs = ["gen/**"]

[tasks.build]
run = "cat gen/out.txt > built.txt && echo built"
deps = ["gen"]
inputs = ["gen/**"]
outputs = ["built.txt"]

[tasks.lint-src]
run = "echo linting"
inputs = ["docs/**"]

[pipelines.all]
description = "build everything"
tasks = ["build", "lint-src"]
parallel = 2
"""

WAITS = """
[tasks.slow]
run = "echo a > ../started && while [ ! -f ../seen ]; do sleep 0.01; done{then}"
inputs = ["src/**"]
outputs = ["src/made.txt"]
"""

DOUBT = "changed during the run"
LONGEST_WAIT = 60


def spin(is_over):
    while not is_over.is_set():
        for _ in range(100_000):
            pass


def project(base, config):
    top = base / "project"
    (top / "src").mkdir(parents=True)
    (top / "src" / "input.txt").write_text("one\n", encoding="utf-8")
    (top / "rasp.toml").write_text(config, encoding="utf-8")
    subprocess.run(["git", "init", "-q", "-b", "main"], cwd=top, check=True)
    return top


def rasp(binary, top, *arguments):
    environment = {**os.environ, "NO_COLOR": "1"}
    for name in ("GITHUB_ACTIONS", "GITHUB_STEP_SUMMARY", "RASP_CACHE_DIR"):
        environment.pop(name, None)
    done = subprocess.run(
        [binary, "run", *arguments],
        cwd=top,
        env=environment,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    text = done.stdout + done.stderr
    if done.returncode != 0:
        sys.exit(f"rasp run {arguments} failed:\n{text}")
    return text


def has_doubt(binary, base, _):
    top = project(base, CHAIN)
    first = rasp(binary, top, "all")
    if DOUBT in first:
        return first
    second = rasp(binary, top, "all")
    return None if "3 passed (3 cached)" in second else second


def come_and_go(base):
    until = time.monotonic() + LONGEST_WAIT
    while not (base / "started").exists() and time.monotonic() < until:
        time.sleep(0.002)
    passing = base / "project" / "src" / "passing.txt"
    passing.write_text("two\n", encoding="utf-8")
    passing.unlink()
    (base / "seen").write_text("", encoding="utf-8")


def misses(binary, base, number):
    then = " && echo b > src/made.txt" if number % 2 else ""
    top = project(base, WAITS.replace("{then}", then))
    other = threading.Thread(target=come_and_go, args=(base,))
    other.start()
    text = rasp(binary, top, "slow")
    other.join()
    return None if DOUBT in text else text


def count(what, check, options):
    def once(number):
        base = Path(tempfile.mkdtemp(prefix="run-events-"))
        try:
            return check(options.rasp.resolve(), base, number)
        finally:
            shutil.rmtree(base, ignore_errors=True)

    begun = time.monotonic()
    with ThreadPoolExecutor(options.jobs) as pool:
        wrong = [text for text in pool.map(once, range(options.runs)) if text]
    seconds = time.monotonic() - begun
    print(f"{what}: {len(wrong)} of {options.runs} in {seconds:.0f} s", flush=True)
    for text in wrong[:3]:
        print(text, flush=True)
    return len(wrong)


def main():
    parser = argparse.ArgumentParser(
        description=USAGE, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--rasp", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=600)
    parser.add_argument("--jobs", type=int, default=1)
    options = parser.parse_args()
    is_over = multiprocessing.Event()
    spinners = [
        multiprocessing.Process(target=spin, args=(is_over,), daemon=True)
        for _ in range(os.cpu_count() or 1)
    ]
    for spinner in spinners:
        spinner.start()
    try:
        wrong = count("doubts without a reason", has_doubt, options)
        wrong += count("missed changes", misses, options)
    finally:
        is_over.set()
    return int(wrong > 0)


if __name__ == "__main__":
    sys.exit(main())
