#!/usr/bin/env python3
import argparse
import hashlib
import io
import sys
import time
import urllib.error
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

MIRRORS = (
    "https://repo1.maven.org/maven2",
    "https://maven-central.storage-download.googleapis.com/maven2",
)
ATTEMPTS = 6


def download(path):
    for attempt in range(ATTEMPTS):
        request = urllib.request.Request(
            f"{MIRRORS[attempt % len(MIRRORS)]}/{path}",
            headers={"User-Agent": "rasp-java-corpus"},
        )
        try:
            with urllib.request.urlopen(request, timeout=120) as response:
                return response.read()
        except (urllib.error.URLError, TimeoutError, ConnectionError):
            if attempt == ATTEMPTS - 1:
                raise
            time.sleep(5 * 2**attempt)
    raise AssertionError("unreachable")


def fetch(line, folder):
    coordinate, digest = line.split()
    group, artifact, version = coordinate.split(":")
    name = f"{artifact}-{version}-sources.jar"
    path = f"{group.replace('.', '/')}/{artifact}/{version}/{name}"
    target = folder / f"{artifact}-{version}"
    done = folder / f"{artifact}-{version}.done"
    if done.exists():
        return coordinate, int(done.read_text())
    data = download(path)
    found = hashlib.sha256(data).hexdigest()
    if found != digest:
        raise ValueError(f"{coordinate}: sha256 {found} is not {digest}")
    files = 0
    with zipfile.ZipFile(io.BytesIO(data)) as jar:
        for entry in jar.infolist():
            inside = Path(entry.filename)
            if (
                inside.suffix != ".java"
                or inside.is_absolute()
                or ".." in inside.parts
            ):
                continue
            place = target / inside
            place.parent.mkdir(parents=True, exist_ok=True)
            place.write_bytes(jar.read(entry))
            files += 1
    done.write_text(str(files))
    return coordinate, files


def main():
    parser = argparse.ArgumentParser(description="Download the pinned Java source jars")
    parser.add_argument("folder", type=Path)
    parser.add_argument(
        "--list", type=Path, default=Path("crates/rasp-java/tests/corpus.txt")
    )
    parser.add_argument("--every", type=int, default=1, help="take every nth jar")
    parser.add_argument(
        "--offset", type=int, default=0, help="first jar taken by --every"
    )
    args = parser.parse_args()
    lines = [
        line for line in args.list.read_text().splitlines() if line and line[0] != "#"
    ]
    chosen = lines[args.offset :: args.every]
    total = 0
    with ThreadPoolExecutor(max_workers=2) as pool:
        for coordinate, files in pool.map(
            lambda line: fetch(line, args.folder), chosen
        ):
            total += files
            print(f"{coordinate} {files}", flush=True)
    print(f"{len(chosen)} jars, {total} java files")
    return 0 if total else 1


if __name__ == "__main__":
    sys.exit(main())
