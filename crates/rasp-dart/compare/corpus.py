import argparse
import concurrent.futures
import hashlib
import io
import json
import pathlib
import sys
import tarfile
import urllib.request

HOST = "https://pub.dev"
KEPT = (".dart", ".yaml", ".lock")


def get(url):
    for attempt in range(4):
        try:
            with urllib.request.urlopen(url, timeout=120) as response:
                return response.read()
        except OSError:
            if attempt == 3:
                raise


def pin(name):
    try:
        latest = json.loads(get(f"{HOST}/api/packages/{name}"))["latest"]
        return f"{name}\t{latest['version']}\t{latest['archive_sha256']}"
    except (OSError, KeyError):
        return None


def unpack(line, root):
    name, version, digest = line.split("\t")
    target = root / f"{name}-{version}"
    if target.is_dir():
        return
    data = get(f"{HOST}/api/archives/{name}-{version}.tar.gz")
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"{name} {version} is not the pinned archive")
    partial = root / f".{name}-{version}"
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        members = [m for m in archive if m.isfile() and m.name.endswith(KEPT)]
        archive.extractall(partial, members, filter="data")
    partial.rename(target)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("list", type=pathlib.Path)
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--pin", type=int, metavar="COUNT")
    parser.add_argument("--also", nargs="*", default=[], metavar="NAME")
    options = parser.parse_args()
    with concurrent.futures.ThreadPoolExecutor(16) as pool:
        if options.pin:
            url = f"{HOST}/api/package-name-completion-data"
            request = urllib.request.Request(url, headers={"Accept-Encoding": "gzip"})
            with urllib.request.urlopen(request, timeout=120) as response:
                data = response.read()
            if data[:2] == b"\x1f\x8b":
                import gzip

                data = gzip.decompress(data)
            names = json.loads(data)["packages"][: options.pin]
            names = dict.fromkeys(names + options.also)
            pinned = [line for line in pool.map(pin, names) if line]
            options.list.write_text("\n".join(sorted(pinned)) + "\n")
        lines = options.list.read_text().split("\n")[:-1]
        options.folder.mkdir(parents=True, exist_ok=True)
        jobs = {pool.submit(unpack, line, options.folder): line for line in lines}
        failed = [
            jobs[j] for j in concurrent.futures.as_completed(jobs) if j.exception()
        ]
    for line in failed:
        print(f"could not get {line}", file=sys.stderr)
    print(f"{len(lines) - len(failed)} of {len(lines)} packages")
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()
