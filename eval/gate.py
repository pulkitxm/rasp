import argparse
import collections
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import online
import run
import shards
import sweep

GATE = Path(__file__).with_name("gate.toml")
KNOWN = {"repos.toml": "wide.toml"}
COMPARED = {
    "check": ["check", "--format", "json"],
    "lint": ["lint", "--output-format", "json"],
    "spell": ["spell", "--format", "json"],
}
EXAMPLES = 5
UNREADABLE = "no readable report"
NO_BASELINE = "no readable report of the last release"
WHY = ("issue", "reason")
STARTS = 0.8
AGAIN = " (second run)"
UNFINISHED = {
    "gate error",
    "no result",
    "download failed",
    "repo budget",
    "timeout",
    "memory limit",
    "panic",
}


def listing(path):
    return path.with_name(KNOWN.get(path.name, path.name))


def load(path=GATE):
    data = tomllib.loads(path.read_text())
    known = listing(path)
    table = data if known == path else tomllib.loads(known.read_text())
    entries = table.get("known", [])
    for entry in entries:
        if not any(key in entry for key in WHY):
            raise ValueError(f"a known entry has no issue and no reason: {entry}")
    return data["repo"], entries


def shard(repos, index, count):
    if not 1 <= index <= count:
        raise SystemExit(f"there is no shard {index} of {count}")
    return shards.pack(repos, count)[0][index - 1]


def findings(report):
    rows = report.get("diagnostics") if isinstance(report, dict) else None
    if not isinstance(rows, list):
        return None
    return collections.Counter(
        (row.get("rule"), row.get("path"), row.get("line")) for row in rows
    )


def lost_findings(before, after, folders=()):
    by_rule = {}
    for (rule, path, line), count in sorted((before - after).items(), key=str):
        parents = (path or "").split("/")[:-1]
        folder = next((name for name in parents if name in folders), None)
        entry = by_rule.setdefault((rule, folder), {"count": 0, "examples": []})
        entry["count"] += count
        if len(entry["examples"]) < EXAMPLES:
            entry["examples"].append(f"{path}:{line}")
    return by_rule


def collect(path, rasp):
    with tempfile.TemporaryDirectory(prefix="rasp-gate-cache-") as cache:
        env = {**os.environ, "NO_COLOR": "1", "RASP_CACHE_DIR": cache}
        env.pop("GITHUB_ACTIONS", None)
        env.pop("GITHUB_STEP_SUMMARY", None)
        found = {}
        for command, args in COMPARED.items():
            limit = sweep.TIMEOUT_S
            result = sweep.execute([rasp, *args], path, env, False, limit)
            if result["timed_out"] or result["memory_killed"]:
                found[command] = None
                continue
            found[command] = findings(sweep.parse_json(result["stdout"]))
        return found


def compare(path, baseline, candidate, folders=()):
    before, after = collect(path, baseline), collect(path, candidate)
    failures = []
    for command in COMPARED:
        if before[command] is None:
            failures.append(
                {"class": "gate error", "command": command, "detail": NO_BASELINE}
            )
        if after[command] is None:
            failures.append(
                {
                    "class": "lost finding",
                    "command": command,
                    "detail": UNREADABLE,
                }
            )
        if before[command] is None or after[command] is None:
            continue
        lost_rows = lost_findings(before[command], after[command], folders)
        for (rule, folder), lost in lost_rows.items():
            failures.append(
                {
                    **({"folder": folder} if folder else {}),
                    "class": "lost finding",
                    "command": command,
                    "rule": rule,
                    "count": lost["count"],
                    "detail": f"{lost['count']} lost: {', '.join(lost['examples'])}",
                }
            )
    return failures


def matches(known, name, failure, message, tool):
    command = failure.get("command", "")
    return (
        known.get("repo", name) == name
        and name in known.get("repos", [name])
        and known["class"] == failure["class"]
        and (
            failure["folder"] in known.get("folders", [])
            if "folder" in failure
            else "folders" not in known and known.get("rule") == failure.get("rule")
        )
        and known.get("command") in (command, command.removesuffix(AGAIN))
        and known.get("message", "") in message
        and ("tools" not in known or tool in known["tools"])
        and failure.get("count", 0) <= known.get("count", math.inf)
        and (
            "files" not in known or any(names(file, message) for file in known["files"])
        )
    )


