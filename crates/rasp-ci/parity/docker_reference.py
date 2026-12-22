import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

MEMORY = 4 << 30
BATCH = 100


def is_dockerfile(name):
    lower = name.lower()
    return (
        lower in ("dockerfile", "containerfile")
        or lower.startswith("dockerfile.")
        or lower.endswith(".dockerfile")
    )


def dockerfiles(repo):
    found = []
    for root, folders, names in os.walk(repo):
        folders[:] = sorted(folder for folder in folders if folder != ".git")
        for name in names:
            path = os.path.join(root, name)
            if (
                is_dockerfile(name)
                and os.path.isfile(path)
                and not os.path.islink(path)
            ):
                found.append(os.path.relpath(path, repo))
    return sorted(found)


def environment(cache):
    home = str(cache / "home")
    return {"PATH": "/usr/bin:/bin", "HOME": home, "LC_ALL": "C.UTF-8"}


def hadolint(binary, repo, names, env):
    command = ["prlimit", f"--data={MEMORY}", "timeout", "120", binary]
    command += ["--format=json", "--no-color", "--", *names]
    done = subprocess.run(command, cwd=repo, capture_output=True, env=env, check=False)
    text = done.stdout.decode("utf-8", "replace")
    try:
        return json.loads(text[max(text.rfind("\n[") + 1, 0) :]), ""
    except ValueError:
        reason = done.stderr.decode("utf-8", "replace").strip()
        return None, (reason.splitlines() or [f"exit {done.returncode}"])[0]


def check(binary, repo, names, env):
    findings, reason = hadolint(binary, repo, names, env)
    if findings is None:
        if len(names) == 1:
            return {names[0]: {"crash": reason}}
        middle = len(names) // 2
        first = check(binary, repo, names[:middle], env)
        return first | check(binary, repo, names[middle:], env)
    result = {name: [] for name in names}
    for finding in findings:
        entry = [finding["code"], finding["line"], finding["column"], finding["level"]]
        result[finding["file"]].append(entry)
    return result


def reference(binary, repo, cache):
    target = cache / f"{repo.name}.json"
    names = dockerfiles(repo)
    known = json.loads(target.read_text()) if target.exists() else {}
    missing = [name for name in names if name not in known]
    if not missing:
        return len(names)
    env = environment(cache)
    for start in range(0, len(missing), BATCH):
        known |= check(binary, repo, missing[start : start + BATCH], env)
    target.write_text(json.dumps(known, sort_keys=True))
    return len(names)


def main():
    corpus = Path(sys.argv[1]).expanduser()
    cache = Path(sys.argv[2]).expanduser()
    binary = sys.argv[3] if len(sys.argv) > 3 else "~/parity/bin/hadolint"
    binary = os.path.expanduser(binary)
    (cache / "home").mkdir(parents=True, exist_ok=True)
    repos = sorted(repo for repo in corpus.iterdir() if (repo / ".done").exists())
    with ThreadPoolExecutor(2) as pool:
        counts = list(pool.map(lambda repo: reference(binary, repo, cache), repos))
    used = sum(1 for count in counts if count)
    print(f"{sum(counts)} files in {used} repositories")


if __name__ == "__main__":
    main()
