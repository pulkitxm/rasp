import argparse
import hashlib
import json
import os
import posixpath
import re
import shutil
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import ci_steps
import project_config
import public_sweeps

ROOT = Path(__file__).resolve().parent.parent
HOME = Path(os.environ.get("RASP_SURVEY_HOME", ROOT / "eval/results/survey"))
LIMIT = 90
WANTED = re.compile(
    r"^(?:\.github/(?:workflows/[^/]+\.ya?ml|actions/.+/action\.ya?ml|dependabot\.yml)"
    r"|(?:.+/)?(?:package\.json|\.editorconfig|\.prettier[^/]*|prettier\.config\.\w+"
    r"|\.eslint[^/]*|eslint\.config\.\w+|biome\.jsonc?|\.oxlintrc\.json|dprint\.json"
    r"|\.stylelint[^/]*|\.pre-commit-config\.ya?ml|lefthook\.ya?ml|\.lefthook\.ya?ml"
    r"|\.lintstagedrc[^/]*|lint-staged\.config\.\w+|pyproject\.toml|setup\.cfg|tox\.ini"
    r"|\.flake8|\.isort\.cfg|\.?ruff\.toml|\.shellcheckrc|\.hadolint\.ya?ml"
    r"|\.codespellrc|\.?_?typos\.toml|\.?cspell\.(?:json|ya?ml)|knip\.jsonc?"
    r"|\.clang-(?:format|tidy)|\.rubocop\.yml|\.golangci\.ya?ml|\.markdownlint[^/]*"
    r"|\.tflint\.hcl|\.swiftlint\.yml|rustfmt\.toml|\.rustfmt\.toml|clippy\.toml"
    r"|checkstyle\.xml|requirements[^/]*\.txt)"
    r"|(?:package-lock\.json|yarn\.lock|pnpm-lock\.yaml|poetry\.lock|uv\.lock|Makefile"
    r"|justfile)|\.husky/[^/_]+)$"
)
SKIPPED = re.compile(r"(?:^|/)(?:node_modules|vendor|third_party|testdata|fixtures?)/")


def slug(repo):
    return repo.lower().replace("/", "__")


def choose(rows, size):
    def place(row):
        return hashlib.sha256(row["repo"].lower().encode()).hexdigest()

    known = {row["repo"].lower(): row for row in rows if row.get("commit")}
    return sorted(known.values(), key=place)[:size]


def plan(sources, size):
    chosen = {}
    for sweep, (rows, _) in sources.items():
        for row in choose(public_sweeps.latest(rows), size):
            chosen.setdefault(
                row["repo"].lower(),
                {"repo": row["repo"], "commit": row["commit"], "sweep": sweep},
            )
    return list(chosen.values())


def git(folder, *args, **more):
    env = {**os.environ, "GIT_TERMINAL_PROMPT": "0", "GIT_LFS_SKIP_SMUDGE": "1"}
    return subprocess.run(
        ["git", "-c", "core.hooksPath=/dev/null", *args],
        cwd=folder,
        env=env,
        check=True,
        capture_output=True,
        timeout=LIMIT,
        **more,
    )


def wanted(names):
    return [name for name in names if WANTED.match(name) and not SKIPPED.search(name)]


def fetched(folder):
    path = folder / ".git/FETCH_HEAD"
    return path.read_text().split()[0] if path.exists() else None


def load():
    return json.loads((HOME / "report.json").read_text())


def fetch(entry):
    folder = HOME / "files" / slug(entry["repo"])
    listing = folder / ".names"
    if listing.exists() and fetched(folder) == entry["commit"]:
        return None
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True, exist_ok=True)
    try:
        git(folder, "init", "-q")
        url = f"https://github.com/{entry['repo']}"
        git(folder, "config", "remote.origin.url", url)
        git(
            folder,
            *("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin"),
            entry["commit"],
        )
        names = git(folder, "ls-tree", "-r", "-z", "--name-only", "FETCH_HEAD").stdout
        names = names.decode(errors="surrogateescape").split("\0")[:-1]
        files = wanted(names)
        if files:
            text = "\0".join(files).encode(errors="surrogateescape")
            git(
                folder,
                *("checkout", "-q", "FETCH_HEAD", "--pathspec-from-file=-"),
                "--pathspec-file-nul",
                input=text,
            )
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        said = getattr(error, "stderr", None) or b"stopped"
        return entry["repo"], said.decode(errors="replace").strip()[-160:]
    listing.write_text(json.dumps(names))
    return None


