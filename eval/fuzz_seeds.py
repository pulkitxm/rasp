import argparse
import concurrent.futures
import os
import pathlib
import subprocess
import sys
import tomllib

SUITES = {
    "prettier/prettier": "de63a37cbfc6ed3f87ab56848080846e0c28670c",
    "astral-sh/ruff": "347e3cad77b516f71a54368f41f4488f5d70ce34",
    "oxc-project/oxc": "3a37c6d4f39e369d771c836ffe8a701adeffb2c6",
    "sqlfluff/sqlfluff": "d3fcf2656efaa7b8bd2efe1f3796bde0d5fe2f4b",
    "bufbuild/buf": "70917f2f03beb83c875b76ec8250dbc930a4f6cf",
    "rust-lang/rustfmt": "79acf688f6ac68105a16cfe65d50a9db9274e460",
    "llvm/llvm-project": "4cbb068cdf15998842d5908c4d2867e3feaebb98",
}
PARTS = {"llvm/llvm-project": ["clang/test"]}


def git(folder, *args):
    subprocess.run(
        ["git", "-C", folder, *args],
        check=True,
        timeout=900,
        env={**os.environ, "GIT_LFS_SKIP_SMUDGE": "1"},
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )


def fetch(folder, name, commit):
    target = folder / name.replace("/", "__")
    ready = target / ".git" / "ready"
    if ready.exists() and ready.read_text(encoding="utf-8") == commit:
        return
    target.mkdir(parents=True, exist_ok=True)
    git(target, "init", "-q")
    url = f"https://github.com/{name}"
    git(target, "config", "remote.origin.url", url)
    partial = []
    if name in PARTS:
        git(target, "config", "remote.origin.promisor", "true")
        git(target, "sparse-checkout", "set", *PARTS[name])
        partial = ["--filter=blob:none"]
    git(target, "fetch", "-q", "--depth=1", *partial, "origin", commit)
    git(target, "checkout", "-q", "--force", "--detach", commit)
    ready.write_text(commit, encoding="utf-8")


def choose(repos, count):
    languages = {}
    for repo in repos:
        languages.setdefault(repo["language"], []).append(
            (repo["name"], repo["commit"])
        )
    chosen = []
    while len(chosen) < count and any(languages.values()):
        for waiting in languages.values():
            if waiting and len(chosen) < count:
                chosen.append(waiting.pop(0))
    return chosen


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--repos", type=int, default=100)
    options = parser.parse_args()
    listed = pathlib.Path(__file__).with_name("repos.toml")
    repos = tomllib.loads(listed.read_text(encoding="utf-8"))["repo"]
    jobs = [*SUITES.items(), *choose(repos, options.repos)]
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        waiting = {pool.submit(fetch, options.folder, *job): job[0] for job in jobs}
        for done in concurrent.futures.as_completed(waiting):
            error = done.exception()
            if error:
                failed += 1
                detail = (getattr(error, "stderr", None) or b"").decode(
                    errors="replace"
                )
                print(f"{waiting[done]}: {error} {detail}", file=sys.stderr)
    print(f"{len(jobs) - failed} of {len(jobs)} repos are ready")
    return 1 if failed * 20 > len(jobs) else 0


if __name__ == "__main__":
    sys.exit(main())
