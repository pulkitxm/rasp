import collections
import json
import statistics
from pathlib import Path

SITE_DATA = (
    Path(__file__).resolve().parent.parent / "site" / "src" / "data" / "wide.json"
)
SCOPES = ("repo", "package", "file")
MEASURED = ("ok", "partial")
COVERED = 0.98
FEWEST_FILES = 10
SHARED = (
    "runner",
    "rasp",
    "rasp_commit",
    "runs",
    "limit_s",
    "target_s",
    "max_files",
    "tools",
)


def dump(result):
    head = "".join(
        f" {json.dumps(key)}: {json.dumps(value)},\n"
        for key, value in result.items()
        if key != "groups"
    )
    groups = ",\n  ".join(json.dumps(group) for group in result["groups"])
    return f'{{\n{head} "groups": [\n  {groups}\n ]\n}}\n'


def quartiles(values):
    if len(values) == 1:
        return [values[0]] * 3
    return statistics.quantiles(values, n=4, method="inclusive")


def spread(values):
    low, middle, high = quartiles(values)
    return (high - low) / middle


def rounded(value):
    return None if value is None else float(f"{value:.4g}")


def middle(values):
    return rounded(statistics.median(values)) if values else None


def find(group, tool, *caches):
    for cache in caches:
        for variant in group["variants"]:
            if variant["tool"] == tool and variant["cache"] == cache:
                return variant
    return None


def pairs(group):
    names = dict.fromkeys(v["tool"] for v in group["variants"] if v["tool"] != "rasp")
    has_cache = find(group, "rasp", "warm") is not None
    for tool in names:
        if not has_cache:
            yield tool, "none", find(group, "rasp", "none"), find(group, tool, "none")
            continue
        yield (
            tool,
            "cold",
            find(group, "rasp", "cold"),
            find(group, tool, "cold", "none"),
        )
        yield (
            tool,
            "warm",
            find(group, "rasp", "warm"),
            find(group, tool, "warm", "none"),
        )


def same_findings(ours, theirs):
    counts = sorted(variant.get("findings", 0) for variant in (ours, theirs))
    return counts[0] >= counts[1] * COVERED


def covers(group, rasp):
    if not group["case"].startswith(("fmt-", "lint-")):
        return True
    return (rasp.get("handled") or 0) >= group["files"] * COVERED


def verdict(rasp, tool):
    ours, theirs = quartiles(rasp), quartiles(tool)
    if ours[2] < theirs[0]:
        return "faster"
    return "slower" if ours[0] > theirs[2] else "same"


def compare(repos):
    rows = {}
    broken_lists = collections.Counter(
        case for repo in repos for case in repo.get("list_errors", {})
    )
    for repo in repos:
        for group in repo["groups"]:
            for tool, cache, ours, theirs in pairs(group):
                row = rows.setdefault(
                    (group["scope"], group["case"], tool, cache),
                    collections.defaultdict(list),
                )
                row["tool_cache"].append(theirs["cache"])
                if theirs["status"] not in MEASURED:
                    row[f"tool {theirs['status']}"].append(repo["name"])
                elif ours["status"] not in MEASURED:
                    row[f"rasp {ours['status']}"].append(repo["name"])
                elif not covers(group, ours):
                    row["rasp skipped files"].append(repo["name"])
                elif not same_findings(ours, theirs):
                    row["rasp found other typos"].append(repo["name"])
                elif (group["files"] or 0) < min(group["listed"] or 0, FEWEST_FILES):
                    row["rasp or the tool too slow for ten files"].append(repo["name"])
                else:
                    a, b = ours["runs_ms"], theirs["runs_ms"]
                    row["speedup"].append(statistics.median(b) / statistics.median(a))
                    row["rasp_ms"].append(statistics.median(a))
                    row["tool_ms"].append(statistics.median(b))
                    row["rasp_spread"].append(spread(a))
                    row["tool_spread"].append(spread(b))
                    row["files"].append(group["files"] or 0)
                    row["listed"].append(group["listed"] or 0)
                    row["runs"].append(min(len(a), len(b)))
                    row[verdict(a, b)].append(repo["name"])
    made = []
    for (scope, case, tool, cache), row in rows.items():
        speedups = row["speedup"]
        left_out = {
            reason: len(names)
            for reason, names in sorted(row.items())
            if reason.startswith(("tool ", "rasp "))
        }
        if scope == "repo" and broken_lists[case]:
            left_out["file list failed"] = broken_lists[case]
        low, mid, high = quartiles(speedups) if speedups else [None] * 3
        made.append(
            {
                "scope": scope,
                "case": case,
                "tool": tool,
                "cache": cache,
                "tool_cache": row["tool_cache"][0],
                "repos": len(speedups),
                "runs": min(row["runs"], default=0),
                "files": middle(row["files"]),
                "listed": middle(row["listed"]),
                "rasp_ms": middle(row["rasp_ms"]),
                "tool_ms": middle(row["tool_ms"]),
                "rasp_spread": middle(row["rasp_spread"]),
                "tool_spread": middle(row["tool_spread"]),
                "speedup": rounded(mid),
                "speedup_q1": rounded(low),
                "speedup_q3": rounded(high),
                "faster": len(row["faster"]),
                "same": len(row["same"]),
                "slower": len(row["slower"]),
                "left_out": left_out,
            }
        )
    order = {scope: index for index, scope in enumerate(SCOPES)}
    return sorted(
        made, key=lambda r: (order[r["scope"]], r["case"], r["tool"], r["cache"])
    )


