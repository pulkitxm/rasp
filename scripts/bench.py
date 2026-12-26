#!/usr/bin/env python3
import argparse
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from itertools import product
from pathlib import Path
from queue import Queue

USAGE = """Measure how much work rasp does, and compare its speed with other tools.

  bench.py count --head target/release/rasp [--base old/rasp] [--limit 3]
      Counts instructions under valgrind on a generated project. With --base it
      fails when a command needs more than --limit percent more instructions
      than before. The order in which threads run changes the count a little,
      so a command past the limit is counted 10 more times in both binaries,
      and the lowest counts are compared. A command that the old rasp cannot
      run is reported and not compared. Also lists the size of both binaries,
      which never fails the run. fmt cold and fmt warm read no Rust files.
      fmt rust reads a few of them and also counts the programs that rasp
      starts, so that the built-in formatter is compared with the rustfmt it
      replaced. lint reads only the Python and TypeScript files, as other
      linters are separate programs whose work is not counted.
      files keeps its answer until the end, as it would otherwise print early
      or late depending on the clock. spell cold may need 2 percent more than
      the limit: typos searches a short text once for each character, and where
      the linker puts that text changes the whole count by up to 4 percent.
      "lint one" lints a single small script, and "long line" one with thousands
      of findings on a single line, like a minified file.

  bench.py race FOLDER --rasp target/release/rasp [--runs 10]
      Times rasp against ripgrep, fd and tokei on FOLDER with hyperfine, and
      times rasp check cold and repeated.

  bench.py python FOLDER... --rasp target/release/rasp --ruff ruff [--runs 5]
      Times rasp lint and rasp fmt --check against ruff on every FOLDER, cold
      and repeated, and fails when a repeated run is slower than ruff.
"""

CONFIRM = 10

COMMANDS = {
    "start": ["--version"],
    "check cold": ["check", "--quiet"],
    "check warm": ["check", "--quiet"],
    "fmt cold": ["fmt", "--check"],
    "fmt warm": ["fmt", "--check"],
    "fmt rust": ["fmt", "--check"],
    "lint cold": ["lint", "--quiet"],
    "lint warm": ["lint", "--quiet"],
    "spell cold": ["spell", "--quiet"],
    "spell warm": ["spell", "--quiet"],
    "grep": ["grep", "-c", "TODO|FIXME"],
    "files": ["files", "--type", "f", "--max-buffer-time", "600000"],
    "loc": ["loc"],
    "lint": ["lint"],
    "lint one": ["lint", "area1/part1/file1.ts"],
    "long line": ["lint", "bundle/long.js"],
    "python lint cold": ["lint", "--no-fix"],
    "python lint warm": ["lint", "--no-fix"],
    "python fmt cold": ["fmt", "--check"],
    "python fmt warm": ["fmt", "--check"],
}

LAYOUT = {"spell cold": 2}

SOURCES = {
    "py": 'import os\n\n\ndef load_{n}(path: str) -> dict[str, int]:\n    """Read the numbers stored in a file."""\n    found = {{}}\n    with open(os.path.join(path, "part_{n}")) as lines:\n        for line in lines:\n            key, value = line.split("=")\n            found[key] = int(value) + {n}\n    return found\n',
    "ts": 'import {{ read as read{n} }} from "./read";\n\nexport interface Row{n} {{\n  id: number;\n  label: string;\n}}\n\nexport function label{n}(rows: Row{n}[]): string[] {{\n  return rows.filter((row) => row.id > {n}).map((row) => `${{row.id}}: ${{row.label}}`);\n}}\n',
    "json": '{{\n  "name": "part-{n}",\n  "private": true,\n  "values": [{n}, {n}, {n}]\n}}\n',
    "md": "# Part {n}\n\nThis part explains how the *number* {n} is used.\n\n- first item\n- second item\n",
    "css": ".part-{n} {{\n  color: red;\n  margin: 0 {n}px;\n}}\n",
    "yaml": "name: part-{n}\nsteps:\n  - run: build\n  - run: test\n",
    "rs": "pub fn part_{n}(input: &str) -> Option<usize> {{\n    // TODO: accept other separators\n    input.split(',').position(|item| item.len() > {n})\n}}\n",
    "txt": "Plain words for file {n}.   \nThe second line ends without a newline.",
}


RUST_FILES = 16

