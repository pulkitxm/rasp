"""Measure CI steps of public repositories with their own tools and with rasp."""

import argparse
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import tomllib
from collections import Counter
from pathlib import Path

import release_times as times

STEPS = times.ROOT / "eval/ci-steps.toml"
SITE = times.ROOT / "site/src/data/ci-steps.json"
RELEASES = {
    "typos": "https://github.com/crate-ci/typos/releases/download/v{0}/typos-v{0}-x86_64-unknown-linux-musl.tar.gz",
    "shellcheck": "https://github.com/koalaman/shellcheck/releases/download/v{0}/shellcheck-v{0}.linux.x86_64.tar.xz",
    "actionlint": "https://github.com/rhysd/actionlint/releases/download/v{0}/actionlint_{0}_linux_amd64.tar.gz",
}
RASP = "https://github.com/pulkitxm/rasp/releases/download/v{0}"
ASSET = "rasp-x86_64-unknown-linux-musl.tar.xz"
PYTHON = {"black", "codespell", "flake8", "ruff"}
FETCHED_BY_RASP = {
    "shellcheck": ("probe.sh", "#!/bin/sh\necho hello\n"),
    "actionlint": (
        ".github/workflows/probe.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hello\n",
    ),
}
FOUND = [
    re.compile(r"([\d,]+) files? (?:needs?|would be) (?:formatting|reformatted)"),
    re.compile(r"([\d,]+) errors? and ([\d,]+) warnings?"),
]
LEFT = re.compile(r"([\d,]+) files? could not be formatted")
NPM = "--no-audit --no-fund --ignore-scripts --silent"
KINDS = ("goes", "ready", "stays")


def load(path=STEPS):
    return tomllib.loads(path.read_text())["step"]


def name_of(tool):
    return re.sub(r"(?<=.)@[^@/]*$", "", tool)


def folder_of(tool):
    return times.HOME / "ci-tools" / tool.lstrip("@").replace("/", "-")


def install_script(tool, box):
    name, _, version = tool.rpartition("@")
    target = shlex.quote(str(box))
    if name == "rasp":
        base = RASP.format(version)
        return (
            f"cd {target} && curl -fsSL -o {ASSET} {base}/{ASSET}"
            f" && curl -fsSL -o SHA256SUMS {base}/SHA256SUMS"
            f" && grep ' [*]*{ASSET}$' SHA256SUMS | sha256sum -c --quiet"
            f" && tar -xJf {ASSET}"
        )
    if name in PYTHON:
        return f"{target}/bin/python -m pip install -q --no-cache-dir {name}=={version}"
    if name in RELEASES:
        flag = "J" if RELEASES[name].endswith("xz") else "z"
        url = RELEASES[name].format(version)
        return f"cd {target} && curl -fsSL {url} | tar -x{flag}"
    return f"cd {target} && npm ci --cache {target}/cache {NPM}"


def empty(tool, box, env):
    shutil.rmtree(box, ignore_errors=True)
    box.mkdir(parents=True)
    name, _, version = tool.rpartition("@")
    if name in PYTHON:
        subprocess.run(["python3", "-m", "venv", str(box)], check=True)
    elif name not in RELEASES and name != "rasp":
        (box / "package.json").write_text(json.dumps({"dependencies": {name: version}}))
        subprocess.run(
            f"npm install --package-lock-only {NPM}",
            cwd=box,
            env=env,
            shell=True,
            check=True,
        )


def binaries(tool):
    box = folder_of(tool)
    for folder in (box / "bin", box / "node_modules/.bin"):
        if folder.is_dir():
            return folder
    inner = [path for path in box.iterdir() if path.is_dir()]
    return inner[0] if (box / name_of(tool)).exists() is False and inner else box


def install(tools, version, env, out):
    for tool in [f"rasp@{version}", *tools]:
        box = folder_of(tool)
        if tool in out:
            continue
        out[tool] = times.measure(
            ["sh", "-c", install_script(tool, box)],
            times.HOME,
            env,
            lambda tool=tool, box=box: empty(tool, box, env),
        )
        if out[tool].get("exit") != 0:
            raise ValueError(f"{tool} was not installed: {out[tool]}")
        print(tool, out[tool]["s"], flush=True)
    box = folder_of(f"rasp@{version}")
    out["rasp unpacked"] = times.measure(["tar", "-xJf", ASSET], box, env)
    rasp = next(box.rglob("rasp"))
    for tool in {name_of(tool) for tool in tools} & set(FETCHED_BY_RASP):
        out[f"rasp for {tool}"] = fetched_by_rasp(tool, rasp, env)
    return out