def alone(repos):
    rows = {}
    for repo in repos:
        for group in repo["groups"]:
            for variant in group["variants"]:
                if (
                    variant["tool"] != "rasp"
                    or group["scope"] != "repo"
                    or group["files"]
                ):
                    continue
                for language in ("", repo["language"]):
                    row = rows.setdefault(
                        (group["case"], variant["cache"], language),
                        collections.defaultdict(list),
                    )
                    if variant["status"] in MEASURED:
                        row["ms"].append(statistics.median(variant["runs_ms"]))
                        row["spread"].append(spread(variant["runs_ms"]))
                        if variant["status"] == "partial":
                            row["partial"].append(repo["name"])
                    else:
                        row[variant["status"]].append(repo["name"])
    made = []
    for (case, cache, language), row in sorted(rows.items()):
        low, mid, high = quartiles(row["ms"]) if row["ms"] else [None] * 3
        made.append(
            {
                "case": case,
                "cache": cache,
                "language": language or None,
                "repos": len(row["ms"]),
                "ms": rounded(mid),
                "ms_q1": rounded(low),
                "ms_q3": rounded(high),
                "ms_max": rounded(max(row["ms"], default=None)),
                "spread": middle(row["spread"]),
                "incomplete": len(row["partial"]),
                "failed": len(row["failed"]) + len(row["unstable"]),
                "over_limit": len(row["over limit"]),
            }
        )
    return made


def progress(group, seconds):
    shown = [
        f"{v['tool']} {v['cache']} "
        + (ms(statistics.median(v["runs_ms"])) if "runs_ms" in v else v["status"])
        for v in group["variants"]
    ]
    return f"  {seconds:5.1f}s {group['scope']} {group['case']} {group['files'] or ''}: {', '.join(shown)}"


def one(values, what, runner):
    other = next((value for value in values if value != values[0]), None)
    if other is not None:
        raise SystemExit(
            f"{runner} mixes results with different {what}: {values[0]} and {other}"
        )
    return values[0]


