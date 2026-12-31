import argparse
import concurrent.futures
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import tomllib
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent / "fix_safety"))
sys.path.insert(0, str(HERE))

import checks
import judge
from fetch import fetch

VERSIONS = tomllib.loads((HERE / "tools.toml").read_text())
STEPS = ("lint", "lint-all", "check", "spell", "deadcode")
BUILT = {"py": set(), "js": set(), "go": set(), "rb": set(), "rs": {"target"}}
DEPENDENCIES = {"node_modules", "target", ".venv"}


def pinned():
    found = []
    for line in (HERE / "projects.tsv").read_text().splitlines():
        kind, name, digest, url = line.split("\t")
        found.append((kind, name, digest, url))
    return found


def run(command, folder, seconds=300, **extra):
    environment = {
        **os.environ,
        "RASP_NO_CACHE": "1",
        "RASP_NO_DAEMON": "1",
        "NO_COLOR": "1",
        "CI": "true",
        **extra,
    }
    for name in ("GITHUB_ACTIONS", "FORCE_COLOR"):
        environment.pop(name, None)
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        child = subprocess.Popen(
            [str(part) for part in command],
            cwd=folder,
            env=environment,
            stdin=subprocess.DEVNULL,
            stdout=out,
            stderr=err,
            start_new_session=True,
        )
        try:
            code = child.wait(seconds)
        except subprocess.TimeoutExpired:
            code = "timeout"
        try:
            os.killpg(child.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        child.wait()
        out.seek(0)
        err.seek(0)
        return (
            code,
            out.read().decode("utf-8", "replace"),
            err.read().decode("utf-8", "replace"),
        )


def git(folder, *arguments):
    identity = ["-c", "user.name=fix", "-c", "user.email=fix@example.invalid"]
    settings = ["-c", "core.autocrlf=false", "-c", "core.safecrlf=false"]
    done = subprocess.run(
        ["git", *identity, *settings, *arguments],
        cwd=folder,
        capture_output=True,
        check=True,
    )
    return done.stdout.decode("utf-8", "replace")


def tools(folder):
    python = folder / "python"
    if not (python / "bin/ruff").exists():
        subprocess.run(["uv", "venv", "-q", "--clear", python], check=True)
        subprocess.run(
            ["uv", "pip", "install", "-q", "-p", python / "bin/python"]
            + [f"{name}=={version}" for name, version in VERSIONS["python"].items()],
            check=True,
        )
    if not (folder / "node_modules/.bin/knip").exists():
        subprocess.run(
            ["npm", "install", "--prefix", folder, "--no-audit", "--no-fund"]
            + ["--ignore-scripts", "--silent"]
            + [f"{name}@{version}" for name, version in VERSIONS["node"].items()],
            check=True,
        )
    gems = folder / "gems"
    for name, version in VERSIONS["ruby"].items():
        if not (gems / f"gems/{name}-{version}").exists():
            subprocess.run(
                ["gem", "install", "--silent", "--no-document", "-i", gems]
                + [name, "-v", version],
                check=True,
            )
    return {
        "ruff": [python / "bin/ruff"],
        "typos": [python / "bin/typos"],
        "blanks": [python / "bin/trailing-whitespace-fixer"],
        "ends": [python / "bin/end-of-file-fixer"],
        "lines": [python / "bin/mixed-line-ending", "--fix=auto"],
        "oxlint": [folder / "node_modules/.bin/oxlint"],
        "knip": [folder / "node_modules/.bin/knip"],
        "typescript": [folder / "node_modules/typescript"],
        "rubocop": ["env", f"GEM_PATH={gems}", gems / "bin/rubocop"],
    }


def top(kind, folder):
    inner = [path for path in folder.iterdir() if path.name != ".git"]
    while len(inner) == 1 and inner[0].is_dir():
        folder = inner[0]
        inner = list(folder.iterdir())
    if kind != "go" or (folder / "go.mod").exists():
        return folder
    modules = sorted(folder.rglob("go.mod"), key=lambda path: len(path.parts))
    return modules[0].parent if modules else folder


def project_folder(work, kind, name, digest, url):
    label = f"{kind}-{name.replace('/', '_')}"
    source = work / "sources"
    home = work / "projects" / label
    if (home / ".git/ready").exists():
        return home
    fetch(source, label, [(".", digest, url)])
    shutil.rmtree(home, ignore_errors=True)
    home.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(top(kind, source / label), home, symlinks=True)
    for extra in ("vendor", "node_modules"):
        if kind == "js" and extra == "node_modules":
            shutil.rmtree(home / extra, ignore_errors=True)
    for path in [*home.rglob(".git"), *home.rglob(".gitmodules")]:
        shutil.rmtree(path) if path.is_dir() else path.unlink()
    git(home, "init", "-q")
    git(home, "add", "-A", "-f")
    git(home, "commit", "-q", "--no-verify", "-m", "start")
    checks.prepare(kind, home, work / "homes" / label, run)
    left = git(home, "status", "--porcelain", "--ignored", "-uall").splitlines()
    tops = {
        line[3:].strip('"').split("/")[0] for line in left if line[:2] in {"??", "!!"}
    }
    kept = {name for name in tops if name in DEPENDENCIES}
    nested = {
        "/".join(part[: part.index(name) + 1])
        for line in left
        for part in [line[3:].strip('"').split("/")]
        for name in DEPENDENCIES
        if name in part
    }
    others = {
        line[3:].strip('"')
        for line in left
        if line[:2] in {"??", "!!"}
        and not DEPENDENCIES & set(line[3:].strip('"').split("/"))
    }
    exclude = sorted(f"/{path}" for path in kept | nested | others | BUILT[kind])
    (home / ".git/info/exclude").write_text("\n".join(exclude) + "\n")
    git(home, "checkout", "-q", "-f", "HEAD", "--", ".")
    (home / ".git/ready").write_text("")
    return home


def reset(home):
    git(home, "add", "-A")
    git(home, "reset", "-q", "--hard", "HEAD")


def snapshot(home):
    git(home, "add", "-A")
    return git(home, "write-tree").strip()


def sides(step, kind, home, found, rasp):
    files = git(home, "ls-files", "-z").split("\0")[:-1]
    texts = [
        path
        for path in files
        if (home / path).is_file()
        and not (home / path).is_symlink()
        and b"\0" not in (home / path).read_bytes()[:8192]
    ]
    pairs = []
    if step in {"lint", "lint-all"}:
        everything = step == "lint-all"
        flags = {"py": ["--select", "ALL"], "js": ["-D", "all"]}.get(kind, [])
        if everything and not flags:
            return []
        extra = flags if everything else []
        pairs.append(
            ("rasp", [[rasp, "lint", "--fix", "--output-format", "json", *extra]])
        )
        if kind == "py":
            pairs.append(
                (
                    "ruff",
                    [
                        [*found["ruff"], "check", "--no-cache", "--fix"]
                        + ["--output-format", "json", *extra]
                    ],
                )
            )
        elif kind == "js":
            pairs.append(
                ("oxlint", [[*found["oxlint"], "--fix", "--format", "json", *extra]])
            )
            own = home / "node_modules/.bin"
            if not everything and (own / "eslint").exists() and has_eslint(home):
                pairs.append(("eslint", [[own / "eslint", "--fix", "-f", "json", "."]]))
            if not everything and (own / "biome").exists():
                pairs.append(
                    (
                        "biome",
                        [
                            [own / "biome", "check", "--write", "--reporter=json"]
                            + ["--max-diagnostics=none"]
                        ],
                    )
                )
        elif kind == "rb":
            pairs.append(
                (
                    "rubocop",
                    [[*found["rubocop"], "-a", "--cache", "false", "-f", "json"]],
                )
            )
        elif kind == "rs":
            pairs.append(
                (
                    "clippy",
                    [
                        ["cargo", "clippy", "--workspace", "--all-targets", "--fix"]
                        + ["--allow-dirty", "--allow-staged", "--allow-no-vcs", "-q"]
                    ],
                )
            )
        else:
            return []
    elif step == "check":
        pairs = [
            ("rasp", [[rasp, "check", "--fix", "--format", "json"]]),
            (
                "pre-commit-hooks",
                [[*found[name], *texts] for name in ("blanks", "ends", "lines")],
            ),
        ]
    elif step == "spell":
        pairs = [
            ("rasp", [[rasp, "spell", "--fix", "--format", "json"]]),
            ("typos", [[*found["typos"], "-w", "--format", "json"]]),
        ]
    elif step == "deadcode" and kind == "js":
        pairs = [
            ("rasp", [[rasp, "deadcode", "--fix", "--reporter", "json"]]),
            (
                "knip",
                [[*found["knip"], "--fix", "--no-progress", "--reporter", "json"]],
            ),
        ]
    elif step == "deadcode" and kind == "rs" and shutil.which("cargo-machete"):
        pairs = [
            ("rasp", [[rasp, "deadcode", "--fix"]]),
            ("cargo-machete", [["cargo-machete", "--fix"]]),
        ]
    return pairs


def has_eslint(home):
    manifest = home / "package.json"
    return (
        any(home.glob(".eslintrc*"))
        or any(home.glob("eslint.config.*"))
        or (manifest.exists() and '"eslintConfig"' in manifest.read_text())
    )


def without_fix(command):
    dropped = {"--fix", "-w", "-a", "--write"}
    return [part for part in command if part not in dropped]


def side(job, tool, commands, before):
    kind, home, found, seconds = job
    old = None
    if len(commands) == 1:
        plain = run(without_fix(commands[0]), home)
        usual = (0, 2) if tool == "typos" else (0, 1)
        old = judge.findings(tool, plain[1], home) if plain[0] in usual else None
        reset(home)
    said = [run(command, home) for command in commands]
    after = snapshot(home)
    result = {
        "tool": tool,
        "exit": [code for code, _, _ in said],
        "errors": [err[-400:] for code, _, err in said if code not in (0, 1)],
    }
    names = git(home, "diff", "--no-renames", "--name-only", "-z", "HEAD", after).split(
        "\0"
    )[:-1]
    result["files"] = len(names)
    result["tree"] = after
    if names:
        result.update(judge.compare(home, names, found["typescript"][0]))
        seen = checks.observe(kind, home, seconds, run, before)
        result["worse"] = checks.worse(before, seen)
        if result["worse"]:
            reset_to(home, after)
            seen = checks.observe(kind, home, seconds, run, before)
            twice = set(checks.worse(before, seen))
            result["worse"] = [one for one in result["worse"] if one in twice]
        reset_to(home, after)
        result["diff"] = git(home, "diff", "--no-renames", "--cached", "HEAD")[:200_000]
        for command in commands:
            run(command, home)
        again = snapshot(home)
        result["again"] = (
            git(home, "diff", "--name-only", "-z", after, again).split("\0")[:-1]
            if again != after
            else []
        )
        reset_to(home, after)
        left = judge.findings(tool, said[-1][1], home)
        if left is not None and old is not None:
            now = run(without_fix(commands[0]), home)[1]
            fresh = judge.findings(tool, now, home) or {}
            result["claims"] = judge.false_claims(old, left, fresh)
    reset(home)
    return result, old


def reset_to(home, tree):
    git(home, "read-tree", "-u", "--reset", tree)
    git(home, "clean", "-q", "-fd")


def measure(arguments):
    row, work, rasp, steps, seconds, out, found = arguments
    kind, name, digest, url = row
    target = out / f"{kind}-{name.replace('/', '_')}.json"
    known = json.loads(target.read_text()) if target.exists() else {}
    wanted = [step for step in steps if step not in known.get("steps", {})]
    if known and not wanted:
        return known
    try:
        home = project_folder(work, kind, name, digest, url)
        reset(home)
        before = known.get("before")
        if before is None:
            first = checks.observe(kind, home, seconds, run, None)
            reset(home)
            before = checks.steady(
                first, checks.observe(kind, home, seconds, run, None)
            )
            reset(home)
        result = {
            "kind": kind,
            "name": name,
            "url": url,
            "before": before,
            "steps": known.get("steps", {}),
            "findings": known.get("findings", {}),
        }
        for step in wanted:
            pairs = sides(step, kind, home, found, rasp)
            job = (kind, home, found, seconds)
            done = [side(job, tool, commands, before) for tool, commands in pairs]
            result["steps"][step] = [entry for entry, _ in done]
            listed = {entry["tool"]: old for entry, old in done}
            result["findings"][step] = judge.same_findings(listed)
            target.write_text(json.dumps(result, indent=1))
        target.write_text(json.dumps(result, indent=1))
        return result
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        said = getattr(error, "stderr", b"") or b""
        return {
            "kind": kind,
            "name": name,
            "error": f"{error} {said.decode('utf-8', 'replace')[-300:]}",
        }


def table(results):
    totals = {}
    for result in results:
        for step, entries in result.get("steps", {}).items():
            for entry in entries:
                counts = totals.setdefault((step, entry["tool"]), Counter())
                counts["projects"] += 1
                counts["files"] += entry["files"]
                counts.update(judge.counts(entry))
    return totals


def main():
    parser = argparse.ArgumentParser(
        description="Fix real projects with rasp and the official tools, then build and test them"
    )
    parser.add_argument("--rasp", type=Path, default=ROOT / "target/release/rasp")
    parser.add_argument("--work", type=Path, default=Path.home() / "fix-effects")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--steps", default=",".join(STEPS))
    parser.add_argument("--projects", default="")
    parser.add_argument("--jobs", type=int, default=3)
    parser.add_argument("--seconds", type=int, default=120)
    parser.add_argument("--prepare", action="store_true")
    parser.add_argument("--data", type=Path)
    options = parser.parse_args()
    work = options.work.resolve()
    out = (options.out or work / "results").resolve()
    out.mkdir(parents=True, exist_ok=True)
    wanted = re.compile(options.projects)
    rows = [row for row in pinned() if wanted.search(f"{row[0]}-{row[1]}")]
    found = tools(work / "tools")
    steps = [] if options.prepare else options.steps.split(",")
    jobs = [
        (row, work, options.rasp.resolve(), steps, options.seconds, out, found)
        for row in rows
    ]
    results = []
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for future in concurrent.futures.as_completed(
            [pool.submit(measure, job) for job in jobs]
        ):
            result = future.result()
            results.append(result)
            print(judge.line(result), flush=True)
    for (step, tool), counts in sorted(table(results).items()):
        print(step, tool, dict(counts))
    if options.data:
        options.data.write_text(judge.data(results, VERSIONS, options.rasp, run))
    return 0


if __name__ == "__main__":
    sys.exit(main())
