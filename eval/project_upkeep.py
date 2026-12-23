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
        "exit": code,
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
        return strings(before) != strings(after)
    except (SyntaxError, ValueError):
        return False


def changed(folder, home, *more):
    listed = git(folder, home, "diff", "--name-only", "-z", *more)
    return [name for name in listed.split("\0") if name]


def fixed(rasp, folder, home):
    code, _ = run(rasp, ["--fix", "-q"], folder, home)
    if code not in (0, 1):
        raise ValueError(f"rasp --fix ended with {code} in {folder}")


def measure(rasp, folder, home):
    first = findings(rasp, folder, home)
    code, text = run(
        rasp, ["doctor", "--format", "json", "--fail-on", "none"], folder, home
    )
    score = json.loads(text).get("score") if text.strip() else None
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
    left = findings(rasp, folder, home)
    return {
        "files": first["files"],
        "errors": first["errors"],
        "rules": first["rules"],
        "left_errors": left["errors"],
        "left": left["rules"],
        "again": len(again),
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

    def step(*arguments):
        code, text = run(rasp, arguments, folder, home, errors=True)
        command = " ".join(["rasp", *arguments])
        steps.append({"command": command, "exit": code, "said": said(text)})

    step("--deny-warnings")
    (folder / "rasp.toml").write_text(CONFIG)
    step("--fix")
    step("--fix")
    step("--deny-warnings")
    git(folder, home, "add", "-A")
    git(folder, home, "commit", "-q", "-m", "x")
    (folder / NEW[0]).write_text(NEW[1])
    git(folder, home, "add", "-A")
    step("doctor", "--base", "HEAD", "--fail-on", "warn")
    step("--changed", "--deny-warnings")
    (folder / "rasp.toml").write_text(MISTAKE)
    step("--deny-warnings")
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
