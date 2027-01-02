import argparse
import collections
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

PROJECTS = Path(__file__).with_name("php_lint.toml")
CONFIGS = [
    f"mago{dist}.{ending}"
    for dist in ("", ".dist")
    for ending in ("toml", "yaml", "yml", "json")
]
INTEGRATIONS = [
    "psl",
    "guzzle",
    "monolog",
    "carbon",
    "amphp",
    "reactphp",
    "symfony",
    "laravel",
    "tempest",
    "neutomic",
    "spiral",
    "cakephp",
    "yii",
    "laminas",
    "cycle",
    "doctrine",
    "wordpress",
    "drupal",
    "magento",
    "phpunit",
    "pest",
    "behat",
    "codeception",
    "phpspec",
]
KEPT = {".gitignore", "composer.json", "composer.lock", "defaults.toml", *CONFIGS}
SHOWN = 20
MEASURE = """
import json, os, sys, time
start = time.monotonic()
pid = os.posix_spawnp(sys.argv[2], sys.argv[2:], os.environ)
_, status, usage = os.wait4(pid, 0)
wall = time.monotonic() - start
with open(sys.argv[1], "w") as file:
    json.dump({
        "code": os.waitstatus_to_exitcode(status),
        "wall": wall,
        "cpu": usage.ru_utime + usage.ru_stime,
        "peak": usage.ru_maxrss / 1024,
    }, file)
"""


OLDER_PHP = "Your composer.json allows PHP "


def fetch(project, folder):
    folder.mkdir(parents=True)
    git = ["git", "-C", str(folder)]
    subprocess.run([*git, "init", "-q"], check=True)
    url = f"https://github.com/{project['name']}"
    for wait in (5, 20, 60, 0):
        done = subprocess.run(
            [*git, "fetch", "-q", "--depth", "1", url, project["commit"]]
        )
        if done.returncode == 0:
            break
        time.sleep(wait)
    else:
        raise SystemExit(f"cannot fetch {project['name']}")
    subprocess.run([*git, "checkout", "-q", "FETCH_HEAD"], check=True)
    for path in folder.rglob("*"):
        if ".git" in path.relative_to(folder).parts or path.is_dir():
            continue
        if path.suffix != ".php" and path.name not in KEPT:
            path.unlink()


def every_rule(mago, folder):
    done = subprocess.run(
        [mago, "lint", "--pedantic", "--list-rules", "--json"],
        cwd=folder,
        capture_output=True,
        check=True,
    )
    codes = sorted(rule["code"] for rule in json.loads(done.stdout))
    names = ", ".join(json.dumps(name) for name in INTEGRATIONS)
    lines = ["[linter]", f"integrations = [{names}]", "", "[linter.rules]"]
    lines += [f"{code} = {{ enabled = true }}" for code in codes]
    return "\n".join(lines) + "\n"


def with_a_worker(folder, worker):
    subprocess.run(
        ["composer", "install", "-q", "--no-interaction", "--no-scripts"],
        cwd=folder,
        check=True,
    )
    config = folder / "mago.toml"
    command = json.dumps(["php", worker])
    config.write_text(
        f"{config.read_text()}\n[extension-hosts.php]\ncommand = {command}\n"
    )


def run(rasp, mago, folder, *arguments):
    with (
        tempfile.TemporaryDirectory() as cache,
        tempfile.TemporaryFile() as out,
        tempfile.TemporaryFile() as err,
    ):
        env = {
            **os.environ,
            "XDG_CACHE_HOME": cache,
        }
        env.pop("GITHUB_ACTIONS", None)
        env.pop("RASP_MAGO", None)
        if mago:
            env["RASP_MAGO"] = str(mago)
        measured = Path(cache) / "measured.json"
        command = [rasp, "lint", *arguments, "."]
        subprocess.run(
            [sys.executable, "-c", MEASURE, measured, *command],
            cwd=folder,
            env=env,
            stdout=out,
            stderr=err,
            check=True,
        )
        out.seek(0)
        err.seek(0)
        return {
            **json.loads(measured.read_text()),
            "stdout": out.read(),
            "stderr": err.read().decode(errors="replace"),
        }


def findings(done):
    try:
        report = json.loads(done["stdout"])
    except json.JSONDecodeError:
        raise SystemExit(f"no report, code {done['code']}: {done['stderr'][-3000:]}")
    return collections.Counter(
        json.dumps(one, sort_keys=True)
        for one in report["diagnostics"]
        if OLDER_PHP not in one.get("message", "")
    )