def fetched_by_rasp(tool, rasp, env):
    name, text = FETCHED_BY_RASP[tool]
    with tempfile.TemporaryDirectory(dir=times.HOME / "tmp") as box:
        box = Path(box)
        (box / name).parent.mkdir(parents=True, exist_ok=True)
        (box / name).write_text(text)
        tools = box / "tools"
        env = {**env, "RASP_TOOLS_DIR": str(tools), "RASP_NO_CACHE": "1"}
        env.pop("RASP_OFFLINE", None)
        found = times.measure(
            [str(rasp), "lint", name],
            box,
            env,
            lambda: shutil.rmtree(tools, ignore_errors=True),
        )
        if found.get("exit") != 0 or not any(tools.iterdir()):
            raise ValueError(f"rasp did not fetch {tool}: {found}")
        return found


def tracked(folder, patterns):
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--", *patterns],
        cwd=folder,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return [
        name
        for name in listed.split("\0")
        if name and (folder / name).is_file() and not (folder / name).is_symlink()
    ]


def rasp_command(rasp, command, folder):
    options, split, patterns = command.partition(" -- ")
    words = [str(rasp), *shlex.split(options)]
    if not split:
        return shlex.join(words) if "*" not in options else f"{rasp} {options}"
    files = tracked(folder, shlex.split(patterns))
    if not files:
        raise ValueError(f"no file of {patterns} in {folder}")
    return shlex.join([*words, *files])


def together(commands, box):
    path = box / "step.sh"
    lines = [f"{command} || failed=$?" for command in commands]
    path.write_text("\n".join(["failed=0", *lines, "exit $failed", ""]))
    return ["sh", str(path)]


def number(text):
    return int(text.replace(",", ""))


def findings(output):
    for pattern in FOUND:
        found = pattern.search(output)
        if found:
            return sum(number(part) for part in found.groups())
    return 0


def report(command, folder, env, box):
    _, code, tail = times.run_once(together([command], box), folder, env)
    left = LEFT.search(tail)
    out = {"exit": code, "found": findings(tail)}
    if left:
        out["refused"] = number(left.group(1))
    return out


