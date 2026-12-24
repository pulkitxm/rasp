#!/usr/bin/env python3
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

from gate import shard
from run import ANSI, slug
from sweep import PARSE_FAILED, load_results

EVAL = Path(__file__).resolve().parent
RUNS = 3
RUN_LIMIT_S = 3600
CLONE_LIMIT_S = 1800
SCANNED = re.compile(r"Scanned ([\d,]+) files?")
BROKEN_CONFIG = re.compile(
    r"^error: Failed to parse .+?\.(?:toml|json|jsonc|yaml|yml): ", re.MULTILINE
)
SKIPS = (
    re.compile(r"^error: Failed to parse (?P<path>.+?):\d+:\d+: (?P<reason>.+)$"),
    re.compile(r"^warning: skipped: (?P<path>.+?) \((?P<reason>.+)\)$"),
    re.compile(r"^warning: skipped (?P<path>.+?): (?P<reason>.+)$"),
    re.compile(r"^warning: (?P<path>.+?) (?P<reason>was left as it was: .+)$"),
    re.compile(
        r"^warning: (?P<path>.+?) (?P<reason>(?:could not|contains|names|holds|is) [^/\\]*)"
        r", so it was left unformatted$"
    ),
    re.compile(
        r"^warning: (?P<path>.+?) (?P<reason>holds code that does not parse)"
        r", so that code stays as written$"
    ),
    re.compile(r"^failed (?P<path>.+?)  (?P<reason>.+)$"),
)
KINDS = (
    ("tool", re.compile(r"could not be installed|is not installed")),
    ("time", re.compile(r"timed out|processor time")),
    (
        "memory",
        re.compile(r"MiB of memory|out of memory|OutOfMemory|killed by signal 9"),
    ),
    ("size", re.compile(r"MiB limit")),
)
DIFF_FILES = 5
DIFF_LINES = 40
RAW_BYTES = "* -text -eol -filter -ident -working-tree-encoding\n"
FATAL_KINDS = ("time", "memory", "tool")


def load(manifests, only=None):
    repos = {}
    for manifest in manifests:
        for repo in tomllib.loads(Path(manifest).read_text())["repo"]:
            repos.setdefault(repo["name"], repo)
    chosen = sorted(repos.values(), key=lambda repo: repo["name"].lower())
    return [repo for repo in chosen if not only or repo["name"] in only]


def git_env():
    settings = {
        "core.autocrlf": "false",
        "core.longpaths": "true",
        "core.safecrlf": "false",
        "advice.detachedHead": "false",
        "gc.auto": "0",
        "user.name": "twice",
        "user.email": "twice@example.invalid",
    }
    env = {**os.environ, "GIT_CONFIG_COUNT": str(len(settings))}
    for number, (key, value) in enumerate(settings.items()):
        env[f"GIT_CONFIG_KEY_{number}"] = key
        env[f"GIT_CONFIG_VALUE_{number}"] = value
    return env


def git(path, *args):
    return subprocess.run(
        ["git", *args],
        cwd=path,
        env=git_env(),
        capture_output=True,
        timeout=CLONE_LIMIT_S,
        check=True,
    ).stdout


def start(path):
    git(path, "init", "-q")
    attributes = path / ".git" / "info" / "attributes"
    attributes.parent.mkdir(exist_ok=True)
    attributes.write_text(RAW_BYTES, newline="\n")


def retried(path, *args):
    for wait in (5, 30):
        try:
            return git(path, *args)
        except subprocess.SubprocessError:
            time.sleep(wait)
    return git(path, *args)


def clone(repo, path):
    path.mkdir(parents=True)
    start(path)
    git(path, "remote", "add", "origin", repo["url"])
    fetch = ["fetch", "-q", "--depth", "1"]
    if repo.get("sparse"):
        git(path, "sparse-checkout", "set", "--cone", *repo["sparse"])
        fetch.append("--filter=blob:none")
    retried(path, *fetch, "origin", repo.get("commit") or repo["tag"])
    git(path, "checkout", "-q", "FETCH_HEAD")


def copy(source, path):
    shutil.copytree(source, path, symlinks=True, ignore=shutil.ignore_patterns(".git"))
    start(path)


def snapshot(path):
    git(path, "add", "-A")
    return git(path, "write-tree").decode().strip()


def changed(path, before, after):
    out = git(path, "diff", "--name-only", "--no-renames", "-z", before, after)
    return [name.decode("utf-8", "replace") for name in out.split(b"\0") if name]


def diffs(path, before, after, names):
    found = {}
    for name in names[:DIFF_FILES]:
        text = git(path, "diff", before, after, "--", name).decode("utf-8", "replace")
        found[name] = text.splitlines()[:DIFF_LINES]
    return found


def kind_of(reason):
    return next((kind for kind, pattern in KINDS if pattern.search(reason)), "other")