def names(file, message):
    pattern = "[^:]*".join(map(re.escape, file.split("*")))
    return re.search(f" {pattern}: ", f" {message}") is not None


def parts(known, name, failure):
    groups = {}
    messages = failure.get("messages") or [failure.get("detail", "")]
    tools = failure.get("tools") or [None] * len(messages)
    for message, tool in zip(messages, tools, strict=True):
        index = next(
            (
                index
                for index, entry in enumerate(known)
                if matches(entry, name, failure, message, tool)
            ),
            None,
        )
        groups.setdefault(index, []).append((message, tool))
    if len(groups) == 1:
        return [(index, failure) for index in groups]
    split = []
    for index, found in groups.items():
        messages, tools = map(list, zip(*found, strict=True))
        part = {"messages": messages, "tools": tools, "detail": "; ".join(messages)}
        split.append((index, {**failure, **part}))
    return split


def exceeded(known, name, failure):
    return [
        (index, entry["count"])
        for index, entry in enumerate(known)
        if entry.get("count", math.inf) < failure.get("count", 0)
        and matches({**entry, "count": math.inf}, name, failure, "", None)
    ]


def read_again(entry, failures):
    messages = [message for row in failures for message in row.get("messages", [])]
    return [
        file
        for file in entry.get("files", [])
        if not any(names(file, message) for message in messages)
    ]


def unneeded(entry, rows, planned, stopped, ever_stopped):
    whole = concerns(entry, planned, stopped, ever_stopped)
    if not rows and whole:
        return [entry]
    used = {row["repo"] for row in rows}
    idle = {
        "repos": [
            name
            for name in entry.get("repos", [])
            if name not in used
            and concerns({**entry, "repos": [name]}, planned, stopped, ever_stopped)
        ]
    }
    if rows and whole:
        folders = {row.get("folder") for row in rows}
        tools = {tool for row in rows for tool in row.get("tools") or []}
        idle |= {
            "folders": [
                name for name in entry.get("folders", []) if name not in folders
            ],
            "tools": [name for name in entry.get("tools", []) if name not in tools],
            "files": read_again(entry, rows),
        }
    return [{**entry, key: names, "only": key} for key, names in idle.items() if names]


def judge(results, known, planned):
    swept = {result["name"]: result["failures"] for result in results}
    new, expected, used, most = [], [], {}, collections.Counter()
    passed = set()
    for name in planned:
        failures = swept.get(
            name, [{"class": "no result", "command": "gate", "detail": "did not run"}]
        )
        split = [part for failure in failures for part in parts(known, name, failure)]
        for index, failure in split:
            row = {"repo": name, **failure}
            if index is not None:
                used.setdefault(index, []).append(row)
                most[index] = max(most[index], failure.get("count", 0))
            if index is None:
                over = exceeded(known, name, failure)
                passed |= {at for at, _ in over}
                allowed = "".join(f" ({count} are known)" for _, count in over)
                new.append({**row, "detail": f"{row.get('detail', '')}{allowed}"})
            else:
                entry = known[index]
                expected.append(
                    {**row, **{key: entry[key] for key in WHY if key in entry}}
                )
    stopped = unfinished(new), unfinished([*new, *expected])
    return {
        "repos": len(planned),
        "new": new,
        "known": expected,
        "gone": [
            idle
            for index, entry in enumerate(known)
            if index not in passed
            for idle in unneeded(entry, used.get(index, []), planned, *stopped)
        ],
        "fewer": [
            {**entry, "found": most[index]}
            for index, entry in enumerate(known)
            if index in used
            and most[index] < entry.get("count", 0)
            and concerns(entry, planned, *stopped)
        ],
    }


