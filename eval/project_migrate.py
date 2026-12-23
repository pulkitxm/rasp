"""Migrate the configs of public repositories to rasp and compare before and after."""

import argparse
import json
import os
import re
import shutil
import statistics
import subprocess
import tempfile
from pathlib import Path

import ci_times
import project_config
import project_survey as survey

SITE = survey.ROOT / "site/src/data/migrations.json"
LIMIT = 60
SHARED = re.compile(r"(?:^|/)(?:package\.json|pyproject\.toml|setup\.cfg|tox\.ini)$")
TOOLS = {
    "ESLint": r"(?:^|/)(?:\.eslintrc[^/]*|eslint\.config\.\w+|\.eslintignore)$|\"eslintConfig\": \{",
    "Black": r"\[tool\.black\]",
    "isort": r"(?:^|/)\.isort\.cfg$|^(?:\S*/)?(?:setup\.cfg|tox\.ini)\n[\s\S]*\[isort\]|\[tool\.isort\]",
    "Flake8": r"(?:^|/)\.flake8$|^(?:\S*/)?(?:setup\.cfg|tox\.ini)\n[\s\S]*\[flake8\]|\[tool\.flake8\]",
    "Husky": r"(?:^|/)\.husky/|\"husky\": \{",
    "lint-staged": r"(?:^|/)(?:\.lintstagedrc[^/]*|lint-staged\.config\.\w+)$|\"lint-staged\": \{",
    "simple-git-hooks": r"(?:^|/)\.simple-git-hooks\.\w+$|\"simple-git-hooks\": \{",
    "Lefthook": r"^\.?lefthook\.ya?ml$",
    "pre-commit": r"^\.pre-commit-config\.ya?ml$",
}
COMMANDS = [
    ["config", "migrate", "--remove-sources"],
    ["hooks", "migrate", "--remove-sources"],
]
HOOKS = re.compile(
    r"^\.husky/|^\.?lefthook\.ya?ml$|^\.pre-commit-config\.ya?ml$"
    r"|(?:^|/)(?:\.lintstagedrc|lint-staged\.config)"
)
NOTES = {
    "imported": re.compile(r"^\s+imported (.+)$", re.M),
    "left_out": re.compile(r"^\s+left out (.+)$", re.M),
    "not_imported": re.compile(r"^\s+not imported (.+)$", re.M),
    "kept": re.compile(r"^(?:note: )?kept (.+)$", re.M),
}
SHOWN = [
    "supabase-community/supabase-graphql-example",
    "yadm-dev/yadm",
    "matplotlib/viscm",
]


def snapshot(folder):
    out = {}
    for path in sorted(folder.rglob("*")):
        name = path.relative_to(folder).as_posix()
        if name.startswith((".git/", ".names")) or path.is_symlink():
            continue
        if path.is_file():
            out[name] = path.read_text(errors="replace")
    return out


def tools_in(files, nested=False):
    out = []
    for tool, pattern in TOOLS.items():
        for name, text in files.items():
            if not nested and "/" in name and not name.startswith(".husky/"):
                continue
            place = f"{name}\n{text}" if SHARED.search(name) else name
            if re.search(pattern, place):
                out.append(tool)
                break
    return out


def lines(text):
    return len(text.splitlines())


def difference(before, after):
    touched = {name for name in before | after if before.get(name) != after.get(name)}
    return {
        "removed": sorted(touched - after.keys()),
        "added": sorted(touched - before.keys()),
        "changed": sorted(touched & before.keys() & after.keys()),
        "lines": sum(lines(after.get(name, "")) for name in touched)
        - sum(lines(before.get(name, "")) for name in touched),
    }


def run(rasp, arguments, folder, home):
    env = {
        "PATH": "/usr/bin:/bin",
        "HOME": str(home),
        "RASP_OFFLINE": "1",
        "RASP_NO_CACHE": "1",
        "NO_COLOR": "1",
        "LANG": "C.UTF-8",
    }
    return subprocess.run(
        [str(rasp), *arguments],
        cwd=folder,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=LIMIT,
    )


def migrate(source, rasp):
    with tempfile.TemporaryDirectory() as box:
        folder = Path(box) / "project"
        shutil.copytree(source, folder, symlinks=True)
        before = snapshot(folder)
        said = []
        failed = None
        for arguments in COMMANDS:
            done = run(rasp, arguments, folder, box)
            if done.returncode < 0:
                raise ValueError(f"rasp {arguments[0]} crashed on {source.name}")
            if done.returncode > 0:
                last = done.stderr.strip().splitlines()[-1:]
                failed = " ".join(last).replace(f"{folder}/", "") or "no message"
            said.append(done.stdout + done.stderr)
        after = snapshot(folder)
        for arguments in COMMANDS:
            run(rasp, arguments, folder, box)
        settled = snapshot(folder) == after
        listed = run(rasp, ["hooks", "list"], folder, box)
    text = "\n".join(said)
    return {
        "gone": [tool for tool in tools_in(before) if tool not in tools_in(after)],
        "left": tools_in(after, nested=True),
        "failed": failed,
        **difference(before, after),
        "notes": {kind: rule.findall(text) for kind, rule in NOTES.items()},
        "said": text.splitlines(),
        "settled": settled,
        "hooks": listed.returncode,
        "before": before,
        "after": after,
    }


def sections(text):
    return re.split(r"(?m)^(?=\[)", text)


