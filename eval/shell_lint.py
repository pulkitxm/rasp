#!/usr/bin/env python3
import argparse
import collections
import concurrent.futures
import functools
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import tarfile
import time
import tomllib
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
CORPUS = HERE / "shell_lint.toml"
EXTENSION = re.compile(r"\.(?:sh|bash|ksh|dash|ash|bats)$")
SHEBANG = re.compile(
    rb"^#![ \t]*\S*/(?:env[ \t]+(?:-\S+[ \t]+)*)?(?:busybox[ \t]+)?(?:sh|bash|dash|ash|ksh|ksh93|mksh|oksh)\b"
)
MAX_BYTES = 200_000
MAX_BYTES_ALONE = 2_000_000
OPTIONAL = {
    2002,
    2230,
    2236,
    2237,
    2243,
    2244,
    2248,
    2249,
    2250,
    2292,
    2310,
    2311,
    2312,
    2335,
    2338,
}
EXAMPLES = 40


def corpus():
    return tomllib.loads(CORPUS.read_text())["repo"]


def members(repo):
    url = f"https://codeload.github.com/{repo['name']}/tar.gz/{repo['commit']}"
    with urllib.request.urlopen(url, timeout=120) as answer:
        with tarfile.open(fileobj=answer, mode="r|gz") as archive:
            for member in archive:
                name = member.name.partition("/")[2]
                if not member.isfile() or not 0 < member.size <= MAX_BYTES_ALONE:
                    continue
                if not EXTENSION.search(name) and "." in name.rpartition("/")[2]:
                    continue
                text = archive.extractfile(member).read()
                if EXTENSION.search(name) or SHEBANG.match(text):
                    yield name, text


def fetch_repo(limit, repo):
    for attempt in range(5):
        try:
            found = dict(members(repo))
            break
        except (OSError, EOFError, tarfile.TarError) as error:
            print(f"{repo['name']}: {error}", flush=True)
            time.sleep(5 * (attempt + 1))
    else:
        raise SystemExit(f"cannot download {repo['name']}")
    order = sorted(found, key=lambda name: hashlib.sha256(name.encode()).digest())
    compared = [name for name in order if len(found[name]) <= MAX_BYTES][:limit]
    alone = [name for name in order if len(found[name]) > MAX_BYTES]
    return repo, {name: found[name] for name in compared + alone}


def fetch(args):
    files = args.work / "files"
    shutil.rmtree(files, ignore_errors=True)
    seen = set()
    listed = []
    chosen = [repo for repo in corpus() if args.repo in (None, repo["name"])]
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        for repo, found in pool.map(functools.partial(fetch_repo, args.limit), chosen):
            folder = repo["name"].replace("/", "__")
            fresh = 0
            for name, text in sorted(found.items()):
                digest = hashlib.sha256(text).digest()
                if digest in seen or b"\0" in text:
                    continue
                seen.add(digest)
                path = files / folder / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(text)
                listed.append(f"{folder}/{name}")
                fresh += 1
            print(f"{repo['name']}: {fresh}", flush=True)
    (args.work / "list.txt").write_text("".join(f"{name}\n" for name in listed))
    print(f"{len(listed)} files")


def read_list(args):
    return (args.work / "list.txt").read_text().splitlines()


def official_file(program, files, name):
    folder, _, path = name.partition("/")
    if (files / name).stat().st_size > MAX_BYTES:
        return name, None
    kept = []
    for options in ([], ["--enable=all"]):
        command = [program, "-x", "--norc", *options, "--format=json1", "--", path]
        try:
            run = subprocess.run(
                command, cwd=files / folder, capture_output=True, timeout=120
            )
            comments = json.loads(run.stdout)["comments"]
        except (subprocess.TimeoutExpired, ValueError):
            return name, None
        for comment in comments:
            optional = comment["code"] in OPTIONAL
            if comment["file"] == path and optional == bool(options):
                kept.append(comment)
    return name, kept


def official(args):
    program = str(pathlib.Path(args.shellcheck).resolve())
    files = args.work / "files"
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        check = functools.partial(official_file, program, files)
        answers = dict(pool.map(check, read_list(args)))
    failed = sorted(name for name, found in answers.items() if found is None)
    print(
        f"{len(answers) - len(failed)} files checked, {len(failed)} without an answer"
    )
    for name in failed:
        print(f"  {name}")
    (args.work / "official.json").write_text(json.dumps(answers))
    rows, _ = count(answers, dict.fromkeys(answers, []))
    publish(table(rows) + "\n")


def built_in(args):
    names = read_list(args)
    run = subprocess.run(
        [
            str(pathlib.Path(args.program).resolve()),
            str(args.work / "files"),
            str(args.jobs),
        ],
        input="".join(f"{name}\n" for name in names),
        text=True,
        stdout=subprocess.PIPE,
        check=True,
    )
    answers = [json.loads(line) for line in run.stdout.splitlines()]
    stopped = sorted(answer["file"] for answer in answers if not answer.get("flow"))
    return {answer["file"]: answer.get("comments") for answer in answers}, stopped


def place(comment):
    return comment["code"], comment["line"], comment["column"]