def read_json(path):
    try:
        found = json.loads(path.read_text(errors="replace"))
    except (OSError, json.JSONDecodeError):
        return {}
    return found if isinstance(found, dict) else {}


def read_yaml(path):
    import yaml

    try:
        return yaml.load(path.read_text(errors="replace"), Loader=yaml.BaseLoader)
    except (OSError, yaml.YAMLError):
        return None


def scripts_of(manifest):
    found = manifest.get("scripts")
    if not isinstance(found, dict):
        return {}
    return {name: text for name, text in found.items() if isinstance(text, str)}


def steps_of(action):
    runs = action.get("runs") if isinstance(action, dict) else None
    steps = runs.get("steps") if isinstance(runs, dict) else None
    return [step for step in steps or [] if isinstance(step, dict)]


def examine(folder):
    names = json.loads((folder / ".names").read_text())
    names = [name for name in names if not SKIPPED.search(name)]
    manifests = {
        posixpath.dirname(name) or ".": read_json(folder / name)
        for name in names
        if posixpath.basename(name) == "package.json"
    }
    scripts = {place: scripts_of(found) for place, found in manifests.items()}
    hooks = ci_steps.hook_tools(read_yaml(folder / ".pre-commit-config.yaml"))
    actions = {
        posixpath.dirname(name): steps_of(read_yaml(folder / name))
        for name in names
        if posixpath.basename(name) in ("action.yml", "action.yaml")
        and (folder / name).exists()
    }
    actions = {place: steps for place, steps in actions.items() if steps}
    jobs = {}
    unread = []
    for path in sorted((folder / ".github/workflows").glob("*.y*ml")):
        workflow = read_yaml(path)
        if not isinstance(workflow, dict):
            unread.append(path.name)
            continue
        for name, job in ci_steps.workflow_report(
            workflow, scripts, hooks, actions
        ).items():
            jobs[f"{path.name}#{name}"] = job
    taken = project_config.config_files(names)
    packages = {}
    for manifest in manifests.values():
        packages.update(project_config.dependencies(manifest))
    calls = sum(
        any(map(ci_steps.tool_of, ci_steps.split(text)))
        for own in scripts.values()
        for text in own.values()
    )
    lock = read_json(folder / "package-lock.json")
    return {
        "jobs": jobs,
        "unread": unread,
        "taken": taken,
        "packages": packages,
        "scripts": calls,
        "lock": project_config.lock_change(lock, packages) if lock else None,
    }


def report(entries):
    out = []
    missing = []
    for entry in entries:
        folder = HOME / "files" / slug(entry["repo"])
        if (folder / ".names").exists() and fetched(folder) == entry["commit"]:
            out.append({**entry, **examine(folder)})
        else:
            missing.append(entry["repo"])
    return {"repos": out, "missing": missing}


def main():
    parser = argparse.ArgumentParser(
        description="Fetch the workflows and config files of public repositories",
        epilog="everything is written below RASP_SURVEY_HOME; report needs PyYAML",
    )
    parser.add_argument("step", choices=["plan", "fetch", "report"])
    parser.add_argument("--size", type=int, default=40)
    parser.add_argument("--sweeps", type=Path)
    parser.add_argument("--jobs", type=int, default=8)
    args = parser.parse_args()
    listed = HOME / "plan.json"
    if args.step == "plan":
        HOME.mkdir(parents=True, exist_ok=True)
        entries = plan(public_sweeps.load(args.sweeps), args.size)
        listed.write_text(json.dumps(entries, indent=1))
        print(len(entries), "repositories")
        return
    if args.step == "report":
        found = report(json.loads(listed.read_text()))
        (HOME / "report.json").write_text(json.dumps(found, indent=1))
        print(len(found["repos"]), "repositories, missing:", *found["missing"])
        return
    with ThreadPoolExecutor(args.jobs) as pool:
        for failed in pool.map(fetch, json.loads(listed.read_text())):
            if failed:
                print(*failed, flush=True)


if __name__ == "__main__":
    main()