def changed_files(folder):
    listed = subprocess.run(
        ["git", "status", "--porcelain", "-uall"],
        cwd=folder,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return sorted(line[3:] for line in listed.splitlines())


def migrate(step, root, folder, rasp, env):
    if "typos" in step:
        shutil.copy(root / step["typos"], root / "_typos.toml")
    for place in dict.fromkeys([root, folder]):
        times.run_once([str(rasp), "config", "migrate"], place, env)
    return changed_files(root)


def bench(step, root, rasp, env):
    folder = root / step.get("dir", ".")
    path = ":".join([*(str(binaries(t)) for t in step["tools"] if "@" in t[1:])])
    env = {**env, "RASP_NO_CACHE": "1", "PATH": f"{path}:{env['PATH']}".lstrip(":")}
    if "rustfmt" in step["tools"]:
        env.pop("RASP_CARGO", None)
    times.reset(root)
    with tempfile.TemporaryDirectory(dir=times.HOME / "tmp") as box:
        box = Path(box)

        def fresh():
            times.forget(env)
            for cache in (".ruff_cache", ".mypy_cache"):
                shutil.rmtree(folder / cache, ignore_errors=True)

        out = {
            "tool": times.measure(together(step["runs"], box), folder, env, fresh),
            "exits": [report(run, folder, env, box)["exit"] for run in step["runs"]],
        }
        written = changed_files(root)
        if written:
            raise ValueError(f"the step wrote {written[:3]} in {step['repo']}")
        out["migrated"] = migrate(step, root, folder, rasp, env)
        commands = [rasp_command(rasp, line, folder) for line in step["rasp"]]
        out["rasp"] = times.measure(together(commands, box), folder, env, fresh)
        out["reports"] = [report(command, folder, env, box) for command in commands]
    times.reset(root)
    return out


def total(step, side, installs, version):
    run = step[side].get("s")
    if run is None:
        return None
    if side == "rasp":
        extra = [f"rasp@{version}"] + [
            f"rasp for {name_of(tool)}"
            for tool in step["tools"]
            if f"rasp for {name_of(tool)}" in installs
        ]
    else:
        extra = (
            [tool for tool in step["tools"] if tool in installs]
            if step["install"] == "goes"
            else []
        )
    return round(run + sum(installs[name]["s"] for name in extra), 3)


def survey_counts(rows):
    jobs = [job for row in rows for job in row["jobs"].values()]
    kinds = Counter(job["verdict"] for job in jobs)
    named = [
        row
        for row in rows
        if any(job["verdict"] in ("whole", "part") for job in row["jobs"].values())
    ]
    return {
        "repos": len(rows),
        "with_workflows": sum(bool(row["jobs"]) for row in rows),
        "with_steps": len(named),
        "jobs": len(jobs),
        "kinds": {kind: kinds[kind] for kind in ("whole", "part", "keep", "setup")},
    }


def collected(steps, results, installs, version):
    out = []
    for step in steps:
        key = f"{step['repo']} {step['job']}"
        found = results[key]
        for side in ("tool", "rasp"):
            code = found[side].get("exit")
            if code is not None and code < 0:
                raise ValueError(f"{key}: {side} crashed")
        if any(found["exits"]) and not step.get("may_fail"):
            raise ValueError(f"{key}: the step of the project fails: {found['exits']}")
        joined = {**step, **found}
        out.append(
            {
                "repo": step["repo"],
                "commit": step["commit"],
                "job": step["job"],
                "tools": step["tools"],
                "install": step["install"],
                "tool_run_s": found["tool"].get("s"),
                "rasp_run_s": found["rasp"].get("s"),
                "tool_s": total(joined, "tool", installs, version),
                "rasp_s": total(joined, "rasp", installs, version),
                "rasp_found": sum(part["found"] for part in found["reports"]),
                "rasp_refused": sum(
                    part.get("refused", 0) for part in found["reports"]
                ),
                "migrated": found["migrated"],
            }
        )
    return out


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="clone, install and run write below RASP_TIMES_HOME; install needs the network, run does not",
    )
    parser.add_argument("task", choices=["clone", "install", "run", "collect"])
    parser.add_argument("--version", default="0.1.6")
    parser.add_argument("--only", help="part of a repository name")
    parser.add_argument("--survey", type=Path, help="report of project_survey.py")
    parser.add_argument("--date")
    args = parser.parse_args()
    steps = [step for step in load() if (args.only or "") in step["repo"]]
    clones = times.HOME / "ci-clones"
    results = times.HOME / "ci-results"
    (times.HOME / "tmp").mkdir(parents=True, exist_ok=True)
    results.mkdir(parents=True, exist_ok=True)

    def root(step):
        return clones / step["repo"].lower().replace("/", "__")

    def result(step):
        job = re.sub("[^a-z0-9]+", "-", step["job"].lower())
        return results / f"{root(step).name}--{job}.json"

    if args.task == "clone":
        for step in steps:
            times.clone(step, root(step))
    elif args.task == "install":
        keep = {k: v for k, v in os.environ.items() if re.search("(?i)proxy|cert", k)}
        tools = sorted({t for step in steps for t in step["tools"] if "@" in t[1:]})
        path = results / "installs.json"
        found = json.loads(path.read_text()) if path.exists() else {}
        install(tools, args.version, {**times.environment(), **keep}, found)
        path.write_text(json.dumps(found, indent=1))
    elif args.task == "run":
        rasp = next(folder_of(f"rasp@{args.version}").rglob("rasp"))
        for index, step in enumerate(steps):
            path = result(step)
            if path.exists():
                continue
            found = bench(step, root(step), rasp, times.environment())
            path.write_text(json.dumps(found, indent=1))
            print(index, step["repo"], step["job"], json.dumps(found), flush=True)
    else:
        installs = json.loads((results / "installs.json").read_text())
        found = {}
        for step in steps:
            key = f"{step['repo']} {step['job']}"
            found[key] = json.loads(result(step).read_text())
        data = {
            "rasp": args.version,
            "date": args.date,
            "machine": times.machine(),
            "survey": survey_counts(json.loads(args.survey.read_text())),
            "installs": {name: value["s"] for name, value in installs.items()},
            "steps": collected(steps, found, installs, args.version),
        }
        SITE.write_text(json.dumps(data, indent=1) + "\n")


if __name__ == "__main__":
    main()
