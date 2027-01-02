import argparse
import gzip
import io
import lzma
import struct
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FILES = ["LICENSE", "THIRD-PARTY-LICENSES.txt"]
SYSTEM = "usr/share/licenses/rasp/"


def fail(message):
    sys.exit(f"check-package-licenses: {message}")


def tar_members(data):
    found = {}
    with tarfile.open(fileobj=io.BytesIO(data), ignore_zeros=True) as archive:
        for member in archive:
            if member.isfile():
                found[member.name.removeprefix("./")] = archive.extractfile(
                    member
                ).read()
    return found


def zip_members(path):
    with zipfile.ZipFile(path) as archive:
        return {name: archive.read(name) for name in archive.namelist()}


def deb_members(data):
    if not data.startswith(b"!<arch>\n"):
        fail("not a deb archive")
    at = 8
    while at + 60 <= len(data):
        name = data[at : at + 16].decode().strip().rstrip("/")
        size = int(data[at + 48 : at + 58])
        body = data[at + 60 : at + 60 + size]
        if name.startswith("data.tar"):
            if name.endswith(".zst"):
                body = unzstd(body)
            return tar_members(body)
        at += 60 + size + size % 2
    fail("no data archive in the deb")


def rpm_header_end(data, at):
    if data[at : at + 3] != b"\x8e\xad\xe8":
        fail("not an rpm header")
    entries, size = struct.unpack(">II", data[at + 8 : at + 16])
    return at + 16 + entries * 16 + size


def rpm_members(data):
    signature_end = rpm_header_end(data, 96)
    payload = data[rpm_header_end(data, signature_end + (-signature_end % 8)) :]
    if payload.startswith(b"\xfd7zXZ"):
        payload = lzma.decompress(payload)
    elif payload.startswith(b"\x28\xb5\x2f\xfd"):
        payload = unzstd(payload)
    elif payload.startswith(b"\x1f\x8b"):
        payload = gzip.decompress(payload)
    return cpio_members(payload)


def cpio_members(data):
    found = {}
    at = 0
    while data[at : at + 6] in (b"070701", b"070702"):
        fields = [int(data[at + 6 + 8 * n : at + 14 + 8 * n], 16) for n in range(13)]
        mode, size, name_size = fields[1], fields[6], fields[11]
        name = data[at + 110 : at + 110 + name_size - 1].decode()
        start = at + 110 + name_size
        start += -start % 4
        if name == "TRAILER!!!":
            return found
        if mode & 0o170000 == 0o100000:
            found[name.removeprefix(".").removeprefix("/")] = data[start : start + size]
        at = start + size + (-size % 4)
    fail("the rpm payload is not a whole cpio archive")


def unzstd(data):
    run = subprocess.run(
        ["zstd", "-dcq"], input=data, capture_output=True, timeout=300, check=False
    )
    if run.returncode:
        fail(run.stderr.decode(errors="replace"))
    return run.stdout


def folder_members(path):
    return {
        item.relative_to(path).as_posix(): item.read_bytes()
        for item in path.rglob("*")
        if item.is_file() and item.name.startswith(("LICENSE", "THIRD-PARTY"))
    }


def snap_members(path):
    with tempfile.TemporaryDirectory() as work:
        target = Path(work) / "snap"
        subprocess.run(
            ["unsquashfs", "-n", "-q", "-d", str(target), str(path)],
            check=True,
            capture_output=True,
            timeout=300,
        )
        return folder_members(target)


def members(path):
    name = path.name
    if path.is_dir():
        return folder_members(path), ""
    if name.endswith(".whl"):
        version = name.split("-")[1]
        return zip_members(path), f"rasp_cli-{version}.dist-info/licenses/"
    if name.endswith(".zip"):
        return zip_members(path), ""
    if name.endswith(".tgz"):
        return tar_members(gzip.decompress(path.read_bytes())), "package/"
    if name.endswith(".orig.tar.xz"):
        version = name.removeprefix("rasp_").removesuffix(".orig.tar.xz")
        return tar_members(lzma.decompress(path.read_bytes())), f"rasp-{version}/"
    if name.endswith(".tar.xz"):
        return tar_members(lzma.decompress(path.read_bytes())), ""
    if name.endswith(".pkg.tar.zst"):
        return tar_members(unzstd(path.read_bytes())), SYSTEM
    if name.endswith(".deb"):
        return deb_members(path.read_bytes()), SYSTEM
    if name.endswith(".rpm"):
        return rpm_members(path.read_bytes()), SYSTEM
    if name.endswith(".apk"):
        return tar_members(gzip.decompress(path.read_bytes())), SYSTEM
    if name.endswith(".snap"):
        return snap_members(path), ""
    fail(f"unknown kind of package: {path}")


def problems(path, expected):
    found, folder = members(path)
    wrong = []
    for name, content in expected.items():
        inside = found.get(folder + name)
        if inside is None:
            wrong.append(f"{path} has no {folder}{name}")
        elif inside != content:
            wrong.append(f"{path} has a {folder}{name} that differs from this commit")
    return wrong


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("packages", type=Path, nargs="+")
    parser.add_argument("--against", type=Path, default=ROOT)
    options = parser.parse_args()
    expected = {name: (options.against / name).read_bytes() for name in FILES}
    wrong = []
    for path in options.packages:
        if not path.exists():
            fail(f"no package at {path}")
        found = problems(path, expected)
        wrong += found
        if not found:
            print(f"{path}: the licenses are inside")
    if wrong:
        fail("\n  ".join(["missing or different:", *wrong]))


if __name__ == "__main__":
    main()