PYTHON_CONFIGS = {
    "pyproject.toml": """[project]
name = "sample"
version = "1.0.0"
requires-python = ">=3.10"

[tool.other]
extend = true

[tool.ruff]
line-length = 100
extend-exclude = ["generated", "*_pb2.py"]

[tool.ruff.lint]
select = ["E", "F", "I", "UP"]

[tool.ruff.lint.per-file-ignores]
"area0/**" = ["E501"]
"area1/**/file*.py" = ["F401"]
"**/__init__.py" = ["F401", "I001"]
""",
    "area2/pyproject.toml": "[tool.ruff]\nline-length = 80\n",
    "area3/ruff.toml": 'extend = "../pyproject.toml"\nline-length = 90\n',
}


def project(root: Path, files: int, kinds: tuple[str, ...]) -> None:
    for number in range(files):
        kind = kinds[number % len(kinds)]
        folder = root / f"area{number % 7}" / f"part{number % 40}"
        folder.mkdir(parents=True, exist_ok=True)
        copies = 1 if kind in ("json", "yaml") else 1 + number % 5
        body = "".join(
            SOURCES[kind].format(n=10 * number + copy) for copy in range(copies)
        )
        (folder / f"file{number}.{kind}").write_text(body, encoding="utf-8")
        if number % 90 == 0:
            (folder / ".gitignore").write_text("*.log\n/tmp\n", encoding="utf-8")
    (root / ".gitignore").write_text("ignored/\n*.bak\n", encoding="utf-8")
    (root / "ignored").mkdir()
    (root / "ignored" / "unseen.py").write_text("x = 1\n", encoding="utf-8")
    (root / "rasp.toml").write_text("", encoding="utf-8")
    if "ts" in kinds:
        (root / "bundle").mkdir()
        (root / "bundle" / "long.js").write_text("debugger;" * 4000, encoding="utf-8")


def environment(cache: Path) -> dict[str, str]:
    kept = {
        key: value for key, value in os.environ.items() if not key.startswith("RASP_")
    }
    return kept | {
        "RASP_CACHE_DIR": str(cache),
        "RAYON_NUM_THREADS": "1",
        "NO_COLOR": "1",
    }


def run(command: list, root: Path, cache: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        command,
        cwd=root,
        env=environment(cache),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        check=False,
        timeout=600,
    )


def instructions(
    command: list, root: Path, cache: Path, cpu: int, children: bool
) -> int | None:
    counter = (
        "valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=/dev/null"
    )
    with tempfile.TemporaryDirectory() as reports:
        watch = [
            f"--trace-children={'yes' if children else 'no'}",
            f"--log-file={reports}/%p",
        ]
        done = run(
            ["taskset", "-c", str(cpu), *counter.split(), *watch, *command],
            root,
            cache,
        )
        report = "".join(
            path.read_text(errors="replace") for path in sorted(Path(reports).iterdir())
        )
    if done.returncode not in (0, 1):
        return None
    found = re.findall(r"I\s+refs:\s+([\d,]+)", report)
    if not found:
        sys.exit(f"valgrind exited with {done.returncode}:\n{report[-2000:]}")
    return sum(int(refs.replace(",", "")) for refs in found)


def measure(
    binary: Path, name: str, root: Path, repeat: int, cpus: Queue[int]
) -> int | None:
    command = [binary, *COMMANDS[name]]
    if name == "lint":
        command += sorted(root.glob("area*/**/*.[pt][ys]"))
    counts = []
    cpu = cpus.get()
    for _ in range(repeat):
        with tempfile.TemporaryDirectory() as cache:
            if name.endswith("warm"):
                for _ in range(2):
                    run(command, root, Path(cache))
            counts.append(
                instructions(command, root, Path(cache), cpu, name == "fmt rust")
            )
    cpus.put(cpu)
    return None if None in counts else min(counts)


def settle(root: Path) -> None:
    newest = max(path.stat().st_ctime for path in [root, *root.rglob("*")])
    time.sleep(max(0.0, newest + 2.5 - time.time()))


def size(head: Path, base: Path | None) -> str:
    after = head.stat().st_size
    if base is None:
        return f"{'binary bytes':<16} {'not measured':>15} {after:>15}"
    before = base.stat().st_size
    change = 100 * (after - before) / before
    return f"{'binary bytes':<16} {before:>15} {after:>15} {change:>+7.1f}%"


def change(found: dict, name: str) -> float | None:
    head, base = found["head", name], found.get(("base", name))
    return 100 * (head - base) / base if head and base else None


