import argparse
import datetime
import math
import re
import statistics
import tomllib
from pathlib import Path

from select_repos import MANIFEST, render

WORKFLOW = Path(__file__).resolve().parent.parent / ".github" / "workflows" / "wide.yml"
NEAREST = 25
STARTED = re.compile(r"##\[group\]Run python3 eval/gate\.py ")
FINISHED = re.compile(r"^\S+ (\S+/\S+): (\d+ failures|gate error)$")


def nearest_mean(repo, measured):
    size = math.log(repo["size"] + 1)
    closest = sorted(
        measured, key=lambda other: abs(math.log(other["size"] + 1) - size)
    )
    return statistics.fmean(other["seconds"] for other in closest[:NEAREST])


def cost(repo, measured):
    if "seconds" in repo:
        return repo["seconds"]
    if "size" not in repo or not measured:
        return 1
    same = [other for other in measured if other["language"] == repo["language"]]
    guesses = [nearest_mean(repo, measured)]
    if len(same) >= NEAREST:
        guesses.append(nearest_mean(repo, same))
    return max(guesses)


def pack(repos, count):
    measured = [repo for repo in repos if "seconds" in repo and "size" in repo]
    costs = [cost(repo, measured) for repo in repos]
    shards = [[] for _ in range(count)]
    loads = [0] * count
    for index in sorted(range(len(repos)), key=lambda index: -costs[index]):
        lightest = loads.index(min(loads))
        shards[lightest].append(repos[index])
        loads[lightest] += costs[index]
    return shards, loads


def stamp(line):
    return datetime.datetime.fromisoformat(line.split(" ", 1)[0])


def read_seconds(log):
    seconds = {}
    previous = None
    for line in log.removeprefix("\ufeff").splitlines():
        if STARTED.search(line):
            previous = stamp(line)
            continue
        finished = FINISHED.match(line)
        if finished and previous:
            now = stamp(line)
            if finished[2] != "gate error":
                seconds[finished[1]] = max(1, round((now - previous).total_seconds()))
            previous = now
    return seconds


def workflow_shards():
    return int(re.search(r"^\s*shards: (\d+)$", WORKFLOW.read_text(), re.MULTILINE)[1])


def main():
    parser = argparse.ArgumentParser(
        description="Show how long each shard of the wide sweep takes"
    )
    parser.add_argument("--count", type=int, default=workflow_shards())
    parser.add_argument(
        "--logs",
        help="write the seconds per repo from the job logs in this folder to eval/repos.toml",
    )
    args = parser.parse_args()
    repos = tomllib.loads(MANIFEST.read_text())["repo"]
    if args.logs:
        measured = {}
        for path in sorted(Path(args.logs).iterdir()):
            measured |= read_seconds(path.read_text(encoding="utf-8", errors="replace"))
        for repo in repos:
            if repo["name"] in measured:
                repo["seconds"] = measured[repo["name"]]
        MANIFEST.write_text(render(repos))
        named = measured.keys() & {repo["name"] for repo in repos}
        print(f"{len(named)} repos measured in {args.logs}")
    shards, loads = pack(repos, args.count)
    known = sum("seconds" in repo for repo in repos)
    print(f"{len(repos)} repos, {known} with a measured time, {args.count} shards")
    print(
        f"minutes per shard: longest {max(loads) / 60:.0f}, "
        f"mean {statistics.fmean(loads) / 60:.0f}, shortest {min(loads) / 60:.0f}"
    )
    print(f"repos per shard: {min(map(len, shards))} to {max(map(len, shards))}")


if __name__ == "__main__":
    main()
