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
from datetime import UTC, datetime
from pathlib import Path

import ci_steps
import release_times as times

STEPS = times.ROOT / "eval/ci-steps.toml"
SITE = times.ROOT / "site/src/data/ci-steps.json"
RELEASES = {
    "typos": "https://github.com/crate-ci/typos/releases/download/v{0}/typos-v{0}-x86_64-unknown-linux-musl.tar.gz",
    "shellcheck": "https://github.com/koalaman/shellcheck/releases/download/v{0}/shellcheck-v{0}.linux.x86_64.tar.xz",
}
RASP = "https://github.com/pulkitxm/rasp/releases/download/v{0}"
ASSET = "rasp-x86_64-unknown-linux-musl.tar.xz"
PYTHON = {"black", "codespell", "flake8", "ruff"}
FETCHED_BY_RASP = {"shellcheck": ("probe.sh", "#!/bin/sh\necho hello\n")}
FOUND = [
    re.compile(r"([\d,]+) files? (?:needs?|would be) (?:formatting|reformatted)"),
    re.compile(r"([\d,]+) errors? and ([\d,]+) warnings?"),
]
LEFT = re.compile(r"([\d,]+) files? could not be formatted")
NPM = "--no-audit --no-fund --ignore-scripts --silent"
KINDS = ("goes", "ready", "stays")
NOT_RUN = re.compile(r"not installed|could not be installed|command not found")
SILENT = "--diff"
INPUTS = ("commit", "dir", "tools", "typos", "runs", "rasp")


def load(kind="step"):
    return tomllib.loads(STEPS.read_text())[kind]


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
    return inner[0] if inner and not (box / name_of(tool)).exists() else box


def once_measured(name, out, path, measure):
    if name in out:
        return
    found = measure()
    if found.get("exit") != 0:
        raise ValueError(f"{name} was not installed: {found}")
    out[name] = {**found, "date": today(), "machine": times.machine()}
    path.write_text(json.dumps(out, indent=1))
    print(name, found["s"], flush=True)


def install(tools, version, env, path):
    out = json.loads(path.read_text()) if path.exists() else {}
    for tool in [f"rasp@{version}", *tools]:
        box = folder_of(tool)
        once_measured(
            tool,
            out,
            path,
            lambda tool=tool, box=box: times.measure(
                ["sh", "-c", install_script(tool, box)],
                times.HOME,
                env,
                lambda: empty(tool, box, env),
            ),
        )
    box = folder_of(f"rasp@{version}")
    once_measured(
        f"rasp@{version} unpacked",
        out,
        path,
        lambda: times.measure(["tar", "-xJf", ASSET], box, env),
    )
    rasp = next(box.rglob("rasp"))
    for tool in sorted({name_of(tool) for tool in tools} & set(FETCHED_BY_RASP)):
        once_measured(
            f"rasp@{version} for {tool}",
            out,
            path,
            lambda tool=tool: fetched_by_rasp(tool, rasp, env),
        )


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


def today():
    return datetime.now(UTC).date().isoformat()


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
    return None


def exit_of(command, folder, env, box):
    return times.run_once(together([command], box), folder, env)[1]


def report(command, folder, env, box):
    _, code, tail = times.run_once(together([command], box), folder, env)
    left = LEFT.search(tail)
    found = findings(tail)
    if NOT_RUN.search(tail):
        raise ValueError(f"rasp missed a tool: {tail.strip()[-300:]}")
    if code == 0 and SILENT not in command and not times.files_seen(tail):
        raise ValueError(f"{command} checked no file: {tail.strip()[-300:]}")
    if code != 0 and found is None and not left:
        raise ValueError(f"rasp stopped with {code}: {tail.strip()[-300:]}")
    out = {"exit": code, "found": found or 0}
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
        _, code, tail = times.run_once([str(rasp), "config", "migrate"], place, env)
        if code != 0:
            raise ValueError(f"rasp config migrate: {code} {tail.strip()[-300:]}")


def inputs(step, version):
    return {"version": version} | {name: step.get(name) for name in INPUTS}


def measured(path, step, version):
    if not path.exists():
        return None
    found = json.loads(path.read_text())
    return found if found.get("inputs") == inputs(step, version) else None


def bench(step, root, rasp, env):
    at = times.head(root)
    if at != step["commit"]:
        raise ValueError(f"{root.name} is at {at}, not at {step['commit']}")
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
            "exits": [exit_of(run, folder, env, box) for run in step["runs"]],
        }
        written = changed_files(root)
        if written:
            raise ValueError(f"the step wrote {written[:3]} in {step['repo']}")
        migrate(step, root, folder, rasp, env)
        commands = [rasp_command(rasp, line, folder) for line in step["rasp"]]
        out["rasp"] = times.measure(together(commands, box), folder, env, fresh)
        out["reports"] = [report(command, folder, env, box) for command in commands]
    times.reset(root)
    return out


