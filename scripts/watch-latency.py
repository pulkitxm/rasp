#!/usr/bin/env python3
import argparse
import os
import re
import select
import signal
import statistics
import subprocess
import time
from pathlib import Path

REPOS = [
    (
        "vitejs/vite",
        "46e06b19a2c4052e51b7a40f60644c0a1e2eccda",
        "packages/vite/src/node/build.ts",
        "//",
    ),
    (
        "django/django",
        "bb4be85f88aa6535bcebf2cf2f7ea5661d8b45b5",
        "django/db/models/query.py",
        "#",
    ),
    (
        "BurntSushi/ripgrep",
        "496a9db8afade4e21334133af92fabff15f7cf4e",
        "crates/core/main.rs",
        "//",
    ),
    ("gin-gonic/gin", "fb80bbdcf8d22f4e2fdc49adaae49ea2b58509f7", "context.go", "//"),
    (
        "sinatra/sinatra",
        "2e3f79139154b8bfdaad7ad516f35dcb0e70446a",
        "lib/sinatra/base.rb",
        "#",
    ),
    (
        "google/gson",
        "e44a74aa314719656369f5f6773fe0d358f8a8cd",
        "gson/src/main/java/com/google/gson/Gson.java",
        "//",
    ),
    (
        "laravel/framework",
        "140cabc12ca4dacf61c87e63390694dafa89ff8f",
        "src/Illuminate/Collections/Collection.php",
        "//",
    ),
    ("redis/redis", "a4bb3543834eb6a0625fb77f182d424a7a05c1c0", "src/server.c", "//"),
    (
        "Alamofire/Alamofire",
        "e2b7fd322870326a017e5612c99d66862e4256d2",
        "Source/Core/Session.swift",
        "//",
    ),
    (
        "square/okio",
        "0ad572ba4029cafea4c29c9749337ee68e8c5ed6",
        "okio/src/commonMain/kotlin/okio/Path.kt",
        "//",
    ),
    ("nvm-sh/nvm", "f31a1667db309181d917379ddd29ef496903fabb", "nvm.sh", "#"),
]
SUMMARY = re.compile(r"^[✗✓!] ")
WARM_UP = 2
LONGEST_START = 90
LONGEST_RUN = 30


class Output:
    def __init__(self, stream):
        self.fd = stream.fileno()
        self.unread = b""

    def summary(self, patience):
        end = time.monotonic() + patience
        while True:
            while b"\n" in self.unread:
                line, self.unread = self.unread.split(b"\n", 1)
                text = line.decode(errors="replace")
                if SUMMARY.match(text):
                    return time.monotonic(), text
            left = end - time.monotonic()
            if left <= 0 or not select.select([self.fd], [], [], left)[0]:
                return None
            more = os.read(self.fd, 65536)
            if not more:
                return None
            self.unread += more


def clone(name, commit, folder):
    if folder.exists():
        return
    folder.mkdir(parents=True)
    for args in (
        ["init", "-q"],
        ["fetch", "-q", "--depth=1", f"https://github.com/{name}", commit],
        ["checkout", "-q", "FETCH_HEAD"],
    ):
        subprocess.run(["git", "-C", folder, *args], check=True)


def measure(rasp, folder, path, comment, rounds, flags):
    original = path.read_bytes()
    env = dict(os.environ, NO_COLOR="1")
    command = [rasp, "watch", *flags]
    watch = subprocess.Popen(
        command, cwd=folder, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL
    )
    output = Output(watch.stdout)
    times = []
    try:
        output.summary(LONGEST_START)
        output.summary(LONGEST_START)
        for turn in range(rounds + WARM_UP):
            started = time.monotonic()
            path.write_bytes(original + f"{comment} edit {turn}\n".encode())
            found = output.summary(LONGEST_RUN)
            if found is None:
                raise SystemExit(f"{folder.name}: no summary")
            if turn >= WARM_UP:
                times.append((found[0] - started) * 1000)
            while output.summary(20 if turn == 0 else 1):
                pass
    finally:
        path.write_bytes(original)
        watch.send_signal(signal.SIGINT)
        watch.wait(10)
    return times


def main():
    parser = argparse.ArgumentParser(
        description="time from a save to the first summary of rasp watch"
    )
    parser.add_argument("rasp", type=Path)
    parser.add_argument(
        "folder", type=Path, help="where the repositories are or will be cloned"
    )
    parser.add_argument("--rounds", type=int, default=12)
    parser.add_argument(
        "--only", default="", help="names of repositories, separated by commas"
    )
    parser.add_argument("flags", nargs="*", help="flags for rasp watch, after --")
    args = parser.parse_args()
    only = set(filter(None, args.only.split(",")))
    print(f"{'repository':<24}{'median':>9}{'worst':>9}")
    for name, commit, file, comment in REPOS:
        if only and name.split("/")[1] not in only:
            continue
        folder = args.folder.resolve() / name.split("/")[1]
        clone(name, commit, folder)
        times = measure(
            args.rasp.resolve(), folder, folder / file, comment, args.rounds, args.flags
        )
        print(
            f"{name:<24}{statistics.median(times):>6.0f} ms{max(times):>6.0f} ms",
            flush=True,
        )


if __name__ == "__main__":
    main()
