import argparse
import gzip
import io
import lzma
import shutil
import struct
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

NAME = "THIRD-PARTY-LICENSES.txt"
EXPECTED = Path(__file__).resolve().parent.parent / NAME


def unpack(data):
    if data.startswith(b"\x28\xb5\x2f\xfd"):
        zstd = shutil.which("zstd")
        if not zstd:
            sys.exit("check-notices: zstd is needed to read this package")
        return subprocess.run(
            [zstd, "-dc"], input=data, capture_output=True, check=True
        ).stdout
    if data.startswith(b"\x1f\x8b"):
        return gzip.decompress(data)
    if data.startswith(b"\xfd7zXZ"):
        return lzma.decompress(data)
    return data


def from_tar(data):
    data = unpack(data)
    with tarfile.open(fileobj=io.BytesIO(data), ignore_zeros=True) as tar:
        for member in tar:
            if member.isfile() and member.name.rsplit("/", 1)[-1] == NAME:
                yield tar.extractfile(member).read()


def from_zip(path):
    with zipfile.ZipFile(path) as archive:
        for name in archive.namelist():
            if name.rsplit("/", 1)[-1] == NAME:
                yield archive.read(name)


def from_deb(data):
    if not data.startswith(b"!<arch>\n"):
        sys.exit("check-notices: not a deb package")
    at = 8
    while at + 60 <= len(data):
        name = data[at : at + 16].decode("ascii").strip().rstrip("/")
        size = int(data[at + 48 : at + 58].decode("ascii").strip())
        at += 60
        if name.startswith("data.tar"):
            yield from from_tar(data[at : at + size])
        at += size + size % 2


def from_squashfs(path):
    unsquashfs = shutil.which("unsquashfs")
    if not unsquashfs:
        sys.exit("check-notices: unsquashfs is needed to read a snap")
    run = subprocess.run(
        [unsquashfs, "-cat", str(path), NAME], capture_output=True, check=False
    )
    if not run.returncode:
        yield run.stdout


def past_header(data, at):
    if data[at : at + 3] != b"\x8e\xad\xe8":
        sys.exit("check-notices: not an rpm package")
    entries, size = struct.unpack(">II", data[at + 8 : at + 16])
    return at + 16 + 16 * entries + size


def from_rpm(data):
    signature = past_header(data, 96)
    payload = unpack(data[past_header(data, signature + -signature % 8) :])
    at = 0
    while payload[at : at + 6] in (b"070701", b"070702"):
        size = int(payload[at + 54 : at + 62], 16)
        length = int(payload[at + 94 : at + 102], 16)
        name = payload[at + 110 : at + 110 + length - 1].decode("utf-8")
        at += 110 + length
        at += -at % 4
        if name.rsplit("/", 1)[-1] == NAME:
            yield payload[at : at + size]
        at += size
        at += -at % 4


def contents(path):
    name = path.name
    if name.endswith((".zip", ".whl")):
        return from_zip(path)
    if name.endswith(".deb"):
        return from_deb(path.read_bytes())
    if name.endswith(".rpm"):
        return from_rpm(path.read_bytes())
    if name.endswith(".snap"):
        return from_squashfs(path)
    if name.endswith((".apk", ".tgz", ".zst", ".xz", ".gz")):
        return from_tar(path.read_bytes())
    sys.exit(f"check-notices: unknown kind of package: {name}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("packages", nargs="+", type=Path)
    options = parser.parse_args()
    expected = EXPECTED.read_bytes()
    missing = [
        str(path) for path in options.packages if expected not in list(contents(path))
    ]
    if missing:
        sys.exit(f"check-notices: no current {NAME} in: {', '.join(missing)}")
    print(f"check-notices: {len(options.packages)} packages contain {NAME}")


if __name__ == "__main__":
    main()
