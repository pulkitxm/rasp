import argparse
import os
import pathlib
import platform
import statistics
import subprocess
import sys
import tempfile
import time


def seconds(command, runs, env):
    times = []
    for _ in range(runs):
        start = time.perf_counter()
        run = subprocess.run(command, capture_output=True, env=env, timeout=3600)
        times.append(time.perf_counter() - start)
        if run.returncode not in (0, 1):
            sys.exit(f"{command[0]} stopped with {run.returncode}: {run.stderr[-2000:]}")
    return statistics.median(times)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("repository", type=pathlib.Path)
    parser.add_argument("--dart", default="dart")
    parser.add_argument("--rasp", default="rasp")
    parser.add_argument("--runs", type=int, default=5)
    options = parser.parse_args()
    dart = [options.dart, "format", "--output=none"]
    version = subprocess.run(
        [options.dart, "--version"], capture_output=True, text=True
    )
    if version.returncode:
        sys.exit("the measurement did not run: there is no Dart SDK")
    print(version.stdout.strip())
    print(f"{os.cpu_count()} cores, {platform.machine()}, median of {options.runs} runs")
    files = sorted(
        (
            path
            for path in options.repository.resolve().rglob("*.dart")
            if path.is_file() and not path.is_symlink()
        ),
        key=lambda path: (path.stat().st_size, path),
    )
    size = sum(path.stat().st_size for path in files)
    whole = options.repository.resolve()
    print(f"{len(files)} files, {size / 1e6:.1f} MB")
    cases = [("all files", whole)]
    for name, share in (("small file", 0.1), ("median file", 0.5), ("large file", 0.99)):
        file = files[int(share * (len(files) - 1))]
        cases.append((f"{name}, {file.stat().st_size} bytes", file))
    print(f"{'':<32}{'dart format':>12}{'cold':>10}{'warm':>10}")
    with tempfile.TemporaryDirectory() as cache:
        env = os.environ | {"RASP_CACHE_DIR": cache}
        for name, path in cases:
            rasp = [options.rasp, "fmt", "--check"]
            theirs = seconds([*dart, path], options.runs, env)
            cold = seconds([*rasp, "--no-cache", path], options.runs, env)
            seconds([*rasp, path], 1, env)
            warm = seconds([*rasp, path], options.runs, env)
            print(
                f"{name:<32}{theirs:>11.3f}s{cold:>9.3f}s{warm:>9.3f}s"
                f"   {theirs / cold:.0f}x cold, {theirs / warm:.0f}x warm"
            )


if __name__ == "__main__":
    main()