def texts(folder):
    return {
        str(path.relative_to(folder)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in sorted(folder.rglob("*"))
        if path.is_file()
        and not path.is_symlink()
        and ".git" not in path.relative_to(folder).parts
    }


def fastest(runs):
    return {
        name: round(min(one[name] for one in runs), 3)
        for name in ("wall", "cpu", "peak")
    }


def compare(before, after, mago, folder, repeat):
    old_runs, new_runs = [], []
    for _ in range(repeat):
        old_runs.append(run(before, mago, folder, "--output-format", "json"))
        new_runs.append(run(after, None, folder, "--output-format", "json"))
    old, new = findings(old_runs[0]), findings(new_runs[0])
    missing, added = old - new, new - old
    result = {
        "files": sum(1 for _ in folder.rglob("*.php")),
        "findings": old.total(),
        "rules": sorted({json.loads(one)["rule"] for one in old}),
        "missing": missing.total(),
        "added": added.total(),
        "examples": [f"- {one}" for one in list(missing)[:SHOWN]]
        + [f"+ {one}" for one in list(added)[:SHOWN]],
        "codes": [old_runs[0]["code"], new_runs[0]["code"]],
        "said": [old_runs[0]["stderr"][-3000:], new_runs[0]["stderr"][-3000:]],
        "before": fastest(old_runs),
        "after": fastest(new_runs),
    }
    original = texts(folder)
    fixed = []
    for name, rasp, program in (("before", before, mago), ("after", after, None)):
        copy = folder.with_name(f"{folder.name}-{name}")
        shutil.copytree(folder, copy, symlinks=True)
        done = run(rasp, program, copy, "--fix")
        fixed.append((texts(copy), done))
        shutil.rmtree(copy)
    (old_texts, old_fix), (new_texts, new_fix) = fixed
    result["fixed"] = sum(
        1 for path, text in old_texts.items() if original.get(path) != text
    )
    result["fixed_differently"] = sorted(
        path
        for path in old_texts.keys() | new_texts.keys()
        if old_texts.get(path) != new_texts.get(path)
    )
    result["fix_codes"] = [old_fix["code"], new_fix["code"]]
    result["fix_before"], result["fix_after"] = fastest([old_fix]), fastest([new_fix])
    return result


def is_same(result):
    return (
        not result["missing"]
        and not result["added"]
        and not result["fixed_differently"]
        and result["codes"][0] == result["codes"][1]
        and result["fix_codes"][0] == result["fix_codes"][1]
        and 2 not in result["codes"]
    )


def table(results):
    lines = [
        "| project | config | files | findings | rules | missing | added | fixed files | fixed differently | exit codes | seconds before, after | CPU seconds before, after | MiB before, after |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for one in results:
        before, after = one["before"], one["after"]
        cells = [
            one["project"],
            one["config"],
            one["files"],
            one["findings"],
            len(one["rules"]),
            one["missing"],
            one["added"],
            one["fixed"],
            len(one["fixed_differently"]),
            f"{one['codes']} {one['fix_codes']}",
            f"{before['wall']:.2f}, {after['wall']:.2f}",
            f"{before['cpu']:.2f}, {after['cpu']:.2f}",
            f"{before['peak']:.0f}, {after['peak']:.0f}",
        ]
        lines.append("| " + " | ".join(str(cell) for cell in cells) + " |")
    total = {
        name: sum(one[name] for one in results)
        for name in ("files", "findings", "missing", "added", "fixed")
    }
    total["fixed differently"] = sum(len(one["fixed_differently"]) for one in results)
    for name in ("wall", "cpu"):
        total[f"{name} before"] = round(sum(one["before"][name] for one in results), 2)
        total[f"{name} after"] = round(sum(one["after"][name] for one in results), 2)
    total["rules"] = len({rule for one in results for rule in one["rules"]})
    lines += ["", ", ".join(f"{name}: {count}" for name, count in total.items())]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--before", type=Path, required=True)
    parser.add_argument("--after", type=Path, required=True)
    parser.add_argument("--mago", type=Path, required=True)
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--only", action="append", default=[])
    parser.add_argument("--repeat", type=int, default=3)
    options = parser.parse_args()
    before, after, mago = (
        path.resolve() for path in (options.before, options.after, options.mago)
    )
    projects = tomllib.loads(PROJECTS.read_text())["project"]
    results = []
    for project in projects:
        if options.only and project["name"] not in options.only:
            continue
        folder = options.work.resolve() / project["name"].replace("/", "__")
        fetch(project, folder)
        for part in project.get("shared", []):
            fetch(part, folder / part["path"])
        configs = ["own", "every rule"]
        if "worker" in project:
            configs.insert(1, "own and a worker")
        for config in configs:
            if config == "own and a worker":
                with_a_worker(folder, project["worker"])
            if config == "every rule":
                for name in CONFIGS:
                    (folder / name).unlink(missing_ok=True)
                (folder / "mago.toml").write_text(every_rule(mago, folder))
            result = compare(
                before, after, mago, folder, options.repeat if config == "own" else 1
            )
            if config == "own and a worker" and not any(
                "mago-sdk-test" in rule for rule in result["rules"]
            ):
                raise SystemExit("the worker reported nothing")
            results.append({"project": project["name"], "config": config, **result})
            state = "same" if is_same(result) else "DIFFERENT"
            print(
                f"{project['name']} ({config}): {state}, {result['findings']} findings",
                flush=True,
            )
            if not is_same(result):
                print(json.dumps(result, indent=1)[:12000], flush=True)
        shutil.rmtree(folder)
    options.report.write_text(json.dumps(results, indent=1) + "\n")
    print(table(results))
    return 0 if results and all(is_same(one) for one in results) else 1


if __name__ == "__main__":
    sys.exit(main())
