#!/usr/bin/env python3
import argparse
import contextlib
import importlib.util
import os
import pathlib
import re
import shutil
import signal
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
    "terraform fmt": ("terraform", ["fmt", "-check", "-recursive", "."], (0, 3)),
    "tflint": ("terraform", ["--recursive"], (0, 2)),
    "buf format": ("protobuf", ["format", "--diff", "--exit-code"], (0, 100)),
    "buf lint": ("protobuf", ["lint"], (0, 100)),
}
ENDS_GROUP = hasattr(os, "killpg")

NAMES_FILES = 2


class Failure(Exception):
    def __init__(self, program, text, code=None):
        super().__init__(f"{program} {text}")
        self.program = program
        self.code = code


def without_configs(folder):
    if folder.kind == "terraform":
        for config in parity.files_of(
            folder.path, re.compile(r"^\.tflint\.hcl$")
        ).values():
            text = config.read_text(errors="replace")
            config.write_text(parity.without_plugins(text))
    else:
        for config in parity.files_of(
            folder.path, re.compile(r"^buf\.(yaml|work\.yaml|mod|lock)$")
        ).values():
            config.unlink()
        (folder.path / "buf.yaml").write_text("version: v2\n")


class Folder:
    def __init__(self, kind, name, source, path, lints=False):
        self.kind, self.name, self.source, self.path = kind, name, source, path
        self.lints = lints
        self.size = len(parity.files_of(source, FILES[kind]))

    def stage(self):
        shutil.rmtree(self.path, ignore_errors=True)
        shutil.copytree(self.source, self.path)
        if not self.lints:
            without_configs(self)
        (self.path / "rasp.toml").write_text(parity.SETTINGS)


def repositories(kind, work):
    for entry in parity.corpus():
        if entry["kind"] == kind:
            folder = parity.fetch(entry, work)
            yield Folder(kind, entry["module"], folder / "source", folder / "speed")


def modules_that_compile(work, tools):
    for entry in parity.corpus():
        if entry["kind"] != "protobuf":
            continue
        folder = parity.fetch(entry, work)
        source = folder / "source"
        roots = parity.lint_roots("protobuf", folder)
        for number, root in enumerate(roots):
            if any(parent in roots for parent in root.parents):
                continue
            result = parity.official_lint("protobuf", root, number, folder, tools)
            if result["reason"] or any(row[3] == "COMPILE" for row in result["rows"]):
                continue
            place = root.relative_to(source).as_posix()
            name = entry["module"] + ("" if place == "." else f"/{place}")
            target = folder / f"speed-lint-{number}"
            yield Folder("protobuf", name, root, target, lints=True)


def end(process):
    if ENDS_GROUP:
        with contextlib.suppress(ProcessLookupError):
            os.killpg(process.pid, signal.SIGKILL)
    else:
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(process.pid)],
            check=False,
            capture_output=True,
        )


def once(command, codes, folder, limit):
    late = threading.Event()
    with tempfile.TemporaryDirectory() as cache:
        start = time.perf_counter()
        process = subprocess.Popen(
            [str(part) for part in command],
            cwd=folder,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            env={**os.environ, "RASP_CACHE_DIR": cache},
            start_new_session=ENDS_GROUP,
        )
        timer = threading.Timer(limit, lambda: (late.set(), end(process)))
        timer.daemon = True
        timer.start()
        try:
            code = process.wait()
            seconds = time.perf_counter() - start
        finally:
            timer.cancel()
            end(process)
            process.wait()
        program = pathlib.Path(command[0]).name
        if late.is_set():
            raise Failure(program, f"did not end within {limit:g} seconds")
        if code not in codes:
            raise Failure(program, f"ended with code {code}", code)
        return seconds


def race(official, rasp, folder, options):
    times = {"official": [], "rasp": []}
    for turn in range(options.runs):
        order = [("official", *official), ("rasp", *rasp)]
        for name, command, codes in order[::-1] if turn % 2 else order:
            if sum(times[name]) <= options.enough:
                times[name].append(once(command, codes, folder, options.limit))
    return tuple(statistics.median(times[name]) for name in times)