def needed(step, side, version):
    if side == "rasp":
        return [f"rasp@{version}"] + [
            f"rasp@{version} for {name_of(tool)}"
            for tool in step["tools"]
            if name_of(tool) in FETCHED_BY_RASP
        ]
    if step["install"] == "goes":
        return [tool for tool in step["tools"] if tool != "rustfmt"]
    return []


def total(step, side, installs, version):
    extra = needed(step, side, version)
    missing = [name for name in extra if name not in installs]
    if missing:
        raise ValueError(f"the install of {missing} was not measured")
    return round(step[side]["s"] + sum(installs[name]["s"] for name in extra), 3)


def one_machine(rows):
    machines = [row["machine"] for row in rows]
    if any(machine != machines[0] for machine in machines):
        raise ValueError("the steps and installs ran on different machines")
    return machines[0]


def survey_counts(report):
    rows = report["repos"]
    jobs = [job for row in rows for job in row["jobs"].values()]
    kinds = Counter(job["verdict"] for job in jobs)
    return {
        "repos": len(rows),
        "with_workflows": sum(bool(row["jobs"]) for row in rows),
        "missing": len(report["missing"]),
        "unread": sum(len(row["unread"]) for row in rows),
        "jobs": len(jobs),
        "kinds": {kind: kinds[kind] for kind in ci_steps.VERDICTS},
    }


def collected(steps, results, installs, version):
    out = []
    for step in steps:
        key = f"{step['repo']} {step['job']}"
        found = results[key]
        for side in ("tool", "rasp"):
            code = found[side].get("exit")
            if code is None:
                raise ValueError(f"{key}: {side} did not finish")
            if code < 0:
                raise ValueError(f"{key}: {side} crashed")
        if found["exits"] != step.get("exits", [0] * len(step["runs"])):
            raise ValueError(f"{key}: the step of the project ends {found['exits']}")
        joined = {**step, **found}
        out.append(
            {
                "repo": step["repo"],
                "commit": step["commit"],
                "job": step["job"],
                "tools": step["tools"],
                "install": step["install"],
                "tool_run_s": found["tool"]["s"],
                "rasp_run_s": found["rasp"]["s"],
                "tool_s": total(joined, "tool", installs, version),
                "rasp_s": total(joined, "rasp", installs, version),
                "tool_fails": any(found["exits"]),
                "rasp_fails": any(part["exit"] for part in found["reports"]),
                "rasp_found": sum(part["found"] for part in found["reports"]),
                "rasp_refused": sum(
                    part.get("refused", 0) for part in found["reports"]
                ),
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
    args = parser.parse_args()
    if args.task == "collect" and not args.survey:
        parser.error("collect needs --survey")
    if args.task == "collect" and args.only:
        parser.error("collect needs every step")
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
        env = {**times.environment(), **keep}
        install(tools, args.version, env, results / "installs.json")
    elif args.task == "run":
        rasp = next(folder_of(f"rasp@{args.version}").rglob("rasp"))
        for index, step in enumerate(steps):
            path = result(step)
            if measured(path, step, args.version):
                continue
            found = {
                "inputs": inputs(step, args.version),
                "date": today(),
                "machine": times.machine(),
                **bench(step, root(step), rasp, times.environment()),
            }
            path.write_text(json.dumps(found, indent=1))
            print(index, step["repo"], step["job"], json.dumps(found), flush=True)
    else:
        installs = json.loads((results / "installs.json").read_text())
        found = {}
        for step in steps:
            key = f"{step['repo']} {step['job']}"
            found[key] = measured(result(step), step, args.version)
            if not found[key]:
                raise ValueError(f"{key} was not measured with these inputs")
        names = {f"rasp@{args.version} unpacked"}
        for step in steps:
            for side in ("tool", "rasp"):
                names.update(needed(step, side, args.version))
        rows = [*found.values(), *(installs[name] for name in sorted(names))]
        dates = {row["date"] for row in rows}
        data = {
            "rasp": args.version,
            "dates": sorted({min(dates), max(dates)}),
            "machine": one_machine(rows),
            "survey": survey_counts(json.loads(args.survey.read_text())),
            "install_s": installs[f"rasp@{args.version}"]["s"],
            "unpack_s": installs[f"rasp@{args.version} unpacked"]["s"],
            "left_out": load("left_out"),
            "steps": collected(steps, found, installs, args.version),
        }
        SITE.write_text(json.dumps(data, indent=1) + "\n")


if __name__ == "__main__":
    main()
