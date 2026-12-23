"""Run rasp without a config on public repositories, fix, and count what is left."""

import argparse
import ast
import json
import re
import shutil
import subprocess
import tempfile
import warnings
from collections import Counter
from pathlib import Path

import ci_times
import release_times as times

SITE = times.ROOT / "site/src/data/upkeep.json"
LIMIT = 120
NOT_HERE = "swiftlint"
EXAMPLE = "dandavison/delta"
CONFIG = """[[overrides]]
files = ["src/**"]
rules = { trailing-whitespace = "off" }

[[overrides]]
files = ["etc/performance/**"]
rules = { max-file-size = "off" }

[[overrides]]
files = ["src/features/navigate.rs"]
rules = { debug-leftovers = "off" }
"""
NEW = ("src/new_file.rs", "fn main() {\n    dbg!(1);\n}\n")
MISTAKE = '[rules]\nno-em-dsh = "off"\n'


def run(program, arguments, folder, home, errors=False):
    env = {
        "PATH": "/usr/bin:/bin",
        "HOME": str(home),
        "RASP_OFFLINE": "1",
        "RASP_NO_CACHE": "1",
        "NO_COLOR": "1",
        "LANG": "C.UTF-8",
        "GIT_CONFIG_NOSYSTEM": "1",
    }
    done = subprocess.run(
        [str(program), *arguments],
        cwd=folder,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT if errors else subprocess.DEVNULL,
        timeout=LIMIT,
    )
    if done.returncode < 0:
        raise ValueError(f"{arguments} crashed in {folder}")
    return done.returncode, done.stdout.decode(errors="replace")


def git(folder, home, *arguments):
    code, text = run(
        "git",
        ["-c", "user.name=a", "-c", "user.email=a@example.com", *arguments],
        folder,
        home,
    )
    if code != 0:
        raise ValueError(f"git {arguments} failed in {folder}")
    return text


def findings(rasp, folder, home):
    code, text = run(rasp, ["--format", "json"], folder, home)
    if code not in (0, 1):
        raise ValueError(f"rasp ended with {code} in {folder}")
    found = json.loads(text)
    if not found["summary"]["complete"] or found["failed"]:
        raise ValueError(f"the run in {folder} is not complete")
    rules = Counter(row["rule"] for row in found["diagnostics"])
    summary = found["summary"]
    if sum(rules.values()) != summary["errors"] + summary["warnings"]:
        raise ValueError(f"the report of {folder} does not add up")
    return {
        "files": found["filesChecked"],
        "errors": summary["errors"],
        "rules": dict(rules.most_common()),
    }


def strings(source):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        tree = ast.parse(source)
    alone = {id(n.value) for n in ast.walk(tree) if isinstance(n, ast.Expr)}
    return [
        node.value
        for node in ast.walk(tree)
        if isinstance(node, ast.Constant)
        and isinstance(node.value, (str, bytes))
        and id(node) not in alone
    ]


def other_strings(before, after):
    try:
        old = strings(before)
    except (SyntaxError, ValueError):
        return False
    return old != strings(after)


def changed(folder, home, *more):
    listed = git(folder, home, "diff", "--name-only", "-z", *more)
    return [name for name in listed.split("\0") if name]


def health(rasp, folder, home):
    arguments = ["doctor", "--format", "json", "--fail-on", "none"]
    code, text = run(rasp, arguments, folder, home)
    found = json.loads(text)
    missing = [row["name"] for row in found["engines"] if row["status"] == "failed"]
    if missing == [NOT_HERE]:
        return None
    if code != 0 or missing or found["partial"]:
        raise ValueError(f"rasp doctor gave no whole score in {folder}: {code}")
    return found["score"]


def ready(folder, commit, home):
    at = git(folder, home, "rev-parse", "HEAD").strip()
    if at != commit:
        raise ValueError(f"{folder.name} is at {at}, not at {commit}")
    if git(folder, home, "status", "--porcelain"):
        raise ValueError(f"{folder.name} has changes")