def details(comment):
    fix = comment.get("fix") or {"replacements": []}
    return {
        "end": (comment["endLine"], comment["endColumn"]),
        "level": comment["level"],
        "fix": sorted(
            (
                part["line"],
                part["column"],
                part["endLine"],
                part["endColumn"],
                part["replacement"],
            )
            for part in fix["replacements"]
        ),
    }


def count(there, here):
    rows = collections.defaultdict(collections.Counter)
    examples = collections.defaultdict(lambda: collections.defaultdict(list))

    def note(kind, code, name, comment):
        rows[code][kind] += 1
        known = examples[code][kind]
        if len(known) < EXAMPLES:
            known.append(f"{name}:{comment['line']}:{comment['column']}")

    for name, expected in there.items():
        if expected is None or here.get(name) is None:
            continue
        left = collections.defaultdict(list)
        for comment in here[name]:
            left[place(comment)].append(comment)
        for comment in expected:
            code = comment["code"]
            rows[code]["there"] += 1
            same = left[place(comment)]
            if not same:
                note("only there", code, name, comment)
                continue
            other = same.pop(0)
            rows[code]["both"] += 1
            one, two = details(comment), details(other)
            for part in ("end", "level", "fix"):
                if one[part] != two[part]:
                    note(f"other {part}", code, name, comment)
        for comments in left.values():
            for comment in comments:
                note("only here", comment["code"], name, comment)
    return rows, examples


def table(rows):
    parts = (
        "there",
        "both",
        "only there",
        "only here",
        "other end",
        "other level",
        "other fix",
    )
    lines = [
        "| code | " + " | ".join(parts) + " | share of all |",
        "| --- " * (len(parts) + 2) + "|",
    ]
    whole = sum(row["there"] for code, row in rows.items() if code not in OPTIONAL) or 1
    so_far = 0
    for code, row in sorted(
        rows.items(), key=lambda item: (-item[1]["there"], item[0])
    ):
        optional = code in OPTIONAL
        so_far += 0 if optional else row["there"]
        share = "optional" if optional else f"{100 * so_far / whole:.2f}%"
        cells = " | ".join(str(row[part]) for part in parts)
        lines.append(f"| SC{code} | {cells} | {share} |")
    return "\n".join(lines)


def publish(text):
    print(text)
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as out:
            out.write(f"{text}\n")


def compare(args):
    there = json.loads((args.work / "official.json").read_text())
    here, stopped = built_in(args)
    (args.work / "here.json").write_text(json.dumps(here))
    missing = sorted(name for name in there if here.get(name) is None)
    if args.codes:
        wanted = {int(code.removeprefix("SC")) for code in args.codes.split(",")}
        for answers in (there, here):
            for name, comments in answers.items():
                if comments is not None:
                    answers[name] = [c for c in comments if c["code"] in wanted]
    rows, examples = count(there, here)
    whole = collections.Counter()
    for code, row in rows.items():
        if code not in OPTIONAL:
            whole.update(row)
    lines = [
        f"{len(there)} files, {len(missing)} without an answer from the built-in checks",
        f"{len(stopped)} of {len(here)} files not followed to their end",
        *stopped,
        "",
        "all checks that are on by default: "
        + ", ".join(f"{key} {value}" for key, value in sorted(whole.items())),
        "",
        table(rows),
    ]
    summary = "\n".join(lines) + "\n"
    publish(summary)
    if args.examples:
        for code in sorted(examples):
            for kind, places in examples[code].items():
                print(f"SC{code} {kind}")
                for text in places[: args.examples]:
                    print(f"  {text}")
    report = {
        "files": len(there),
        "missing": missing,
        "stopped": stopped,
        "rows": {str(code): row for code, row in sorted(rows.items())},
        "examples": {str(code): kinds for code, kinds in sorted(examples.items())},
    }
    (args.work / "report.json").write_text(json.dumps(report, indent=1))
    met, added = (
        100 * whole[part] / max(whole["there"], 1) for part in ("both", "only here")
    )
    print(f"{met:.2f}% of the findings are met, {added:.2f}% are added")
    if args.all_followed and stopped:
        raise SystemExit("every file must be followed to its end")
    if met < args.least_met or added >= args.most_added:
        raise SystemExit(
            f"at least {args.least_met}% must be met and less than {args.most_added}% added"
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=pathlib.Path)
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    steps = parser.add_subparsers(required=True)
    step = steps.add_parser("fetch")
    step.add_argument("--repo")
    step.add_argument("--limit", type=int, default=150)
    step.set_defaults(run=fetch)
    step = steps.add_parser("official")
    step.add_argument("--shellcheck", default="shellcheck")
    step.set_defaults(run=official)
    step = steps.add_parser("compare")
    step.add_argument("program")
    step.add_argument("--codes")
    step.add_argument("--examples", type=int, default=0)
    step.add_argument("--all-followed", action="store_true")
    step.add_argument("--least-met", type=float, default=0)
    step.add_argument("--most-added", type=float, default=float("inf"))
    step.set_defaults(run=compare)
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    args.run(args)


if __name__ == "__main__":
    main()
