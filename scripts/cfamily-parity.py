#!/usr/bin/env python3
import argparse
import collections
import hashlib
import os
import resource
import shutil
import subprocess
import sys
import tarfile
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

USAGE = """Compare the C formatter of rasp with clang-format on the source packages of Ubuntu.

  cfamily-parity.py WORK --clang-format PATH --tree PATH [--shard 1/4] [--summary FILE]
      Downloads the packages of crates/rasp-cfamily/parity/packages.txt, checks
      their SHA-256, and picks up to 150 files of each by the hash of their
      path. clang-format runs on them until nothing changes, up to 16 times.
      The example "tree" of rasp-cfamily then has to give the same text. Every
      other result has to be in parity/known.txt, with the hash of the text when
      it differs, or the exit code is 1. A line of known.txt that no longer
      holds gives 1 as well.
"""

MIRROR = "http://snapshot.ubuntu.com/ubuntu/20261222T000000Z"
PARITY = Path(__file__).resolve().parent.parent / "crates/rasp-cfamily/parity"
CODE = (".c", ".h", ".cc", ".cpp", ".cxx", ".hpp", ".hxx", ".hh", ".cu", ".mm")
STYLES = (".clang-format", "_clang-format", ".clang-format-ignore")
FILES_PER_PACKAGE = 150
LARGEST_FILE = 400_000
MOST_RUNS = 16
FILES_PER_CALL = 25
MOST_MEMORY = 6 << 30


def main():
    parser = argparse.ArgumentParser(
        usage=USAGE, formatter_class=argparse.RawTextHelpFormatter
    )
    parser.add_argument("work", type=Path)
    parser.add_argument("--clang-format", required=True)
    parser.add_argument("--tree", required=True)
    parser.add_argument("--shard", default="1/1")
    parser.add_argument("--summary", type=Path)
    options = parser.parse_args()

    shard, shards = map(int, options.shard.split("/"))
    packages = [
        line.split() for line in (PARITY / "packages.txt").read_text().splitlines()
    ][shard - 1 :: shards]
    sources = options.work / "source"
    wanted = options.work / "wanted"
    with ThreadPoolExecutor(4) as pool:
        files = dict(
            pool.map(lambda package: fetch(sources, *package), packages),
        )
    shutil.copytree(sources, wanted, dirs_exist_ok=True)

    once = cpu_time()
    for names in files.values():
        for part in parts(names):
            call(options.clang_format, wanted, part)
    once = cpu_time() - once
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        settled = pool.map(
            lambda names: settle(options.clang_format, wanted, names), files.values()
        )
        stopped = set().union(*settled)

    names = [name for package in files.values() for name in package]
    kept = options.work / "kept"
    kept.mkdir(exist_ok=True)
    ours = cpu_time()
    report = subprocess.run(
        [options.tree, "settled", sources, wanted, str(os.cpu_count())],
        input="".join(f"{name}\n" for name in names),
        stdout=subprocess.PIPE,
        text=True,
        check=True,
        env={**os.environ, "KEEP": str(kept)},
    ).stdout
    ours = cpu_time() - ours

    results = classify(report, names, stopped, kept)
    known = read_known(set(files))
    unexpected = sorted(
        (name, result)
        for name, result in results.items()
        if result != "both tools stop" and known.get(name) != result
    )
    gone = sorted(name for name in known if name not in results)
    text = summary(files, results, known, unexpected, gone, once, ours, options.shard)
    print(text)
    if options.summary:
        with options.summary.open("a", encoding="utf-8") as file:
            file.write(text)
    sys.exit(1 if unexpected or gone else 0)


def cpu_time():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def fetch(sources, package, path, checksum):
    archive = sources.parent / f"{package}.tarball"
    archive.parent.mkdir(parents=True, exist_ok=True)
    download(f"{MIRROR}/{path}", archive)
    with archive.open("rb") as file:
        found = hashlib.file_digest(file, "sha256").hexdigest()
    if found != checksum:
        sys.exit(f"{package}: the checksum of {path} is {found}")
    names = unpack(archive, sources / package)
    archive.unlink()
    return package, [f"{package}/{name}" for name in names]


def download(url, target):
    for attempt in range(4):
        try:
            with (
                urllib.request.urlopen(url, timeout=60) as answer,
                target.open("wb") as file,
            ):
                shutil.copyfileobj(answer, file)
            return
        except OSError as error:
            if attempt == 3:
                sys.exit(f"{url}: {error}")