def count(options: argparse.Namespace) -> int:
    if shutil.which("valgrind") is None:
        sys.exit("bench.py count needs valgrind")
    binaries = {"head": options.head.resolve()} | (
        {"base": options.base.resolve()} if options.base else {}
    )
    with tempfile.TemporaryDirectory() as folder:
        base = Path(folder).resolve()
        every = tuple(SOURCES)
        folders = {
            "project": (every, options.files),
            "plain": (tuple(kind for kind in SOURCES if kind != "rs"), options.files),
            "python": (("py",), options.files),
            "rust": (("rs",), RUST_FILES),
        }
        for name, (kinds, files) in folders.items():
            (base / name).mkdir()
            project(base / name, files, kinds)
        for name, text in PYTHON_CONFIGS.items():
            config = base / "python" / name
            config.parent.mkdir(exist_ok=True)
            config.write_text(text, encoding="utf-8")
        roots = {"fmt cold": "plain", "fmt warm": "plain", "fmt rust": "rust"}
        for path in [*base.rglob("*"), base]:
            os.utime(path, (1_700_000_000, 1_700_000_000))
        settle(base)
        names = options.only or list(COMMANDS)
        cpus: Queue[int] = Queue()
        for cpu in sorted(os.sched_getaffinity(0)):
            cpus.put(cpu)

        def counted(names: list[str], repeat: int) -> dict:
            jobs = [(which, name) for name in names for which in binaries]
            with ThreadPoolExecutor(min(options.jobs, cpus.qsize())) as pool:
                counts = pool.map(
                    lambda job: measure(
                        binaries[job[0]],
                        job[1],
                        base
                        / roots.get(
                            job[1], "python" if job[1][:6] == "python" else "project"
                        ),
                        repeat,
                        cpus,
                    ),
                    jobs,
                )
                return dict(zip(jobs, counts, strict=True))

        found = counted(names, options.repeat)
        suspects = [
            name
            for name in names
            if (change(found, name) or 0) > options.limit + LAYOUT.get(name, 0)
        ]
        for job, again in counted(suspects, CONFIRM).items():
            if again or job[0] == "head":
                found[job] = again and min(found[job], again)
    slower, broken = [], []
    print(f"{'command':<16} {'base':>15} {'head':>15} {'change':>8}")
    for name in names:
        head, base = found["head", name], found.get(("base", name))
        more = change(found, name)
        if head is None:
            broken.append(f"{name} fails, so nothing was measured")
            continue
        print(
            f"{name:<16} {base or 'not measured':>15} {head:>15} {'' if more is None else f'{more:+.1f}%':>8}"
        )
        limit = options.limit + LAYOUT.get(name, 0)
        if more is not None and more > limit:
            slower.append(
                f"{name} needs {more:.1f}% more instructions, the limit is {limit:g}%"
            )
    print(size(options.head, options.base))
    for line in slower + broken:
        print(line, file=sys.stderr)
    return 1 if slower or broken else 0


def wall_times(result: dict) -> list[float]:
    return [run["time_wall_clock"]["value"] for run in result["measurements"]]


def hyperfine(
    folder: Path, runs: int, commands: dict[str, str], extra: list[str]
) -> None:
    with tempfile.TemporaryDirectory() as scratch:
        report = Path(scratch) / "report.json"
        named = [
            part for name, command in commands.items() for part in ("-n", name, command)
        ]
        subprocess.run(
            [
                "hyperfine",
                "-N",
                "-i",
                "--warmup",
                "2",
                "--runs",
                str(runs),
                "--export-json",
                report,
                *extra,
                *named,
            ],
            cwd=folder,
            check=True,
            capture_output=True,
        )
        results = json.loads(report.read_text())["results"]
    times = {result["command"]: wall_times(result) for result in results}
    fastest = min(statistics.median(found) for found in times.values())
    for command, found in times.items():
        name = next(
            (name for name, line in commands.items() if line == command), command
        )
        median = statistics.median(found)
        print(
            f"  {name:<22} median {1000 * median:8.1f} ms  min {1000 * min(found):8.1f} ms  {median / fastest:5.2f}x"
        )


