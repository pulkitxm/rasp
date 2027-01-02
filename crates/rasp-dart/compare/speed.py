import argparse
import os
import pathlib
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

from format import configure

ACCEPTED = (0, 1, 65)


def seconds(command, runs, folder, env):
    times = []
    for _ in range(runs):
        start = time.perf_counter()
        run = subprocess.run(
            command,
            capture_output=True,
            text=True,
            cwd=folder,
            env=env,
            timeout=3600,
            check=False,
        )
        times.append(time.perf_counter() - start)
        if run.returncode not in ACCEPTED:
            sys.exit(
                f"{command[0]} stopped with {run.returncode}: {run.stderr[-2000:]}"
            )
    return statistics.median(times), run.stdout.strip().splitlines()


def copy(repository, folder):
    for file in repository.rglob("*"):
        if file.is_symlink() or not file.is_file():
            continue
        if file.suffix in (".dart", ".yaml", ".lock"):
            target = folder / file.relative_to(repository)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, target)
    configure(folder)
    (folder / "rasp.toml").write_text(
        '[files]\nvendored = true\nexclude = ["**/*.yaml", "**/*.lock", "**/*.json"]\n'
    )


def version(tool):
    run = subprocess.run(
        [tool, "--version"], capture_output=True, text=True, check=False
    )
    if run.returncode:
        sys.exit(f"the measurement did not run: {tool} --version failed")
    return run.stdout.strip()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("repository", type=pathlib.Path)
    parser.add_argument("--dart", default="dart")
    parser.add_argument("--rasp", default="rasp")
    parser.add_argument("--runs", type=int, default=5)
    options = parser.parse_args()
    for name in ("dart", "rasp"):
        found = shutil.which(getattr(options, name))
        if found is None:
            sys.exit(f"the measurement did not run: there is no {name}")
        setattr(options, name, os.path.abspath(found))
    print(version(options.dart))
    print(version(options.rasp))
    print(
        f"{os.cpu_count()} cores, {platform.machine()}, median of {options.runs} runs"
    )
    with tempfile.TemporaryDirectory() as work:
        whole = pathlib.Path(work).resolve() / "files"
        whole.mkdir()
        copy(options.repository.resolve(), whole)
        measure(options, whole, pathlib.Path(work) / "cache")


def measure(options, whole, cache):
    files = sorted(whole.rglob("*.dart"), key=lambda path: (path.stat().st_size, path))
    if not files:
        sys.exit("the measurement did not run: there are no Dart files")
    size = sum(path.stat().st_size for path in files)
    print(f"{len(files)} files, {size / 1e6:.1f} MB")
    cases = [("all files", ".")]
    for name, share in (
        ("small file", 0.1),
        ("median file", 0.5),
        ("large file", 0.99),
    ):
        file = files[int(share * (len(files) - 1))]
        cases.append((f"{name}, {file.stat().st_size} bytes", file))
    dart = [options.dart, "format", "--output=none"]
    rasp = [options.rasp, "fmt", "--check"]
    kept = {key: value for key, value in os.environ.items() if key != "RASP_NO_CACHE"}
    without_cache = kept | {"RASP_NO_CACHE": "1"}
    with_cache = kept | {"RASP_CACHE_DIR": str(cache)}
    print(f"{'':<28}{'dart format':>12}{'cold':>9}{'warm':>9}")
    for name, path in cases:
        theirs, said = seconds([*dart, path], options.runs, whole, kept)
        cold, found = seconds([*rasp, path], options.runs, whole, without_cache)
        seconds([*rasp, path], 1, whole, with_cache)
        warm, _ = seconds([*rasp, path], options.runs, whole, with_cache)
        print(
            f"{name:<28}{theirs:>11.3f}s{cold:>8.3f}s{warm:>8.3f}s"
            f"   {theirs / cold:.1f} times as fast cold, {theirs / warm:.1f} warm"
        )
        if path == ".":
            print(f"  dart format: {said[-1]}")
            print(f"  rasp: {' '.join(found[-2:])}")


if __name__ == "__main__":
    main()