def unpack(archive, folder):
    code = {}
    with tarfile.open(archive, "r|*") as members:
        for member in members:
            _, _, name = member.name.partition("/")
            folders = name.split("/")
            is_style = folders[-1] in STYLES
            is_code = name.endswith((*CODE, ".m")) and member.size > 0
            is_wanted = (is_style or is_code) and member.size <= LARGEST_FILE
            is_inside = not {"", ".", ".."}.intersection(folders)
            if not (member.isfile() and is_wanted and is_inside):
                continue
            target = folder / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(members.extractfile(member).read())
            if is_code:
                code[name] = hashlib.sha256(name.encode()).hexdigest()
    picked = sorted(code, key=lambda name: (code[name], name))
    for name in picked[FILES_PER_PACKAGE:]:
        (folder / name).unlink()
    return sorted(
        name
        for name in picked[:FILES_PER_PACKAGE]
        if name.endswith(CODE) and is_text(folder / name)
    )


def is_text(path):
    try:
        path.read_bytes().decode()
    except UnicodeDecodeError:
        return False
    return True


def parts(names):
    return [
        names[start : start + FILES_PER_CALL]
        for start in range(0, len(names), FILES_PER_CALL)
    ]


def run_clang_format(clang_format, folder, names):
    stopped = set()
    for part in parts(names):
        if call(clang_format, folder, part):
            continue
        stopped.update(name for name in part if not call(clang_format, folder, [name]))
    return stopped


def call(clang_format, folder, names):
    run = subprocess.run(
        ["prlimit", f"--as={MOST_MEMORY}", clang_format, "-i", *names],
        cwd=folder,
        stdin=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        timeout=600,
        check=False,
    )
    return run.returncode == 0


def settle(clang_format, folder, names):
    stopped = set()
    changing = names
    for _ in range(MOST_RUNS - 1):
        before = {name: (folder / name).read_bytes() for name in changing}
        stopped |= run_clang_format(clang_format, folder, changing)
        changing = [
            name
            for name in changing
            if name not in stopped and (folder / name).read_bytes() != before[name]
        ]
        if not changing:
            break
    return stopped


def classify(report, names, stopped, kept):
    results = {}
    for line in report.splitlines():
        kind, _, rest = line.partition(" ")
        if kind not in {"DIFFERS", "REFUSED", "UNREADABLE"}:
            continue
        name = max(
            (name for name in names if f"{rest} ".startswith(f"{name} ")), key=len
        )
        if kind == "DIFFERS":
            text = (kept / name.replace("/", "%")).read_bytes()
            results[name] = f"differs {hashlib.sha256(text).hexdigest()[:16]}"
        elif kind == "UNREADABLE":
            results[name] = "unreadable"
        else:
            would_change = "would change the code" in rest
            results[name] = (
                "refused"
                if would_change
                else "both tools stop"
                if name in stopped
                else "only rasp stops"
            )
    same = len(names) - len(results)
    if f"\n{same} of {len(names)} identical in " not in f"\n{report}":
        sys.exit(f"the formatter did not compare every file:\n{report[-2000:]}")
    for name in stopped - results.keys():
        results[name] = "only clang-format stops"
    return results


def read_known(packages):
    lines = (PARITY / "known.txt").read_text().splitlines()
    known = (line.split(" ", 1) for line in lines)
    return {name: result for name, result in known if name.split("/")[0] in packages}


def summary(files, results, known, unexpected, gone, once, ours, shard):
    total = sum(map(len, files.values()))
    count = collections.Counter(
        "differs" if result.startswith("differs ") else result
        for result in results.values()
    )
    rows = [("identical", total - len(results)), *sorted(count.items())]
    lines = [
        f"## C formatter against clang-format, part {shard}",
        "",
        f"{total:,} files of {len(files)} packages.",
        "",
        "| Result | Files |",
        "| --- | ---: |",
        *(f"| {name} | {number:,} |" for name, number in rows),
        "",
        "| CPU time | Seconds |",
        "| --- | ---: |",
        f"| clang-format, one run | {once:.1f} |",
        f"| rasp, until nothing changes and with its check | {ours:.1f} |",
        "",
        f"{len(unexpected)} results are not in `known.txt`.",
        *(f"- {result}: `{name}`" for name, result in unexpected),
        "",
        f"{len(gone)} of {len(known)} known results are now identical.",
        *(f"- `{name}`" for name in gone),
        "",
    ]
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    main()
