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

[tasks.tools]
run = "sh install.sh"
setup = true
inputs = ["install.sh"]

[tasks.pour]
run = "sh pour.sh"
deps = ["tools"]
inputs = ["pour.sh"]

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
INSTALL = """if ! command -v deno; then
  printf '#!/bin/sh\\necho tea\\n' > ../bin/deno
  chmod +x ../bin/deno
fi
echo installed > ../installed
"""
FILES = {
    ".github/workflows/tea.yml": WORKFLOW,
    ".gitignore": ".rasp/\ntea.out\n",
    "brew.js": 'console.log(process.env.GITHUB_TOKEN ? "green" : "black");\n',
    "film.js": 'const browser = { driver: "playwright", channel: "chrome" };\n\nconsole.log(browser.channel, "ffprobe");\n',
    "install.sh": INSTALL,
    "package-lock.json": '{\n  "name": "tea-house",\n  "lockfileVersion": 3,\n  "packages": {}\n}\n',
    "package.json": '{\n  "name": "tea-house",\n  "version": "1.0.0",\n  "private": true,\n  "workspaces": ["packages/*"]\n}\n',
    "packages/leaves/check.js": 'console.log("leaves");\n',
    "packages/leaves/leaves.js": "exports.leaves = 3;\n",
    "packages/leaves/package.json": '{\n  "name": "leaves",\n  "version": "1.0.0"\n}\n',
    "packages/shop/check.js": 'const { leaves } = require("../leaves/leaves.js");\n\nconsole.log(leaves);\n',
    "packages/shop/package.json": '{\n  "name": "shop",\n  "version": "1.0.0",\n  "dependencies": { "leaves": "*" }\n}\n',
    "pour.sh": "deno --version\n",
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
    "tools",
    "pour",
)
TARGETS = ("ci", "pour")
BROUGHT = "deno"
MORE = {
    "install.sh": "echo more\n",
    "packages/leaves/leaves.js": "exports.sugar = 1;\n",
}


def make(project):
    (project.parent / "bin").mkdir(parents=True)
    for name, text in FILES.items():
        path = project / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")
    subprocess.run(["git", "init", "-q", str(project)], check=True)


def without_the_brought(path):
    folders = path.split(os.pathsep)
    return [folder for folder in folders if not shutil.which(BROUGHT, path=folder)]


def run(rasp, project, first=None):
    env = dict(os.environ, NO_COLOR="1", RASP_NO_DAEMON="1")
    own = [str(first)] if first else []
    own.append(str(project.parent / "bin"))
    env["PATH"] = os.pathsep.join(own + without_the_brought(env["PATH"]))
    codes = []
    states = {}
    for target in TARGETS:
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
        for line in said.splitlines():
            words = line.split()
            if len(words) > 1 and words[1] in TASKS:
                states[words[1]] = words[-1] == "cached"
        print(said)
        print(f"took {took:.3f} s, exit code {done.returncode}", flush=True)
        codes.append(done.returncode)
    return max(codes, key=abs), states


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


def image():
    names = ("ImageOS", "ImageVersion")
    return " ".join(os.environ.get(name, "unknown") for name in names)


def append(path, text):
    with path.open("a", encoding="utf-8", newline="\n") as file:
        file.write(text)


def fill(rasp, work):
    project = work / "first" / "project"
    make(project)
    code, states = run(rasp, project)
    problems = [] if code == 0 else [f"the first run ended with {code}"]
    problems += [f"{task} did not run" for task in TASKS if task not in states]
    if not problems:
        shutil.copytree(project / ".rasp", work / "cache")
        (work / "cache" / "image").write_text(image(), encoding="utf-8")
    return problems


def read(rasp, work):
    cases = (
        ("the same files", None, None, ()),
        ("another php", "php", None, ()),
        ("another node", "node", None, ("brew", "film", "unit#leaves", "unit#shop")),
        ("another gcc", "gcc", None, ("compile",)),
        ("another browser", "google-chrome", None, ("brew", "film")),
        ("another ffprobe", "ffprobe", None, ("brew", "film")),
        ("another deno", "deno", None, ("lint", "brew", "tools", "pour")),
        (
            "another install script",
            None,
            "install.sh",
            ("check", "brew", "tools", "pour"),
        ),
        (
            "another package below",
            None,
            "packages/leaves/leaves.js",
            ("check", "lint", "brew", "unit#leaves", "unit#shop"),
        ),
    )
    unsure = {
        "another node": {"lint"},
        "another install script": {"lint", "schema"},
        "another package below": {"schema"},
    }
    filled_on = (work / "cache" / "image").read_text(encoding="utf-8")
    is_another_image = filled_on != image()
    of_the_image = {"brew", "film", "tools", "pour"}
    problems = []
    for number, (title, tool, file, again) in enumerate(cases):
        print(f"== {title}", flush=True)
        project = work / f"second-{number}" / "project"
        make(project)
        shutil.copytree(work / "cache", project / ".rasp")
        first = None
        if tool:
            real = sys.executable if tool == BROUGHT else shutil.which(tool)
            first = program(work / f"path-{number}", tool, real)
        if file:
            append(project / file, MORE[file])
        code, states = run(rasp, project, first)
        if code != 0:
            problems.append(f"{title}: the run ended with {code}")
        was_started = (project.parent / "installed").exists()
        is_wanted = "tools" in again
        if was_started is not is_wanted and not (was_started and is_another_image):
            meant = "started" if is_wanted else "left alone"
            problems.append(f"{title}: the setup task should have been {meant}")
        for task in TASKS:
            if task in unsure.get(title, set()):
                continue
            wanted = task not in again
            if wanted and is_another_image and task in of_the_image:
                continue
            if states.get(task) is not wanted:
                meant = "cached" if wanted else "run again"
                problems.append(f"{title}: {task} should have been {meant}")
    return problems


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