def fixed(rasp, folder, home):
    code, _ = run(rasp, ["--fix", "-q"], folder, home)
    if code not in (0, 1):
        raise ValueError(f"rasp --fix ended with {code} in {folder}")


def measure(rasp, folder, home):
    first = findings(rasp, folder, home)
    score = health(rasp, folder, home)
    fixed(rasp, folder, home)
    names = changed(folder, home)
    python = [name for name in names if name.endswith(".py")]
    values = [
        name
        for name in python
        if other_strings(
            git(folder, home, "show", f":{name}"),
            (folder / name).read_text(errors="replace"),
        )
    ]
    git(folder, home, "add", "-A")
    fixed(rasp, folder, home)
    again = changed(folder, home)
    ends = [
        name
        for name in again
        if git(folder, home, "show", f":{name}").rstrip("\r\n")
        == (folder / name).read_text(errors="replace", newline="").rstrip("\r\n")
    ]
    git(folder, home, "add", "-A")
    fixed(rasp, folder, home)
    if changed(folder, home):
        raise ValueError(f"a third fix still changes {folder.name}")
    left = findings(rasp, folder, home)
    return {
        "files": first["files"],
        "errors": first["errors"],
        "rules": first["rules"],
        "left_errors": left["errors"],
        "left": left["rules"],
        "again": len(again),
        "blank_ends": len(ends),
        "changed": len(names),
        "python": len(python),
        "strings": len(values),
        "score": score,
    }


SAID = re.compile(r"^(?:[✗!✓] |gate failed|rasp: )")


def said(text):
    lines = [line for line in text.splitlines() if SAID.match(line)]
    if not lines:
        raise ValueError(f"no result in {text[-300:]}")
    return lines


def example(rasp, folder, home):
    steps = []

    def step(label, *arguments):
        code, text = run(rasp, arguments, folder, home, errors=True)
        command = " ".join(["rasp", *arguments])
        steps.append(
            {"label": label, "command": command, "exit": code, "said": said(text)}
        )

    step("Look", "--deny-warnings")
    (folder / "rasp.toml").write_text(CONFIG)
    step("Add the config, then fix", "--fix")
    step("Fix again", "--fix")
    step("Check, as CI does", "--deny-warnings")
    git(folder, home, "add", "-A")
    git(folder, home, "commit", "-q", "-m", "x")
    (folder / NEW[0]).write_text(NEW[1])
    git(folder, home, "add", "-A")
    step(
        "Commit, add a file with a forgotten dbg!, compare",
        "doctor",
        "--base",
        "HEAD",
        "--fail-on",
        "warn",
    )
    step("Check only what changed since the commit", "--changed", "--deny-warnings")
    (folder / "rasp.toml").write_text(MISTAKE)
    step("Write a rule name wrong", "--deny-warnings")
    return steps


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="reads the clones of ci_times.py and works on copies",
    )
    parser.add_argument("rasp", type=Path)
    args = parser.parse_args()
    rasp = args.rasp.resolve()
    rows = []
    steps = {step["repo"]: step["commit"] for step in ci_times.load()}
    for repo, commit in sorted(steps.items(), key=lambda pair: pair[0].lower()):
        source = times.HOME / "ci-clones" / repo.lower().replace("/", "__")
        for task in [measure, example] if repo == EXAMPLE else [measure]:
            with tempfile.TemporaryDirectory() as box:
                folder = Path(box) / source.name
                shutil.copytree(source, folder, symlinks=True)
                ready(folder, commit, box)
                found = task(rasp, folder, box)
            if task is example:
                shown = found
            else:
                rows.append({"repo": repo, "commit": commit, **found})
        print(repo, flush=True)
    data = {
        "rasp": run(rasp, ["--version"], times.HOME, times.HOME)[1].split()[1],
        "date": ci_times.today(),
        "repos": rows,
        "example": {"repo": EXAMPLE, "config": CONFIG, "steps": shown},
    }
    SITE.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