def json_part(value, other):
    if not isinstance(value, dict) or not isinstance(other, dict):
        return value
    out = {}
    for key, own in value.items():
        if own != other.get(key):
            found = json_part(own, other.get(key))
            if found != {} or own == {}:
                out[key] = found
    return out


def part(name, text, other):
    if name.endswith("package.json"):
        found = json_part(json.loads(text), json.loads(other))
        return json.dumps(found, indent=2, ensure_ascii=False) if found else ""
    known = sections(other)
    return "".join(own for own in sections(text) if own not in known).strip()


def shown(found):
    def side(own, other):
        names = found["removed"] + found["added"] + found["changed"]
        if own is found["before"]:
            names += [
                name
                for name in own
                if tools_in({name: own[name]}) and name not in names
            ]
        out = []
        for name in sorted(names):
            if name not in own:
                continue
            text = own[name].strip()
            if name in found["changed"]:
                text = part(name, own[name], other[name])
            if text:
                out.append({"name": name, "text": text})
        return out

    before, after = found["before"], found["after"]
    kept = [
        name
        for name in after
        if tools_in({name: after[name]}, nested=True) and name not in found["changed"]
    ]
    return {
        "before": side(before, after),
        "after": side(after, before),
        "kept": kept,
    }


def waiting(found):
    if "pre-commit" not in found["left"]:
        return []
    notes = [n for n in found["notes"]["kept"] if n.startswith(".pre-commit-config")]
    hooks = [hook for note in notes for hook in re.findall(r"`([^`]+)`", note)]
    if not hooks and not found["failed"] and "pre-commit" not in found["gone"]:
        raise ValueError(f"no reason why pre-commit stays: {found['notes']}")
    return hooks


def swapped(found):
    before, after = found["before"], found["after"]
    keys = ("lint-staged", "simple-git-hooks", "husky")
    manifest = json.loads(before.get("package.json") or "{}")
    hooks = [text for name, text in before.items() if HOOKS.search(name)]
    hooks.append(json.dumps([manifest.get(key) for key in keys]))
    return (
        "ESLint" in found["left"]
        and ".oxlintrc.json" not in after
        and "rasp lint" in after.get("rasp.toml", "")
        and any(re.search(r"\beslint\b(?![.-])", text) for text in hooks)
    )


def gone_from(row, gone, folder):
    packages = [name for name, tool in row["packages"].items() if tool in gone]
    lock = survey.read_json(folder / "package-lock.json")
    change = project_config.lock_change(lock, packages) if lock and packages else None
    return packages, change


def weight(rows):
    locks = [
        {
            "repo": row["repo"],
            "lines": row["lock"]["lines"],
            "gone": row["lock"]["lines_gone"],
        }
        for row in rows
        if row["lock"] and row["packages"]
    ]
    return {
        "repos": sum(
            bool(row["taken"] or row["packages"] or row["scripts"]) for row in rows
        ),
        "files": sum(len(names) for row in rows for names in row["taken"].values()),
        "file_repos": sum(bool(row["taken"]) for row in rows),
        "packages": sum(len(row["packages"]) for row in rows),
        "package_repos": sum(bool(row["packages"]) for row in rows),
        "scripts": sum(row["scripts"] for row in rows),
        "script_repos": sum(bool(row["scripts"]) for row in rows),
        "lock_repos": len(locks),
        "lock_median": statistics.median(lock["gone"] for lock in locks),
        "lock_most": max(locks, key=lambda lock: lock["gone"]),
    }


def collected(rows, migrations, files):
    out = []
    for row in rows:
        found = migrations.get(row["repo"])
        if not found:
            continue
        if not found["settled"] or found["hooks"] != 0:
            raise ValueError(f"{row['repo']} is not settled after the migration")
        gone = [tool for tool in found["gone"] if tool not in found["left"]]
        packages, lock = gone_from(row, gone, files / survey.slug(row["repo"]))
        out.append(
            {
                "repo": row["repo"],
                "commit": row["commit"],
                "gone": found["gone"],
                "left": found["left"],
                "waiting": waiting(found),
                "swapped": swapped(found),
                "failed": found["failed"],
                "files": len(found["added"]) - len(found["removed"]),
                "lines": found["lines"],
                "packages": len(packages),
                "lock_lines": lock["lines_gone"] if lock else None,
            }
        )
    return out


def check(rows, files):
    for row in rows:
        if survey.fetched(files / survey.slug(row["repo"])) != row["commit"]:
            raise ValueError(f"{row['repo']} is not fetched at {row['commit']}")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="reads what project_survey.py fetched; runs without node, so it runs no code of a project",
    )
    parser.add_argument("rasp", type=Path)
    args = parser.parse_args()
    rasp = args.rasp.resolve()
    version = run(rasp, ["--version"], survey.HOME, survey.HOME).stdout.split()[1]
    rows = survey.load()["repos"]
    files = survey.HOME / "files"
    check(rows, files)
    found = {}
    for row in rows:
        folder = files / survey.slug(row["repo"])
        if tools_in(snapshot(folder)):
            found[row["repo"]] = migrate(folder, rasp)
    (survey.HOME / "migrations.json").write_text(json.dumps(found, indent=1))
    data = {
        "rasp": version,
        "date": ci_times.today(),
        "survey": len(rows),
        "weight": weight(rows),
        "repos": collected(rows, found, files),
        "shown": [{"repo": name, **shown(found[name])} for name in SHOWN],
    }
    SITE.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
