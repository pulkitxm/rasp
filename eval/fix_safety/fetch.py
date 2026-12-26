import concurrent.futures
import hashlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path, PurePosixPath

HERE = Path(__file__).resolve().parent
LARGEST = 60_000_000
LINK = 0o120000


def pinned():
    projects = {}
    for line in (HERE / "corpus.tsv").read_text().splitlines():
        name, folder, digest, url = line.split("\t")
        projects.setdefault(name, []).append((folder, digest, url))
    return projects


def save(target, name, source, size):
    parts = PurePosixPath(name.replace("\\", "_"))
    if parts.is_absolute() or ".." in parts.parts or size > LARGEST:
        return
    path = target / parts
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as out:
            shutil.copyfileobj(source, out)
    except OSError:
        return


def unpack_tar(archive, target):
    with tarfile.open(archive, "r|*") as entries:
        for entry in entries:
            if entry.isreg():
                save(target, entry.name, entries.extractfile(entry), entry.size)


def unpack(archive, url, target):
    if url.endswith((".zip", ".jar")):
        with zipfile.ZipFile(archive) as entries:
            for entry in entries.infolist():
                if entry.is_dir() or (entry.external_attr >> 16) & 0o170000 == LINK:
                    continue
                with entries.open(entry) as source:
                    save(target, entry.filename, source, entry.file_size)
    elif url.endswith(".gem"):
        with (
            tarfile.open(archive, "r:") as outer,
            tempfile.NamedTemporaryFile() as inner,
        ):
            shutil.copyfileobj(outer.extractfile("data.tar.gz"), inner)
            inner.flush()
            unpack_tar(inner.name, target)
    else:
        unpack_tar(archive, target)


def fetch(corpus, name, archives):
    target = corpus / name
    if target.exists():
        return f"{name}: already there"
    partial = corpus / f"{name}.partial"
    shutil.rmtree(partial, ignore_errors=True)
    partial.mkdir(parents=True)
    for folder, digest, url in archives:
        with tempfile.NamedTemporaryFile() as archive:
            command = ["curl", "-sSfL", "--retry", "3", "--max-time", "900"]
            subprocess.run([*command, "-o", archive.name, url], check=True)
            with open(archive.name, "rb") as data:
                found = hashlib.file_digest(data, "sha256").hexdigest()
            if found != digest:
                shutil.rmtree(partial)
                raise ValueError(f"{url} has the digest {found}, not {digest}")
            unpack(archive.name, url, partial / folder)
    partial.rename(target)
    return f"{name}: ok"


def main():
    if len(sys.argv) < 2:
        sys.exit("usage: fetch.py <folder> [project...]")
    corpus = Path(sys.argv[1]).resolve()
    wanted = set(sys.argv[2:])
    projects = {
        name: archives
        for name, archives in pinned().items()
        if not wanted or name in wanted
    }
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        jobs = {
            pool.submit(fetch, corpus, name, archives): name
            for name, archives in projects.items()
        }
        for job in concurrent.futures.as_completed(jobs):
            try:
                print(job.result(), flush=True)
            except (OSError, ValueError, subprocess.CalledProcessError) as error:
                failed += 1
                print(f"{jobs[job]}: {error}", file=sys.stderr, flush=True)
    sys.exit(failed > 0)


if __name__ == "__main__":
    main()
