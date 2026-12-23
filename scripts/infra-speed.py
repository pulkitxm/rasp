#!/usr/bin/env python3
import argparse
import importlib.util
import os
import pathlib
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("infra_parity", HERE / "infra-parity.py")
parity = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(parity)

FILES = {"terraform": re.compile(r"\.tf$"), "protobuf": re.compile(r"\.proto$")}
RACES = {
    "terraform fmt": ("terraform", ["fmt", "-check", "-recursive", "."]),
    "tflint": ("terraform", ["--recursive"]),
    "buf format": ("protobuf", ["format", "--diff", "--exit-code"]),
    "buf lint": ("protobuf", ["lint"]),
}


def stage(entry, work):
    folder = parity.fetch(entry, work)
    kind, target = entry["kind"], folder / "speed"
    shutil.rmtree(target, ignore_errors=True)
    shutil.copytree(folder / "source", target)
    if kind == "terraform":
        for config in parity.files_of(target, re.compile(r"^\.tflint\.hcl$")).values():
            text = config.read_text(errors="replace")
            config.write_text(parity.without_plugins(text))
    else:
        for config in parity.files_of(target, re.compile(r"^buf\.")).values():
            config.unlink()
        (target / "buf.yaml").write_text("version: v2\n")
    (target / "rasp.toml").write_text(parity.SETTINGS)
    return target


def once(command, folder, limit):
    with tempfile.TemporaryDirectory() as cache:
        start = time.perf_counter()
        process = subprocess.Popen(
            [str(part) for part in command],
            cwd=folder,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            env={**os.environ, "RASP_CACHE_DIR": cache},
        )
        timer = threading.Timer(limit, process.kill)
        timer.start()
        code = process.wait()
        seconds = time.perf_counter() - start
        timer.cancel()
        return None if code < 0 else seconds


def race(official, rasp, folder, options):
    times = {"official": [], "rasp": []}
    for turn in range(options.runs):
        order = [("official", official), ("rasp", rasp)]
        for name, command in order if turn % 2 else order[::-1]:
            if sum(times[name]) > options.enough:
                continue
            seconds = once(command, folder, options.limit)
            if seconds is None:
                return None
            times[name].append(seconds)
    return tuple(statistics.median(times[name]) for name in times)


def main():
    parser = argparse.ArgumentParser(
        description="Race rasp without saved results against terraform fmt, tflint, buf format and buf lint on whole repositories. The repositories of scripts/infra-corpus.json are sorted by their number of files, and every tenth one runs, from the largest on."
    )
    parser.add_argument("work", type=pathlib.Path, help="folder for the repositories")
    parser.add_argument(
        "--rasp", type=pathlib.Path, default=HERE.parent / "target/release/rasp"
    )
    parser.add_argument("--every", type=int, default=10)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument(
        "--enough",
        type=float,
        default=15,
        help="stop to repeat a command after this many seconds",
    )
    parser.add_argument("--limit", type=float, default=300)
    parser.add_argument("--only", choices=list(RACES))
    options = parser.parse_args()
    tools = {
        name: pathlib.Path(
            os.environ.get(f"RASP_PARITY_{name.upper()}")
            or shutil.which(name)
            or sys.exit(f"set RASP_PARITY_{name.upper()}")
        ).resolve()
        for name in ("terraform", "tflint", "buf")
    }
    work, rasp = options.work.resolve(), options.rasp.resolve()
    home = work / "home"
    home.mkdir(parents=True, exist_ok=True)
    os.environ.update(
        CHECKPOINT_DISABLE="1", HOME=str(home), XDG_CACHE_HOME=str(home / "cache")
    )
    races = {key: value for key, value in RACES.items() if options.only in (None, key)}
    for kind in sorted({kind for kind, _ in races.values()}, reverse=True):
        sizes = []
        for entry in parity.corpus():
            if entry["kind"] == kind:
                folder = parity.fetch(entry, work) / "source"
                count = len(parity.files_of(folder, FILES[kind]))
                sizes.append((-count, entry["module"], entry))
        chosen = [
            (-size, stage(entry, work), entry["module"])
            for size, _, entry in sorted(sizes, key=lambda item: item[:2])
            if size
        ][:: options.every]
        for name, (wanted, args) in races.items():
            if wanted != kind:
                continue
            binary, own = name.split()[0], ["lint", "."]
            if name.split()[1:] in (["fmt"], ["format"]):
                own = ["fmt", "--check", "."]
            rows = []
            print(f"\n{name}: official ms, rasp ms, times faster, files")
            for count, folder, module in chosen:
                got = race([tools[binary], *args], [rasp, *own], folder, options)
                if got is None:
                    print(f"  did not end: {module}")
                    continue
                rows.append(got)
                slow, fast = got
                print(
                    f"  {slow * 1000:8.0f} {fast * 1000:7.1f} {slow / fast:7.1f} {count:6}  {module}",
                    flush=True,
                )
            if rows:
                slow, fast = (sum(column) for column in zip(*rows))
                factors = sorted(slow / fast for slow, fast in rows)
                print(
                    f"  all {len(rows)} repositories: {slow:.1f} s and {fast:.2f} s, {slow / fast:.1f} times faster; "
                    f"for each repository {factors[0]:.1f} to {factors[-1]:.1f}, median {statistics.median(factors):.1f}"
                )


if __name__ == "__main__":
    main()