def summarize(results, planned):
    runners, measured = [], collections.defaultdict(set)
    wanted = {system: list(names) for system, names in planned.items()}
    for folder in sorted(path for path in results.iterdir() if path.is_dir()):
        read = [json.loads(path.read_text()) for path in sorted(folder.glob("*.json"))]
        repos = [repo for repo in read if "error" not in repo]
        system = folder.name.split("-")[0]
        names = wanted.setdefault(system, [])
        names += [
            repo["name"]
            for repo in read
            if "error" in repo and repo["name"] not in names
        ]
        if not repos:
            continue
        measured[system] |= {repo["name"] for repo in repos}
        machines = [repo["machine"] for repo in repos]
        shared = {
            key: one([m[key] for m in machines], key, folder.name) for key in SHARED
        }
        numbers = [
            variant["runs_ms"]
            for repo in repos
            for group in repo["groups"]
            for variant in group["variants"]
            if "runs_ms" in variant
        ]
        runners.append(
            {
                **shared,
                "cpus": dict(
                    collections.Counter(m["cpu"] for m in machines).most_common()
                ),
                "cores": sorted({m["cores"] for m in machines}),
                "dates": [
                    min(m["date"] for m in machines),
                    max(m["date"] for m in machines),
                ],
                "medians": len(numbers),
                "timed_runs": sum(len(runs) for runs in numbers),
                "changed_files": sum(
                    1
                    for repo in repos
                    for group in repo["groups"]
                    if group.get("changed")
                ),
                "comparisons": compare(repos),
                "alone": alone(repos),
                "repos": [
                    {key: repo[key] for key in ("name", "language", "url", "commit")}
                    for repo in repos
                ],
            }
        )
    missing = {
        system: [name for name in names if name not in measured[system]]
        for system, names in wanted.items()
    }
    return {"runners": runners, "missing": missing}


def ms(value):
    if value is None:
        return "n/a"
    if value < 10:
        return f"{value:.1f} ms"
    return f"{value:.0f} ms" if value < 1000 else f"{value / 1000:.2f} s"


def times(value):
    return "n/a" if value is None else f"{value:.2f}x"


def percent(value):
    return "n/a" if value is None else f"{value * 100:.0f}%"


def used(row):
    if not row["listed"]:
        return "own walk"
    return f"{row['files']:.0f} of {row['listed']:.0f}"


def markdown(summary):
    lines = [
        f"Not measured on {system}: {len(names)} repos, {', '.join(names)}.\n"
        for system, names in summary["missing"].items()
        if names
    ]
    for runner in summary["runners"]:
        lines += [
            f"## {runner['runner']}",
            "",
            f"{len(runner['repos'])} repos, {runner['rasp']} at {runner['rasp_commit']}, {runner['timed_runs']:,} timed runs behind {runner['medians']:,} medians.",
            "",
            "| Scope | Case | Tool | Cache | Cache of the tool | Repos | Files used of listed | rasp | Tool time | Speedup | Quartiles | Faster / same / slower | Run spread rasp / tool | Left out |",
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        ]
        for row in runner["comparisons"]:
            left = ", ".join(f"{count} {why}" for why, count in row["left_out"].items())
            lines.append(
                f"| {row['scope']} | {row['case']} | {row['tool']} | {row['cache']} | {row['tool_cache']} | {row['repos']} | {used(row)} | {ms(row['rasp_ms'])} | {ms(row['tool_ms'])} | {times(row['speedup'])} | {times(row['speedup_q1'])} to {times(row['speedup_q3'])} | {row['faster']} / {row['same']} / {row['slower']} | {percent(row['rasp_spread'])} / {percent(row['tool_spread'])} | {left or 'none'} |"
            )
        lines += [
            "",
            "| Whole repository | Cache | Language | Repos | Median | Quartiles | Slowest | Run spread | Incomplete | Failed | Over limit |",
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        ]
        for row in runner["alone"]:
            lines.append(
                f"| rasp {row['case']} | {row['cache']} | {row['language'] or 'all'} | {row['repos']} | {ms(row['ms'])} | {ms(row['ms_q1'])} to {ms(row['ms_q3'])} | {ms(row['ms_max'])} | {percent(row['spread'])} | {row['incomplete']} | {row['failed']} | {row['over_limit']} |"
            )
        lines.append("")
    return "\n".join(lines)


def cmd_report(args, planned):
    summary = summarize(Path(args.results), planned)
    if not summary["runners"]:
        raise SystemExit(f"no results in {args.results}")
    target = Path(args.summary) if args.summary else SITE_DATA
    target.write_text(json.dumps(summary, indent=1) + "\n")
    if args.markdown:
        Path(args.markdown).write_text(markdown(summary))
