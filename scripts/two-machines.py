import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

CONFIG = """[tasks.lint]
step = "lint"
args = ["packages"]

[tasks.brew]
run = "node brew.js"
cache = true

[tasks.compile]
run = "gcc tea.c -o tea.out"
inputs = ["tea.c"]
outputs = ["tea.out"]

[tasks.film]
run = "node film.js"
inputs = ["film.js"]

[tasks.unit]
run = "node check.js"
workspaces = true
cache = true

[tasks.ci]
deps = ["check", "lint", "schema", "brew", "compile", "film", "unit"]
"""
WORKFLOW = """name: Tea

on: push

permissions:
  contents: read

jobs:
  tea:
    runs-on: ubuntu-latest
    timeout-minutes: 5
    steps:
      - run: echo "tea" >> "$GITHUB_STEP_SUMMARY"
      - run: echo "run=$GITHUB_RUN_ID" >> "$GITHUB_OUTPUT"
"""
FILES = {
    ".github/workflows/tea.yml": WORKFLOW,
    ".gitignore": ".rasp/\ntea.out\n",
    "brew.js": 'console.log(process.env.GITHUB_TOKEN ? "green" : "black");\n',
    "film.js": 'const browser = { driver: "playwright", channel: "chrome" };\n\nconsole.log(browser.channel, "ffprobe");\n',
    "package-lock.json": '{\n  "name": "tea-house",\n  "lockfileVersion": 3,\n  "packages": {}\n}\n',
    "package.json": '{\n  "name": "tea-house",\n  "version": "1.0.0",\n  "private": true,\n  "workspaces": ["packages/*"]\n}\n',
    "packages/leaves/check.js": 'console.log("leaves");\n',
    "packages/leaves/leaves.js": "exports.leaves = 3;\n",
    "packages/leaves/package.json": '{\n  "name": "leaves",\n  "version": "1.0.0"\n}\n',
    "packages/shop/check.js": 'const { leaves } = require("../leaves/leaves.js");\n\nconsole.log(leaves);\n',
    "packages/shop/package.json": '{\n  "name": "shop",\n  "version": "1.0.0",\n  "dependencies": { "leaves": "*" }\n}\n',
    "rasp.toml": CONFIG,
    "tea.c": "int main(void) { return 0; }\n",
}
TASKS = (
    "check",
    "lint",
    "schema",
    "brew",
    "compile",
    "film",
    "unit#leaves",
    "unit#shop",
)
INSTALLED_CONFIG = """[tasks.tools]
setup = true
inputs = ["install.sh"]
run = "sh install.sh"

[tasks.steep]
deps = ["tools"]
inputs = ["steep.sh"]
run = "sh steep.sh"
"""
INSTALLED = {
    ".gitignore": ".rasp/\nbin/\n",
    "install.sh": "command -v zig || cp shelf/zig* bin/\n",
    "rasp.toml": INSTALLED_CONFIG,
    "steep.sh": "zig version\n",
}


def make(project, files=FILES):
    for name, text in files.items():
        path = project / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")
    subprocess.run(["git", "init", "-q", str(project)], check=True)