def compare(name, folders, tools, rasp, options):
    _, args, codes = RACES[name]
    own = ["lint", "."]
    if name in ("terraform fmt", "buf format"):
        own = ["fmt", "--check", "."]
    rows, failures = [], 0
    print(f"\n{name}: official ms, rasp ms, times faster, files")
    for folder in folders:
        try:
            official = [tools[name.split()[0]], *args]
            slow, fast = race(
                (official, codes), ([rasp, *own], (0, 1)), folder.path, options
            )
        except Failure as failure:
            is_rasp = failure.program == pathlib.Path(rasp).name
            failures += is_rasp and failure.code != NAMES_FILES
            print(f"  not measured: {folder.name}: {failure}", flush=True)
            continue
        rows.append((slow, fast))
        print(
            f"  {slow * 1000:8.0f} {fast * 1000:7.1f} {slow / fast:7.1f} {folder.size:6}  {folder.name}",
            flush=True,
        )
    if not rows:
        failures += 1
        print("  nothing was measured")
    else:
        slow, fast = (sum(column) for column in zip(*rows))
        factors = sorted(slow / fast for slow, fast in rows)
        print(
            f"  all {len(rows)}: {slow:.1f} s and {fast:.2f} s, {slow / fast:.1f} times faster; "
            f"each {factors[0]:.1f} to {factors[-1]:.1f}, median {statistics.median(factors):.1f}"
        )
    return failures


def main():
    parser = argparse.ArgumentParser(
        description="Race rasp without saved results against terraform fmt, tflint, buf format and buf lint on whole repositories. The repositories of scripts/infra-corpus.json are sorted by their number of files, and every tenth one runs, from the largest on. The race of buf lint uses the outermost folders of the comparison that buf can compile, because buf checks no rule in the others. A repository without a configuration has an empty one there. A repository in which one of the two programs does not check every file, such as one with broken test files, is named and not measured. The script fails when rasp is stopped by a signal or by --limit, or ends with another code than 0, 1 and 2."
    )
    parser.add_argument("work", type=pathlib.Path, help="folder for the repositories")
    parser.add_argument(
        "--rasp",
        type=pathlib.Path,
        default=HERE.parent / f"target/release/rasp{'.exe' if os.name == 'nt' else ''}",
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
    for name in ("SIGTERM", "SIGHUP"):
        if hasattr(signal, name):
            signal.signal(getattr(signal, name), lambda *_: sys.exit("ended"))
    if not options.rasp.is_file():
        parser.error(f"{options.rasp} does not exist")
    names = [name for name in RACES if options.only in (None, name)]
    tools = {}
    for tool in {name.split()[0] for name in names}:
        variable = f"RASP_PARITY_{tool.upper()}"
        path = os.environ.get(variable) or shutil.which(tool)
        if not path or not pathlib.Path(path).is_file():
            parser.error(f"set {variable} to the official program")
        tools[tool] = pathlib.Path(path).resolve()
    work, rasp = options.work.resolve(), options.rasp.resolve()
    home = work / "home"
    home.mkdir(parents=True, exist_ok=True)
    os.environ.update(
        CHECKPOINT_DISABLE="1", HOME=str(home), XDG_CACHE_HOME=str(home / "cache")
    )
    failures, staged = 0, {}
    for name in names:
        kind, lints = RACES[name][0], name == "buf lint"
        if (kind, lints) not in staged:
            found = modules_that_compile(work, tools) if lints else None
            found = [folder for folder in found or repositories(kind, work)]
            found = [folder for folder in found if folder.size]
            found.sort(key=lambda folder: (-folder.size, folder.name))
            staged[kind, lints] = found[:: options.every]
            for folder in staged[kind, lints]:
                folder.stage()
        failures += compare(name, staged[kind, lints], tools, rasp, options)
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
