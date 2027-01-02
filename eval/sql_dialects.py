import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

TIMEOUT_S = 300
FILES_AT_ONCE = 500
ANSI = '[sql]\ndialect = "ansi"\n'
SIGNS = """
*.sql .sqruff .sqlfluff .sqruffignore .sqlfluffignore setup.cfg tox.ini pep8.ini
pyproject.toml *.prisma migration_lock.toml drizzle*.config.* _journal.json
snapshot.json dbt_project.yml profiles.yml requirements*.txt Pipfile sqlc.yaml
sqlc.yml sqlc.json flyway.conf flyway.toml liquibase.properties application*.yml
application*.yaml application*.properties pom.xml build.gradle build.gradle.kts
package.json go.mod Cargo.toml Gemfile alembic.ini manage.py settings.py
/**/settings/*.py /**/config/database*.yml* supabase/config.toml *.control
Makefile GNUmakefile
""".split()  # noqa: SIM905
LARGE = re.compile(r"skipped (.+?): \d+ bytes is over the")
LEFT = re.compile(r"^failed (.+?)  (?:the file )?(.*)$", re.MULTILINE)
UNREAD = re.compile(r"sqruff could not lint (.+?): (it .*)$", re.MULTILINE)
CHOSE = re.compile(r"(\w+) for (\d+) files? \(")


def git(folder, *args, **options):
    return subprocess.run(
        ["git", *args],
        cwd=folder,
        check=True,
        capture_output=True,
        timeout=TIMEOUT_S,
        **options,
    ).stdout.decode(errors="surrogateescape")


def checkout(repo, folder):
    git(folder, "init", "-q")
    url = f"https://github.com/{repo['name']}"
    git(folder, "remote", "add", "origin", url)
    git(folder, "config", "remote.origin.promisor", "true")
    git(folder, "config", "remote.origin.partialclonefilter", "blob:none")
    wanted = repo.get("commit", "HEAD")
    git(folder, "fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", wanted)
    names = git(folder, "ls-tree", "-r", "-z", "--name-only", "FETCH_HEAD").split("\0")
    if any(name.lower().endswith(".sql") for name in names):
        git(folder, "sparse-checkout", "set", "--no-cone", *SIGNS)
        git(folder, "-c", "advice.detachedHead=false", "checkout", "-q", "FETCH_HEAD")
    return git(folder, "rev-parse", "FETCH_HEAD").strip()


def sql_files(folder):
    found = []
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder)
        if (
            path.suffix.lower() == ".sql"
            and path.is_file()
            and not path.is_symlink()
            and ".git" not in inside.parts
        ):
            found.append(str(inside))
    return found


def rasp(binary, folder, args, files):
    results = []
    with tempfile.TemporaryDirectory(prefix="rasp-sql-cache-") as cache:
        env = {**os.environ, "NO_COLOR": "1", "RASP_CACHE_DIR": cache}
        env.pop("GITHUB_ACTIONS", None)
        for start in range(0, len(files), FILES_AT_ONCE):
            some = files[start : start + FILES_AT_ONCE]
            results.append(
                subprocess.run(
                    [binary, *args, "--", *some],
                    cwd=folder,
                    env=env,
                    capture_output=True,
                    text=True,
                    errors="replace",
                    timeout=TIMEOUT_S,
                    check=False,
                )
            )
    for result in results:
        if result.returncode not in (0, 1, 2) or "panicked" in result.stderr:
            raise ValueError(f"{args[0]}: {result.returncode} {result.stderr[-300:]}")
    return results


def lint(binary, folder, files):
    findings, unread, chosen, large = {}, {}, collections.Counter(), set()
    for result in rasp(binary, folder, ["lint", "--output-format", "json"], files):
        for row in json.loads(result.stdout)["diagnostics"]:
            if row["rule"].startswith("sqruff/"):
                place = (row["rule"], row["line"], row["column"], row["message"])
                rows = findings.setdefault(row["path"], collections.Counter())
                rows[place] += 1
        unread.update(UNREAD.findall(result.stderr))
        large.update(LARGE.findall(result.stderr))
        for note in re.findall(
            r"rasp chose (.*?)(?:, and tried|; to set)", result.stderr
        ):
            for dialect, count in CHOSE.findall(note):
                chosen[dialect] += int(count)
    large = sorted(large)
    for result in rasp(binary, folder, ["fmt", "--check"], large):
        unread.update(LEFT.findall(result.stdout + result.stderr))
    return findings, unread, chosen, large


def contents(folder, files):
    return {name: (folder / name).read_bytes() for name in files}