def run(rasp, project, first=None, target="ci", tasks=TASKS):
    env = dict(os.environ, NO_COLOR="1", RASP_NO_DAEMON="1")
    if first:
        env["PATH"] = str(first) + os.pathsep + env["PATH"]
    started = time.monotonic()
    done = subprocess.run(
        [str(rasp), "run", target],
        cwd=project,
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    took = time.monotonic() - started
    said = done.stdout + done.stderr
    states = {}
    for line in said.splitlines():
        words = line.split()
        if len(words) > 1 and words[1] in tasks:
            states[words[1]] = words[-1] == "cached"
    print(said)
    print(f"took {took:.3f} s, exit code {done.returncode}", flush=True)
    return done.returncode, states


def program(folder, name, real):
    folder.mkdir()
    path = folder / name
    command = f'exec "{Path(real).as_posix()}" "$@"' if real else "exit 1"
    path.write_text(f"#!/bin/sh\n{command}\n", encoding="utf-8", newline="\n")
    path.chmod(0o755)
    if os.name == "nt":
        command = f'@"{real}" %*' if real else "@exit /b 1"
        path.with_suffix(".cmd").write_text(
            f"{command}\r\n", encoding="utf-8", newline=""
        )
    return folder


def install(rasp, project, version, before=None, change=None):
    make(project, INSTALLED)
    say(project / "shelf", "0.14.0")
    (project / "bin").mkdir()
    if before:
        shutil.copytree(before, project / ".rasp")
    if version:
        say(project / "bin", version)
    if change:
        append(project / "install.sh", change)
    code, states = run(rasp, project, project / "bin", "steep", ("tools", "steep"))
    problems = [] if code == 0 else [f"the run ended with {code}"]
    return problems, states, any((project / "bin").iterdir())


def say(folder, version):
    folder.mkdir(exist_ok=True)
    path = folder / "zig"
    path.write_text(
        f"#!/bin/sh\necho {version}\n", encoding="utf-8", newline="\n"
    )
    path.chmod(0o755)
    if os.name == "nt":
        text = f"@echo {version}\r\n"
        path.with_suffix(".cmd").write_text(text, encoding="utf-8", newline="")


def fill_installed(rasp, work):
    problems, states, _ = install(rasp, work / "installing", None)
    if states != {"tools": False, "steep": False}:
        problems.append(f"the first run gave {states}")
    stored = work / "installing" / ".rasp"
    if stored.is_dir():
        shutil.copytree(stored, work / "cache-installed")
    else:
        problems.append("nothing was stored")
    return [f"an installed program: {problem}" for problem in problems]


def read_installed(rasp, work):
    cases = (
        ("the program is missing", None, None, True),
        ("another install script", None, "true\n", False),
        ("another version is there", "0.13.0", None, False),
    )
    found = []
    for number, (title, version, change, is_reused) in enumerate(cases):
        print(f"== an installed program: {title}", flush=True)
        project = work / f"installed-{number}"
        before = work / "cache-installed"
        problems, states, has_it = install(rasp, project, version, before, change)
        if states.get("steep") is not is_reused:
            meant = "cached" if is_reused else "run again"
            problems.append(f"steep should have been {meant}")
        if has_it is is_reused:
            problems.append("the setup task was started or left out wrongly")
        found += [f"an installed program, {title}: {problem}" for problem in problems]
    return found


def image():
    names = ("ImageOS", "ImageVersion")
    return " ".join(os.environ.get(name, "unknown") for name in names)


def append(path, text):
    with path.open("a", encoding="utf-8", newline="\n") as file:
        file.write(text)


def fill(rasp, work):
    project = work / "first"
    make(project)
    code, states = run(rasp, project)
    problems = [] if code == 0 else [f"the first run ended with {code}"]
    problems += [f"{task} did not run" for task in TASKS if task not in states]
    if not problems:
        shutil.copytree(project / ".rasp", work / "cache")
        (work / "cache" / "image").write_text(image(), encoding="utf-8")
    return problems + fill_installed(rasp, work)


def read(rasp, work):
    cases = (
        ("the same files", None, None, ()),
        ("another php", "php", None, ()),
        ("another node", "node", None, ("brew", "film", "unit#leaves", "unit#shop")),
        ("another gcc", "gcc", None, ("compile",)),
        ("another browser", "google-chrome", None, ("brew", "film")),
        ("another ffprobe", "ffprobe", None, ("brew", "film")),
        (
            "another package below",
            None,
            "packages/leaves/leaves.js",
            ("check", "lint", "brew", "unit#leaves", "unit#shop"),
        ),
    )
    unsure = {
        "another node": {"lint"},
        "another package below": {"schema"},
    }
    filled_on = (work / "cache" / "image").read_text(encoding="utf-8")
    has_other_browsers = filled_on != image()
    problems = []
    for number, (title, tool, file, again) in enumerate(cases):
        print(f"== {title}", flush=True)
        project = work / f"second-{number}"
        make(project)
        shutil.copytree(work / "cache", project / ".rasp")
        first = None
        if tool:
            first = program(work / f"path-{number}", tool, shutil.which(tool))
        if file:
            append(project / file, "exports.sugar = 1;\n")
        code, states = run(rasp, project, first)
        if code != 0:
            problems.append(f"{title}: the run ended with {code}")
        for task in TASKS:
            if task in unsure.get(title, set()):
                continue
            wanted = task not in again
            if wanted and has_other_browsers and task in {"brew", "film"}:
                continue
            if states.get(task) is not wanted:
                meant = "cached" if wanted else "run again"
                problems.append(f"{title}: {task} should have been {meant}")
    return problems + read_installed(rasp, work)


def main():
    parser = argparse.ArgumentParser(
        description="Check that a cache filled on one machine is used on another, and only for the same files and tools"
    )
    parser.add_argument("part", choices=("fill", "read"))
    parser.add_argument("rasp", type=Path)
    parser.add_argument("work", type=Path)
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    print(f"{args.part} on the image {image()}", flush=True)
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    act = fill if args.part == "fill" else read
    problems = act(args.rasp.resolve(), work)
    for problem in problems:
        print(f"PROBLEM {problem}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
