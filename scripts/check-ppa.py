import argparse
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

API = os.environ.get("RASP_LAUNCHPAD_API", "https://api.launchpad.net/1.0")
ARCHIVE = f"{API}/~pulkitxm/+archive/ubuntu/rasp"
BUILT = "Successfully built"
WAITING = {
    "Needs building",
    "Currently building",
    "Gathering build output",
    "Uploading build",
    "Dependency wait",
    "Cancelling build",
}


def call(url, **query):
    if query:
        url += "?" + urllib.parse.urlencode(query)
    request = urllib.request.Request(url, headers={"User-Agent": "rasp-release"})
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)["entries"]


def field(text, name):
    found = re.search(rf"^{name}: (.+)$", text, re.MULTILINE)
    if not found:
        sys.exit(f"check-ppa: no {name} in the sources")
    return found.group(1).strip()


def uploads(folder):
    for changes in sorted(Path(folder).glob("*_source.changes")):
        text = changes.read_text()
        dsc = changes.with_name(changes.name.replace("_source.changes", ".dsc"))
        yield (
            field(text, "Version"),
            field(text, "Distribution"),
            field(dsc.read_text(), "Architecture").split(),
        )


def look(version, series, wanted):
    sources = call(
        ARCHIVE,
        **{
            "ws.op": "getPublishedSources",
            "source_name": "rasp",
            "version": version,
            "exact_match": "true",
        },
    )
    if not sources:
        refused = call(
            f"{API}/ubuntu/{series}",
            **{
                "ws.op": "getPackageUploads",
                "archive": ARCHIVE,
                "status": "Rejected",
                "name": "rasp",
                "version": version,
                "exact_match": "true",
            },
        )
        if any(upload["display_version"] == version for upload in refused):
            return [], ["Launchpad rejected the upload; its mail says why"]
        return ["Launchpad has not accepted the upload"], []
    builds = call(sources[0]["self_link"], **{"ws.op": "getBuilds"})
    waiting = [
        f"{arch}: no build yet"
        for arch in sorted(set(wanted) - {build["arch_tag"] for build in builds})
    ]
    failed = []
    for build in builds:
        line = f"{build['arch_tag']}: {build['buildstate']}, {build['web_link']}"
        if build["buildstate"] in WAITING:
            waiting.append(line)
        elif build["buildstate"] != BUILT:
            failed.append(line)
    return waiting, failed


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("sources")
    parser.add_argument("--minutes", type=float, default=150)
    parser.add_argument("--every", type=float, default=60)
    args = parser.parse_args()
    pending = list(uploads(args.sources))
    if not pending:
        sys.exit(f"check-ppa: no source package in {args.sources}")
    deadline = time.monotonic() + args.minutes * 60
    while True:
        states = {}
        for version, series, wanted in pending:
            try:
                states[version] = look(version, series, wanted)
            except (OSError, ValueError, KeyError) as error:
                states[version] = [f"Launchpad did not answer: {error}"], []
        over = time.monotonic() >= deadline
        if over or not any(waiting for waiting, _ in states.values()):
            break
        for version, (waiting, _) in states.items():
            for line in waiting:
                print(f"{version} {line}", flush=True)
        time.sleep(args.every)
    problems = 0
    lines = []
    for version, (waiting, failed) in states.items():
        for line in failed + [
            f"{line} after {args.minutes:g} minutes" for line in waiting
        ]:
            problems += 1
            print(f"::error title=Launchpad::rasp {version} {line}")
            lines.append(f"Launchpad PPA: rasp {version} {line}")
        if not waiting and not failed:
            lines.append(f"Launchpad PPA: built rasp {version}")
    if problems:
        lines.append(
            "Launchpad PPA: open a failed build and retry it there, or upload again with another revision, then run this job again"
        )
    print("\n".join(lines))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as handle:
            handle.write("\n\n".join(lines) + "\n")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