def skips(output):
    found = {}
    for line in ANSI.sub("", output).splitlines():
        for pattern in SKIPS:
            match = pattern.match(line.rstrip())
            if match:
                path, reason = match["path"], match["reason"]
                found[path] = {
                    "path": path,
                    "kind": kind_of(reason),
                    "reason": reason[:300],
                }
                break
    return [found[path] for path in sorted(found)]


def format_once(rasp, path, cache):
    env = {
        **os.environ,
        "NO_COLOR": "1",
        "RASP_NO_CACHE": "1",
        "RASP_CACHE_DIR": os.environ.get("RASP_CACHE_DIR", str(cache)),
    }
    env.pop("GITHUB_ACTIONS", None)
    env.pop("GITHUB_STEP_SUMMARY", None)
    started = time.monotonic()
    try:
        result = subprocess.run(
            [rasp, "fmt", "."],
            cwd=path,
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=RUN_LIMIT_S,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return {"seconds": RUN_LIMIT_S, "exit": None, "timed_out": True}, ""
    seconds = round(time.monotonic() - started, 3)
    output = (result.stderr + result.stdout).decode("utf-8", "replace")
    return {"seconds": seconds, "exit": result.returncode, "timed_out": False}, output


def crashed(run):
    return run["exit"] is not None and run["exit"] not in (0, 1, 2)


def aborted(run, output):
    if BROKEN_CONFIG.search(output):
        return True
    reached = run.get("files") or PARSE_FAILED.search(output)
    return run["exit"] == 2 and not reached


def check(path, rasp, cache):
    before = snapshot(path)
    runs = []
    for number in range(1, RUNS + 1):
        run, output = format_once(rasp, path, cache)
        after = snapshot(path)
        names = changed(path, before, after)
        run["changed"] = len(names)
        run["changed_files"] = names
        run["skipped"] = skips(output)
        if number > 1 and names:
            run["diffs"] = diffs(path, before, after, names)
        if crashed(run) or "panicked at" in output:
            run["crash"] = ANSI.sub("", output)[-1500:]
        scanned = SCANNED.search(ANSI.sub("", output))
        if scanned:
            run["files"] = int(scanned[1].replace(",", ""))
        if aborted(run, ANSI.sub("", output)):
            run["aborted"] = ANSI.sub("", output)[-1500:]
        runs.append(run)
        before = after
        if run["timed_out"]:
            break
    return runs


def sweep(repo, rasp, source=None):
    with tempfile.TemporaryDirectory(
        prefix="rasp-twice-", ignore_cleanup_errors=True
    ) as scratch:
        path = Path(scratch) / "tree"
        try:
            if source:
                copy(source, path)
            else:
                clone(repo, path)
            runs = check(path, rasp, Path(scratch) / "cache")
        except (OSError, subprocess.SubprocessError) as error:
            detail = getattr(error, "stderr", None)
            text = detail.decode("utf-8", "replace") if detail else str(error)
            return {"name": repo["name"], "error": text[-600:]}
    pinned = repo.get("commit") or repo.get("tag")
    return {"name": repo["name"], "pinned": pinned, "runs": runs}


def later_changes(result):
    return sorted(
        {name for run in result.get("runs", [])[1:] for name in run["changed_files"]}
    )


def totals(results):
    swept = [result for result in results if "runs" in result]
    found = {
        "repos": len(swept),
        "not_swept": len(results) - len(swept),
        "files": sum(result["runs"][0].get("files", 0) for result in swept),
        "repos_changed_again": sum(bool(later_changes(result)) for result in swept),
        "files_changed_second": sum(
            result["runs"][1]["changed"] for result in swept if len(result["runs"]) > 1
        ),
        "files_changed_third": sum(
            result["runs"][2]["changed"] for result in swept if len(result["runs"]) > 2
        ),
        "crashed_runs": sum("crash" in run for r in swept for run in r["runs"]),
        "aborted_runs": sum("aborted" in run for r in swept for run in r["runs"]),
        "unfinished_runs": sum(
            run["timed_out"] for result in swept for run in result["runs"]
        ),
    }
    for kind in ("time", "memory", "tool", "size", "other"):
        found[f"skipped_{kind}"] = len(
            {
                (result["name"], skip["path"])
                for result in swept
                for run in result["runs"]
                for skip in run["skipped"]
                if skip["kind"] == kind
            }
        )
    for number in range(RUNS):
        found[f"seconds_run_{number + 1}"] = round(
            sum(
                result["runs"][number]["seconds"]
                for result in swept
                if len(result["runs"]) > number
            ),
            1,
        )
    return found


def failed(results):
    found = totals(results)
    return bool(
        found["repos_changed_again"]
        or found["crashed_runs"]
        or found["aborted_runs"]
        or found["unfinished_runs"]
        or found["not_swept"]
        or any(found[f"skipped_{kind}"] for kind in FATAL_KINDS)
    )


def stops(results):
    return [
        f"- {result['name']} run {number}: {kind}"
        for result in results
        for number, run in enumerate(result.get("runs", []), 1)
        for kind, found in (
            ("crashed", "crash" in run),
            ("aborted", "aborted" in run),
            ("did not finish", run["timed_out"]),
        )
        if found
    ]


def skipped(results):
    found = {
        (result["name"], skip["path"]): skip
        for result in results
        for run in result.get("runs", [])
        for skip in run["skipped"]
    }
    return sorted(
        ((name, skip) for (name, _), skip in found.items()),
        key=lambda item: (item[1]["kind"] not in FATAL_KINDS, item[0], item[1]["path"]),
    )


def markdown(results):
    lines = ["# Three uncached `rasp fmt` runs", "", "| measure | value |", "|---|---|"]
    lines += [
        f"| {key.replace('_', ' ')} | {value} |"
        for key, value in totals(results).items()
    ]
    changed_again = [result for result in results if later_changes(result)]
    if changed_again:
        lines += ["", "## Changed again on a later run", ""]
        for result in changed_again:
            names = later_changes(result)
            lines.append(f"- {result['name']}: {len(names)} files")
            lines += [f"    - `{name}`" for name in names]
    stopped = stops(results)
    if stopped:
        lines += ["", "## Runs that crashed, aborted or did not finish", ""]
        lines += stopped
    left = skipped(results)
    if left:
        lines += ["", "## Skipped files", ""]
        lines += [
            f"- {name} `{skip['path']}` ({skip['kind']}): {skip['reason']}"
            for name, skip in left
        ]
    broken = [result for result in results if "error" in result]
    if broken:
        lines += ["", "## Not swept", ""]
        lines += [
            f"- {result['name']}: {' '.join(result['error'].split())[:200]}"
            for result in broken
        ]
    slowest = sorted(
        (result for result in results if result.get("runs")),
        key=lambda result: -result["runs"][0]["seconds"],
    )[:20]
    lines += [
        "",
        "## Slowest first runs",
        "",
        "| repo | files | run 1 | run 2 | run 3 |",
    ]
    lines.append("|---|---|---|---|---|")
    for result in slowest:
        seconds = [f"{run['seconds']:.1f}s" for run in result["runs"]]
        seconds += ["-"] * (RUNS - len(seconds))
        files = result["runs"][0].get("files", "-")
        lines.append(f"| {result['name']} | {files} | {' | '.join(seconds)} |")
    return "\n".join(lines) + "\n"


def cmd_run(args):
    if args.dir:
        repos = [{"name": Path(folder).name} for folder in args.dir]
        sources = dict(zip((repo["name"] for repo in repos), args.dir))
    else:
        index, count = (int(part) for part in args.shard.split("/"))
        only = list(args.only or [])
        if args.only_file:
            only += tomllib.loads(Path(args.only_file).read_text())["names"]
        repos = load(args.manifest, only)
        missing = sorted(set(only) - {repo["name"] for repo in repos})
        if missing:
            sys.exit(f"not in any manifest: {', '.join(missing)}")
        repos = shard(repos, index, count)
        sources = {}
    rasp = str(Path(args.rasp).resolve())
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    for repo in repos:
        result = sweep(repo, rasp, sources.get(repo["name"]))
        (out / f"{slug(repo['name'])}.json").write_text(
            json.dumps(result, indent=1) + "\n", encoding="utf-8"
        )
        summary = result.get("error", "")[:200] or " ".join(
            f"{run['seconds']:.1f}s/{run['changed']}" for run in result["runs"]
        )
        print(f"{repo['name']}: {summary}", flush=True)
    return 0


def cmd_report(args):
    results = load_results(args.results)
    expected = [repo["name"] for repo in load(args.expect or [])]
    if args.expect_file:
        expected += tomllib.loads(Path(args.expect_file).read_text())["names"]
    swept = {result["name"] for result in results}
    results += [
        {"name": name, "error": "no result from any shard"}
        for name in expected
        if name not in swept
    ]
    print(markdown(results))
    return int(not results or failed(results))


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Format copies of real projects three times without a cache and report what changes after the first run"
    )
    sub = parser.add_subparsers(dest="command", required=True)
    run = sub.add_parser("run", help="format one shard of the projects")
    run.add_argument("--rasp", default=os.environ.get("RASP_BIN", "rasp"))
    run.add_argument("--manifest", action="append", default=[])
    run.add_argument("--dir", action="append", help="a local folder instead of a clone")
    run.add_argument("--only", action="append")
    run.add_argument("--only-file", help="a toml file that lists project names")
    run.add_argument("--shard", default="1/1")
    run.add_argument("--out", required=True)
    run.set_defaults(handler=cmd_run)
    report = sub.add_parser("report", help="sum up the results of every shard")
    report.add_argument("--results", required=True)
    report.add_argument("--expect", action="append")
    report.add_argument("--expect-file")
    report.set_defaults(handler=cmd_report)
    args = parser.parse_args(argv)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="replace")
    if args.command == "run" and not args.manifest:
        args.manifest = [
            EVAL / name for name in ("repos.toml", "gate.toml", "twice.toml")
        ]
    return args.handler(args)


if __name__ == "__main__":
    sys.exit(main())