def unfinished(rows):
    return {
        (row["repo"], row["command"].removesuffix(AGAIN))
        for row in rows
        if row["class"] in UNFINISHED
        or row["class"].startswith("signal ")
        or row.get("detail") == UNREADABLE
    }


def concerns(entry, planned, stopped, ever_stopped):
    commands = ("gate", "sweep", entry["command"].removesuffix(AGAIN))
    repos = entry.get("repos", [entry.get("repo")])
    if repos == [None]:
        return not any(command in commands for _, command in stopped)
    swept = set(repos) & set(planned)
    missing = {name for name, command in ever_stopped if command in commands}
    return bool(swept) and not swept & missing


def place(entry):
    return ", ".join(entry.get("repos", [entry.get("repo", "every repo")]))


def why(entry):
    return f"#{entry['issue']}" if "issue" in entry else entry["reason"]


def listed(entry):
    only = entry.get("only", "files")
    return "".join(f"\n  - {name}" for name in entry.get(only, []) if only != "repos")


def about(entry):
    limits = [
        entry.get("rule"),
        *(entry.get(key) and ", ".join(entry[key]) for key in ("tools", "folders")),
        entry.get("message") and f'"{entry["message"]}"',
    ]
    return "".join(f", {cell(limit)}" for limit in limits if limit)