def compare(folder, before, after):
    files = sql_files(folder)
    config = folder / "rasp.toml"
    config.write_text("" if before else ANSI)
    old, old_unread, _, _ = lint(before or after, folder, files)
    config.write_text("")
    new, new_unread, chosen, large = lint(after, folder, files)
    read_now = sorted(set(old_unread) - set(new_unread))
    either = [name for name in files if name not in read_now]
    result = {
        "files": len(files),
        "only_formatted": len(large),
        "unread_before": len(old_unread),
        "unread_after": len(new_unread),
        "worse": sorted(set(new_unread) - set(old_unread)),
        "other_findings": [name for name in either if old.get(name) != new.get(name)],
        "chosen": dict(chosen),
        "still": [[name, why] for name, why in sorted(new_unread.items())],
    }
    rasp(after, folder, ["fmt"], read_now)
    once = contents(folder, read_now)
    rasp(after, folder, ["fmt"], read_now)
    twice = contents(folder, read_now)
    result["unstable"] = [name for name in read_now if once[name] != twice[name]]
    _, unread, _, _ = lint(after, folder, read_now)
    result["unread_when_formatted"] = sorted(unread)
    return result


def measure(repo, before, after):
    row = dict(repo)
    if "folder" in repo:
        with tempfile.TemporaryDirectory(prefix="rasp-sql-") as parent:
            folder = Path(parent) / "repo"
            shutil.copytree(repo["folder"], folder, symlinks=True)
            git(folder, "init", "-q")
            return {**row, **compare(folder, before, after)}
    with tempfile.TemporaryDirectory(prefix="rasp-sql-") as parent:
        folder = Path(parent)
        row["commit"] = checkout(repo, folder)
        return {**row, **compare(folder, before, after)}


def attempt(job):
    repo, options = job
    try:
        row = measure(repo, *options)
    except (OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
        output = getattr(error, "stderr", None) or b""
        reason = f"{type(error).__name__}: {error} {output[-200:]}"
        row = {**repo, "error": reason[-600:]}
    print(row["name"], row.get("error") or summary([row]), flush=True)
    return row


def listed(args):
    if args.folders:
        found = sorted(Path(args.folders).iterdir())
        repos = [{"name": path.name, "folder": str(path)} for path in found]
    else:
        repos = tomllib.loads(Path(args.repos).read_text())["repo"]
    index, count = (int(part) for part in args.shard.split("/"))
    return repos[index - 1 :: count]


def cmd_run(args):
    options = (args.before, args.rasp)
    with ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(attempt, [(repo, options) for repo in listed(args)]))
    Path(args.out).write_text(json.dumps(rows, indent=1) + "\n")


def summary(rows):
    total = collections.Counter()
    chosen = collections.Counter()
    for row in rows:
        total.update({"files": row["files"]})
        for key in ("only_formatted", "unread_before", "unread_after"):
            total.update({key: row[key]})
        for key in ("worse", "other_findings", "unstable", "unread_when_formatted"):
            total.update({key: len(row[key])})
        total.update({"repos that fail before": bool(row["unread_before"])})
        total.update({"repos that fail after": bool(row["unread_after"])})
        chosen.update(row["chosen"])
    lines = [f"{name.replace('_', ' ')}: {count}" for name, count in total.items()]
    return ", ".join([*lines, f"chosen: {dict(chosen.most_common())}"])


def cmd_report(args):
    rows = []
    for path in sorted(Path(args.results).glob("*.json")):
        rows += json.loads(path.read_text())
    failed = [row for row in rows if "error" in row]
    rows = [row for row in rows if row.get("files")]
    rows.sort(key=lambda row: (-row.get("stars", 0), row["name"]))
    rows = rows[: args.most]
    print(f"{len(rows)} repos with SQL files, {len(failed)} could not be measured")
    print(summary(rows))
    for row in failed:
        print(f"error {row['name']}: {row['error']}")
    for key in ("worse", "other_findings", "unstable", "unread_when_formatted"):
        for row in rows:
            for name in row[key]:
                print(f"{key} {row['name']} {name}")
    if args.pin:
        with Path(args.pin).open("w") as out:
            for row in rows:
                out.write(
                    f'[[repo]]\nname = "{row["name"]}"\nstars = {row["stars"]}\n'
                    f'commit = "{row["commit"]}"\n\n'
                )
    bad = any(row["worse"] or row["other_findings"] or row["unstable"] for row in rows)
    return 1 if bad or failed else 0


def main():
    parser = argparse.ArgumentParser(
        description="Count the SQL files that rasp cannot read with and without its choice of a dialect"
    )
    sub = parser.add_subparsers(dest="command", required=True)
    each = sub.add_parser("run", help="measure one shard of the repos")
    each.add_argument("--rasp", required=True, help="the binary to measure")
    each.add_argument(
        "--before",
        help="the binary to compare with, by default the same one with ansi set",
    )
    source = each.add_mutually_exclusive_group(required=True)
    source.add_argument("--repos", help="a TOML file that lists the repos to clone")
    source.add_argument("--folders", help="measure the folders in this one instead")
    each.add_argument("--shard", default="1/1")
    each.add_argument("--jobs", type=int, default=4)
    each.add_argument("--out", required=True)
    report = sub.add_parser("report", help="add up the shards")
    report.add_argument("--results", required=True)
    report.add_argument("--most", type=int, default=200)
    report.add_argument("--pin", help="write the measured commits to this file")
    args = parser.parse_args()
    return {"run": cmd_run, "report": cmd_report}[args.command](args)


if __name__ == "__main__":
    sys.exit(main())