def race(options: argparse.Namespace) -> int:
    rasp, folder = options.rasp.resolve(), options.folder.resolve()
    races = {
        "grep": {"rasp grep": f"{rasp} grep TODO|FIXME", "rg": "rg TODO|FIXME"},
        "files": {"rasp files": f"{rasp} files", "fd": "fd"},
        "loc": {"rasp loc": f"{rasp} loc", "tokei": "tokei"},
    }
    for title, commands in races.items():
        print(title)
        present = {
            name: line
            for name, line in commands.items()
            if name.startswith("rasp") or shutil.which(name)
        }
        hyperfine(folder, options.runs, present, [])
    print("check")
    with tempfile.TemporaryDirectory() as cache:
        hyperfine(folder, options.runs, {"start": f"{rasp} --version"}, [])
        cold = f"env RASP_NO_CACHE=1 {rasp} check --quiet"
        filled = f"env RASP_CACHE_DIR={cache}/a {rasp} check --quiet"
        hyperfine(folder, options.runs, {"cold, no cache": cold}, [])
        fresh = f"env RASP_CACHE_DIR={cache}/b {rasp} check --quiet"
        hyperfine(
            folder,
            options.runs,
            {"cold, fills the cache": fresh},
            ["--prepare", f"rm -rf {cache}/b"],
        )
        hyperfine(folder, options.runs, {"repeated": filled}, [])
    return 0


def python(options: argparse.Namespace) -> int:
    rasp, ruff = options.rasp.resolve(), shutil.which(options.ruff)
    if ruff is None:
        sys.exit(f"bench.py python needs ruff, and {options.ruff} was not found")
    jobs = {
        "lint": ("lint --no-fix", "check --no-fix"),
        "fmt": ("fmt --check", "format --check"),
    }
    slower = []
    print(f"{'folder':<20} {'run':<10} {'rasp ms':>9} {'ruff ms':>9} {'rasp/ruff':>10}")
    for folder in options.folders:
        for (name, lines), warm in product(jobs.items(), (False, True)):
            with tempfile.TemporaryDirectory() as scratch:
                report = Path(scratch) / "report.json"
                caches = [f"{scratch}/rasp", f"{scratch}/ruff"]
                commands = [
                    f"env RASP_CACHE_DIR={caches[0]} {rasp} {lines[0]}",
                    f"env RUFF_CACHE_DIR={caches[1]} {ruff} {lines[1]}",
                ]
                before = (
                    [["--warmup", "2"], []]
                    if warm
                    else [["--prepare", f"rm -rf {cache}"] for cache in caches]
                )
                call = ["hyperfine", "-N", "-i", "--runs", str(options.runs)]
                call += ["--export-json", str(report)]
                for extra, command in zip(before, commands, strict=True):
                    call += [*extra, command]
                subprocess.run(call, cwd=folder, check=True, capture_output=True)
                results = json.loads(report.read_text())["results"]
            ours, theirs = (
                1000 * statistics.median(wall_times(result)) for result in results
            )
            run_name = f"{name} {'warm' if warm else 'cold'}"
            print(
                f"{folder.resolve().name:<20} {run_name:<10} {ours:>9.1f} {theirs:>9.1f} {ours / theirs:>10.2f}"
            )
            if warm and ours > theirs:
                slower.append(f"{run_name} on {folder} is slower than ruff")
    for line in slower:
        print(line, file=sys.stderr)
    return 1 if slower else 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description=USAGE, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(dest="command", required=True)
    counting = commands.add_parser(
        "count", help="count instructions, and fail when a command got slower"
    )
    counting.add_argument("--head", type=Path, required=True)
    counting.add_argument("--base", type=Path)
    counting.add_argument("--limit", type=float, default=3)
    counting.add_argument("--files", type=int, default=900)
    counting.add_argument("--repeat", type=int, default=2)
    counting.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    counting.add_argument("--only", action="append", choices=list(COMMANDS))
    racing = commands.add_parser("race", help="time rasp against ripgrep, fd and tokei")
    racing.add_argument("folder", type=Path)
    racing.add_argument("--rasp", type=Path, required=True)
    racing.add_argument("--runs", type=int, default=10)
    against = commands.add_parser("python", help="time rasp against ruff")
    against.add_argument("folders", type=Path, nargs="+")
    against.add_argument("--rasp", type=Path, required=True)
    against.add_argument("--ruff", default="ruff")
    against.add_argument("--runs", type=int, default=5)
    options = parser.parse_args()
    run_command = {"count": count, "race": race, "python": python}
    return run_command[options.command](options)


if __name__ == "__main__":
    sys.exit(main())
