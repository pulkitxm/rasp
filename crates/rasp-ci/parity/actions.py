import argparse
import collections
import json
import os
import pathlib
import subprocess
from concurrent.futures import ThreadPoolExecutor


def workflows(corpus):
    for repository in sorted(corpus.iterdir()):
        folder = repository / ".github" / "workflows"
        if not (repository / ".commit").exists() or not folder.is_dir():
            continue
        for path in sorted(folder.iterdir()):
            if (
                path.suffix in (".yml", ".yaml")
                and path.is_file()
                and not path.is_symlink()
            ):
                yield f"{repository}\t{path.relative_to(repository)}"


def reference(actionlint, shellcheck, key):
    root, path = key.split("\t")
    command = [
        actionlint,
        "-format",
        "{{json .}}",
        "-no-color",
        "-pyflakes=",
        f"-shellcheck={shellcheck}",
        path,
    ]
    result = subprocess.run(
        command, cwd=root, capture_output=True, timeout=120, check=False
    )
    if result.returncode not in (0, 1):
        return [[0, 0, "error", result.stderr.decode(errors="replace").strip(), 0]]
    found = json.loads(result.stdout or b"[]")
    return [
        [e["line"], e["column"], e["kind"], e["message"], e["end_column"]]
        for e in found
    ]


def load_reference(args, keys):
    cache = {}
    if args.cache.exists():
        with args.cache.open() as lines:
            cache = dict(json.loads(line) for line in lines)
    missing = [key for key in keys if key not in cache]
    with args.cache.open("a") as out, ThreadPoolExecutor(args.jobs) as pool:
        for key, found in zip(
            missing,
            pool.map(lambda k: reference(args.actionlint, args.shellcheck, k), missing),
        ):
            cache[key] = found
            out.write(json.dumps([key, found]) + "\n")
    return cache


def ours(args, keys):
    environment = dict(os.environ)
    if args.shellcheck:
        environment["SHELLCHECK"] = args.shellcheck

    def run(chunk):
        result = subprocess.run(
            [args.ours],
            input="\n".join(chunk).encode(),
            capture_output=True,
            env=environment,
            timeout=3000,
            check=False,
        )
        if result.returncode:
            raise SystemExit(result.stderr.decode(errors="replace"))
        return [json.loads(line) for line in result.stdout.splitlines()]

    chunks = [keys[at :: args.jobs] for at in range(args.jobs)]
    with ThreadPoolExecutor(args.jobs) as pool:
        return dict(item for chunk in pool.map(run, chunks) for item in chunk)


def within_reruns(args, key, want, got):
    ours = {tuple(item) for item in got}
    always = {tuple(item) for item in want}
    sometimes = set(always)
    for _ in range(args.reruns):
        rerun = reference(args.actionlint, args.shellcheck, key)
        if rerun == got:
            return True
        always &= {tuple(item) for item in rerun}
        sometimes |= {tuple(item) for item in rerun}
    return len(want) == len(got) and always <= ours <= sometimes


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("corpus", type=pathlib.Path)
    parser.add_argument("--actionlint", required=True)
    parser.add_argument("--shellcheck", default="")
    parser.add_argument("--ours", required=True)
    parser.add_argument("--cache", type=pathlib.Path, required=True)
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument("--reruns", type=int, default=40)
    parser.add_argument("--show", type=int, default=20)
    args = parser.parse_args()
    args.corpus = args.corpus.resolve()
    keys = list(workflows(args.corpus))
    expected = load_reference(args, keys)
    actual = ours(args, keys)
    findings = collections.Counter()
    causes = collections.defaultdict(list)
    different = 0
    unstable = []
    for key in keys:
        want, got = expected[key], actual[key]
        findings.update(item[2] for item in want)
        if want == got:
            continue
        if within_reruns(args, key, want, got):
            unstable.append(key)
            continue
        different += 1
        for sign, only, other in (("missing", want, got), ("extra", got, want)):
            for item in only:
                if item not in other:
                    causes[f"{sign} {item[2]}"].append((key, item))
    identical = len(keys) - different - len(unstable)
    print(
        f"files {len(keys)}, identical {identical}, explained by reruns of the reference {len(unstable)}, different {different}"
    )
    for key in unstable:
        print(
            "   unstable reference:",
            key.replace("\t", "/").removeprefix(f"{args.corpus}/"),
        )
    print("findings", sum(findings.values()), dict(findings.most_common()))
    for cause, items in sorted(causes.items(), key=lambda cause: -len(cause[1])):
        print(f"\n{cause}: {len(items)}")
        for key, item in items[: args.show]:
            print("  ", key.replace("\t", "/").removeprefix(f"{args.corpus}/"), item)
    raise SystemExit(bool(different))


if __name__ == "__main__":
    main()