def cell(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def markdown(verdict):
    counts = f"{len(verdict['new'])} new failures, {len(verdict['known'])} known"
    lines = [f"{verdict['repos']} repos: {counts}."]
    if verdict["new"]:
        lines += [
            "",
            "| Repo | Failure | Command | Detail |",
            "| --- | --- | --- | --- |",
        ]
        for row in verdict["new"]:
            detail = " ".join(filter(None, (row.get("rule"), row.get("detail"))))
            lines.append(
                f"| {row['repo']} | {row['class']} | `{row['command']}` | {cell(detail)} |"
            )
    if verdict["known"]:
        lines += ["", "| Known failure | Command | Why |", "| --- | --- | --- |"]
        for row in verdict["known"]:
            lines.append(
                f"| {row['repo']}: {row['class']} | `{row['command']}` | {cell(why(row))} |"
            )
    if verdict["gone"]:
        lines += [
            "",
            "Warning: known failures that this run did not need, to remove from the list:",
        ]
        for entry in verdict["gone"]:
            lines.append(
                f"- {place(entry)}: {entry['class']} in `{entry['command']}`{about(entry)}, {why(entry)}{listed(entry)}"
            )
    if verdict["fewer"]:
        lines += [
            "",
            "Warning: known failures with fewer findings now, to lower their count:",
        ]
        for entry in verdict["fewer"]:
            lines.append(
                f"- {place(entry)}: {entry.get('rule', entry['class'])} in `{entry['command']}`, {entry['found']} instead of {entry['count']}"
            )
    return "\n".join(lines) + "\n"


def detail(result, failure):
    command = result["stability"]["commands"].get(failure["command"], {})
    if failure["class"] == "non-idempotent":
        return ", ".join(result["stability"]["idempotence"]["second_run_rewrote"][:5])
    if failure["class"] == "nondeterministic":
        return " ".join(command.get("difference", []))[:300]
    if failure["class"] == "tool failure":
        return "; ".join(
            f"{entry['tool']}: {entry['message']}"
            for entry in command["tool_failures"][:2]
        )[:300]
    if failure["class"] == "orphan":
        return ", ".join(command["orphans"][:3])
    if failure["class"] in ("exit 1", "error exit") and command.get("reasons"):
        return "; ".join(command["reasons"])[:300]
    if failure["class"] in ("high memory", "memory limit") and "heaviest" in command:
        return "{mb} MB in {command}".format(**command["heaviest"])[:300]
    return command.get("stderr_tail", "")[-300:]


def messages(result, failure):
    command = result["stability"]["commands"].get(failure["command"], {})
    if failure["class"] in ("exit 1", "error exit"):
        reasons = command.get("reasons")
        return {"messages": reasons} if reasons else {}
    if failure["class"] != "tool failure":
        return {}
    failed = command["tool_failures"]
    return {
        "messages": [entry["message"] for entry in failed],
        "tools": [entry["tool"] for entry in failed],
    }


def unreached(notes):
    lost = [note for note in notes if online.UNREACHED.search(note)]
    if not lost:
        return []
    return [
        {
            "class": "download failed",
            "command": "gate",
            "detail": "; ".join(lost)[:300],
            "messages": lost,
        }
    ]


def check(repo, baseline, folders=(), downloads=False):
    path = run.clone(repo)
    notes = []
    try:
        if downloads:
            notes = online.prepare(path)
            for note in notes:
                print(f"{repo['name']}: {note}", flush=True)
        result = sweep.sweep_repo(repo["name"], path, {"commit": repo["commit"]})
        failures = [
            {**failure, "detail": detail(result, failure), **messages(result, failure)}
            for failure in result["failures"]
        ]
        compared = compare(path, baseline, run.rasp_binary(), folders)
        return unreached(notes) + failures + compared
    finally:
        shutil.rmtree(path, ignore_errors=True)
        if downloads:
            online.clean(path)


def cmd_run(args):
    repos, known = load(Path(args.manifest))
    folders = {name for entry in known for name in entry.get("folders", [])}
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    index, count = (int(part) for part in args.shard.split("/"))
    began = time.monotonic()
    for repo in shard(repos, index, count):
        if args.only and repo["name"] not in args.only:
            continue
        try:
            if time.monotonic() - began > args.minutes * 60 * STARTS:
                raise ValueError("the time ran out, so this repo was not checked")
            failures = check(repo, args.baseline, folders, args.online)
        except (OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
            failures = [
                {
                    "class": "gate error",
                    "command": "gate",
                    "detail": f"{type(error).__name__}: {error}"[:300],
                }
            ]
        (out / f"{run.slug(repo['name'])}.json").write_text(
            json.dumps({"name": repo["name"], "failures": failures}, indent=1) + "\n"
        )
        broken = any(failure["class"] == "gate error" for failure in failures)
        outcome = "gate error" if broken else f"{len(failures)} failures"
        print(f"{repo['name']}: {outcome}", flush=True)


def cmd_report(args):
    repos, known = load(Path(args.manifest))
    verdict = judge(
        sweep.load_results(args.results), known, [repo["name"] for repo in repos]
    )
    print(markdown(verdict))
    outdated = len(verdict["gone"]) + len(verdict["fewer"])
    if outdated and "GITHUB_ACTIONS" in os.environ:
        name = listing(Path(args.manifest)).name
        print(
            f"::warning title=Outdated known failures::This run did not need {outdated}"
            f" entries of eval/{name} as they are. The report names them.",
            file=sys.stderr,
        )
    return 1 if verdict["new"] else 0


def main():
    parser = argparse.ArgumentParser(
        description="Check a rasp build on the pinned repos in eval/gate.toml and compare it with the last release"
    )
    parser.add_argument(
        "--manifest",
        default=str(GATE),
        help="the repos to check, eval/gate.toml by default",
    )
    sub = parser.add_subparsers(dest="command", required=True)
    each = sub.add_parser("run", help="check one shard of the repos with RASP_BIN")
    each.add_argument("--baseline", required=True, help="the last release's binary")
    each.add_argument("--shard", default="1/1", help="which part to run, such as 2/4")
    each.add_argument(
        "--minutes",
        type=float,
        default=float("inf"),
        help="how long the shard may run; no repo is started after 80%% of it",
    )
    each.add_argument("--only", nargs="+", help="run only these repos of the shard")
    each.add_argument(
        "--online",
        action="store_true",
        help="download each repo's Go modules, crates and RuboCop plugins first",
    )
    each.add_argument("--out", required=True)
    report = sub.add_parser(
        "report", help="exit 1 on a failure that is not in the known list"
    )
    report.add_argument("--results", required=True)
    args = parser.parse_args()
    return {"run": cmd_run, "report": cmd_report}[args.command](args)


if __name__ == "__main__":
    sys.exit(main())
