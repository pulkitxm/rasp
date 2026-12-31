import argparse
import concurrent.futures
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "fix_effects"))

import checks
import effects as fixes

DOTS = re.compile(r"\.{2,}")
NOISE = re.compile(
    r"\x1b\[[0-9;]*m|\(?\b\d+(?:\.\d+)?\s*(?:ms|s|µs|ns|seconds?|minutes?|m\d+s)\b\)?"
    r"|0x[0-9a-f]+|/tmp/\S+|\b\d\d:\d\d(?::\d\d)?(?:\.\d+)?\b|\bpid[ =]\d+|\bgoroutine \d+|\bprocess \[\d+\]"
    r"|\bduration_ms [\d.]+|/\S+/_logs/\S+"
    r"|\s+[\d,.]+\s.*\d;\d+\s.*$|\b[0-9a-f]{12,16}\b"
    r"|\(node:\d+\)|\"(?:\w*[tT]ime|pid|start|end|duration)\":[\d.]+"
    r"|-{5,}|(?<=' )\(\d+\)(?= panicked)"
    r"|\b127\.0\.0\.1:\d+|#\d+\]|\b[\d.]+ (?:runs|tests|assertions)/s\b"
)
CHANGES = (
    "source",
    "config",
    "lock",
    "outside",
    "environment",
    "setting",
    "tool",
    "own file",
    "stopped",
    "two at once",
    "left behind",
)
SOURCES = {
    "py": ("*.py", "\ndef broken(:\n"),
    "js": ("*.[jt]s", "\nfunction broken( {\n"),
    "go": ("*.go", "\nfunc broken( {\n"),
    "rs": ("src/**/*.rs", "\nfn broken( {\n"),
    "rb": ("lib/**/*.rb", "\ndef broken(\n"),
}
CONFIGS = {
    "py": ["pyproject.toml", "setup.cfg", "setup.py", "tox.ini"],
    "js": ["package.json"],
    "go": ["go.mod"],
    "rs": ["Cargo.toml"],
    "rb": ["Gemfile", "Rakefile", "*.gemspec"],
}
LOCKS = ["package-lock.json", "yarn.lock", "pnpm-lock.yaml", "go.sum", "Cargo.lock"]
LOCKS += ["uv.lock", "poetry.lock", "Gemfile.lock"]
SETTINGS = {
    "py": ("PYTHONWARNINGS", "error"),
    "js": ("NODE_OPTIONS", "--no-such-option"),
    "go": ("GOFLAGS", "-no-such-flag"),
    "rs": ("RUSTFLAGS", "--no-such-flag"),
    "rb": ("RUBYOPT", "-rno_such_file"),
}
TOOL = {"py": "python", "js": "node", "go": "go", "rs": "cargo", "rb": "ruby"}
READING = {
    "py": 'import os\n\nassert os.environ.get("BATTLE_MODE", "good") == "good"\n',
    "js": 'if ((process.env.BATTLE_MODE ?? "good") !== "good") process.exit(1);\n',
    "go": 'package main\n\nimport "os"\n\nfunc main() {\n\tif os.Getenv("BATTLE_MODE") == "bad" {\n\t\tos.Exit(1)\n\t}\n}\n',
    "rs": 'fn main() {\n    assert_ne!(std::env::var("BATTLE_MODE").as_deref(), Ok("bad"));\n}\n',
    "rb": 'exit(1) if ENV["BATTLE_MODE"] == "bad"\n',
}
READER = {
    "py": ("battle_reads.py", "python battle_reads.py"),
    "js": ("battle_reads.cjs", "node battle_reads.cjs"),
    "go": ("battle_reads/main.go", "go run ./battle_reads"),
    "rs": (
        "battle_reads.rs",
        'rustc -o "$TMPDIR/reads" battle_reads.rs && "$TMPDIR/reads"',
    ),
    "rb": ("battle_reads.rb", "ruby battle_reads.rb"),
}


def commands(kind, home):
    if kind == "py":
        found = {
            "test": "python -m pytest -q --timeout=60 --no-cov -p no:cacheprovider -p no:randomly"
        }
        package = checks.package_of(home)
        if package:
            found["types"] = f"python -m mypy --cache-dir /dev/null {package}"
            pyright = home.parent.parent / "tools/node_modules/.bin/pyright"
            found["pyright"] = f"{pyright} {package}"
            settings = home / "pyproject.toml"
            is_set_up = settings.exists() and "[tool.pyright" in settings.read_text()
            if is_set_up or (home / "pyrightconfig.json").exists():
                found["pyright"] = str(pyright)
        return found
    if kind == "js":
        manifest = json.loads((home / "package.json").read_text())
        command = [str(part) for part in checks.node_command(home, manifest)]
        own = f"{home}/"
        found = {"test": " ".join(part.replace(own, "") for part in command)}
        if (home / "tsconfig.json").exists():
            found["types"] = "node_modules/.bin/tsc --noEmit -p ."
        return found
    if kind == "go":
        return {
            "test": "go test ./...",
            "types": "go vet ./...",
            "build": "go build ./...",
        }
    if kind == "rs":
        return {
            "test": "cargo test --no-fail-fast",
            "types": "cargo check --all-targets",
        }
    if (home / "spec").is_dir():
        return {"test": "rspec --no-profile --order defined -I lib -I spec"}
    return {
        "test": "ruby -I lib -I test -e 'ARGV.each { |n| require File.expand_path(n) }' $(git ls-files 'test/*_test.rb' 'test/**/*_test.rb' 'test/test_*.rb' 'test/**/test_*.rb' | sort -u)"
    }


def configuration(tasks, inputs=None, more=""):
    text = ""
    for name, command in tasks.items():
        text += f"[tasks.{name}]\nrun = {json.dumps(command)}\n"
        text += f"inputs = {json.dumps(inputs)}\n" if inputs else "cache = true\n"
        text += "\n"
    names = json.dumps(list(tasks))
    return f"{text}[pipelines.ci]\ntasks = {names}\nfail_fast = false\nparallel = 1\n{more}"


def environment(kind, folder):
    if kind == "py":
        path = f"{folder}/bin:{os.environ['PATH']}"
        return {
            "PATH": path,
            "VIRTUAL_ENV": str(folder),
            "PYTHONDONTWRITEBYTECODE": "1",
        }
    if kind == "rb":
        gems = folder / "gems"
        path = f"{gems}/bin:{os.environ['PATH']}"
        return {"GEM_PATH": str(gems), "GEM_HOME": str(gems), "PATH": path, "SEED": "1"}
    return {"CARGO_TERM_COLOR": "never"}


def plain(line):
    line = " ".join(NOISE.sub("#", DOTS.sub("", line)).split())
    is_json = line.startswith('{"')
    return ",".join(sorted(re.split(r"[][{},]+", line))) if is_json else line


def text_of(text):
    return Counter(filter(None, map(plain, text.splitlines())))


class Project:
    def __init__(self, kind, name, home, folder, rasp, seconds):
        self.kind, self.name, self.home, self.rasp = kind, name, home, rasp
        self.seconds = seconds
        self.scratch = Path(tempfile.mkdtemp(prefix="local-ci-"))
        self.env = {
            **environment(kind, folder),
            "TMPDIR": str(self.scratch),
            "RASP_NO_CACHE": "",
            "RASP_CACHE_DIR": str(self.scratch / "cache"),
        }
        self.env.pop("RASP_NO_CACHE")

    def direct(self, command, **more):
        code, out, err = fixes.run(
            ["sh", "-c", command], self.home, self.seconds, **{**self.env, **more}
        )
        return code, text_of(out + err)

    def child(self, *arguments, **more):
        environment = {
            **os.environ,
            "RASP_NO_DAEMON": "1",
            "NO_COLOR": "1",
            "CI": "true",
        }
        environment |= {**self.env, **more}
        environment.pop("RASP_NO_CACHE", None)
        environment.pop("GITHUB_ACTIONS", None)
        return subprocess.Popen(
            [self.rasp, *arguments],
            cwd=self.home,
            env=environment,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )

    def ci(self, report="report", wait=True, **more):
        path = self.scratch / f"{report}.json"
        path.unlink(missing_ok=True)
        child = self.child("ci", "--report", f"json={path}", **more)
        if not wait:
            return child, path
        return self.finish(child, path)

    def finish(self, child, path):
        try:
            said, _ = child.communicate(timeout=self.seconds * 3)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
            return "timeout", {}, ""
        tasks = json.loads(path.read_text())["tasks"] if path.exists() else []
        return (
            child.returncode,
            {task["id"]: task for task in tasks},
            said.decode("utf-8", "replace"),
        )

    def write(self, text):
        (self.home / "rasp.toml").write_text(text)


def mutate(path, extra):
    path.write_bytes(path.read_bytes() + extra.encode())


def first_file(home, pattern):
    listed = fixes.git(
        home, "ls-files", "-z", "--", f":(glob){pattern}", f":(glob)**/{pattern}"
    )
    names = [name for name in listed.split("\0") if name and (home / name).is_file()]
    return home / names[0] if names else None


def scenario(project, change, command):
    kind, home = project.kind, project.home
    outside = home.parent / f"{home.name}.outside"
    tasks, inputs, extra = {"probe": command}, None, {}
    if change == "outside":
        outside.write_text("good\n")
        tasks = {"probe": f"{command} && grep -q good ../{outside.name}"}
        inputs = ["**", f"../{outside.name}"]
    if change == "environment":
        name, reads = READER[kind]
        (home / name).parent.mkdir(exist_ok=True)
        (home / name).write_text(READING[kind])
        tasks = {"probe": reads}
    if change == "own file":
        kept = first_file(home, "*.md") or first_file(home, "*")
        tasks = {"probe": f"{command} && echo again >> '{kept.relative_to(home)}'"}
    if change == "left behind":
        tasks = {"probe": f"(sleep 120 > /dev/null 2>&1 &) ; {command}"}
    project.write(configuration(tasks, inputs))
    if change == "stopped":
        child, path = project.ci(wait=False)
        time.sleep(1)
        os.killpg(child.pid, signal.SIGKILL)
        child.communicate()
        code, found, said = project.ci()
        is_right = code == 0 and found.get("probe", {}).get("status") in {
            "passed",
            "cached",
        }
        return "right" if is_right else "wrong", said[-300:]
    if change == "two at once":
        both = [project.ci(f"report{at}", wait=False) for at in (1, 2)]
        done = [project.finish(*one) for one in both]
        is_right = all(code == 0 for code, _, _ in done)
        return "right" if is_right else "wrong", "".join(
            said[-300:] for _, _, said in done
        )
    start = time.monotonic()
    code, found, said = project.ci()
    took = time.monotonic() - start
    if code != 0:
        return "no pass to start from", said[-300:]
    if change == "left behind":
        return "right" if took < 100 else "wrong", f"{took:.1f}s"
    code, found, said = project.ci()
    if change == "own file":
        is_cached = found["probe"]["status"] == "cached"
        return "hidden" if is_cached else "right", said[-300:]
    if found.get("probe", {}).get("status") != "cached":
        return "never cached", said[-300:]
    if change == "source":
        pattern, broken = SOURCES[kind]
        path = first_file(home, pattern)
        if path is None:
            return "nothing to change", ""
        mutate(path, broken)
    if change in {"config", "lock"}:
        names = CONFIGS[kind] if change == "config" else LOCKS
        path = next(filter(None, (first_file(home, name) for name in names)), None)
        if path is None:
            return "nothing to change", ""
        mutate(path, "\n")
    if change == "outside":
        outside.write_text("bad\n")
    if change == "environment":
        extra = {"BATTLE_MODE": "bad"}
    if change == "setting":
        extra = dict([SETTINGS[kind]])
    if change == "tool":
        name = TOOL[kind]
        real = shutil.which(name, path=project.env.get("PATH", os.environ["PATH"]))
        bin_ = project.scratch / "bin"
        bin_.mkdir(exist_ok=True)
        (bin_ / name).write_text(
            f"#!/bin/sh\necho other version >&2\nexit 9\n# {real}\n"
        )
        (bin_ / name).chmod(0o755)
        extra = {"PATH": f"{bin_}:{project.env.get('PATH', os.environ['PATH'])}"}
    wanted, _ = project.direct(tasks["probe"], **extra)
    code, found, said = project.ci(**extra)
    task = found.get("probe", {})
    if task.get("status") == "cached":
        return "hidden" if wanted != 0 else "cached, same result", said[-300:]
    return "right" if (code == 0) == (wanted == 0) else "wrong", said[-300:]


def judged(project, change, command):
    for _ in range(2):
        clean(project)
        verdict, said = scenario(project, change, command)
        if verdict not in {"wrong", "no pass to start from"}:
            break
    return verdict, said


def clean(project):
    home = project.home
    fixes.reset(home)
    for path in home.parent.glob(f"{home.name}.outside"):
        path.unlink()
    shutil.rmtree(project.scratch / "cache", ignore_errors=True)
    shutil.rmtree(project.scratch / "bin", ignore_errors=True)


def imported(project):
    home = project.home
    if not any(
        (home / name).exists() for name in (".github/workflows", ".gitlab-ci.yml")
    ):
        return None
    child = project.child("ci", "import")
    said = child.communicate(timeout=60)[0].decode("utf-8", "replace")
    config = home / "rasp.toml"
    tasks = tomllib.loads(config.read_text())["tasks"] if config.exists() else {}
    known = {
        name: task
        for name, task in tasks.items()
        if not task.get("setup") and isinstance(task.get("run"), str)
    }
    result = {"exit": child.returncode, "tasks": len(tasks), "said": said[-3000:]}
    result["ran"] = compare_imported(project, dict(list(known.items())[:3]))
    return result


def compare_imported(project, tasks):
    if not tasks:
        return {}
    alone = {}
    for name, task in tasks.items():
        folder = project.home / task.get("cwd", ".")
        shell = task.get("shell", "sh")
        if not shutil.which(shell):
            alone[name] = 127
            continue
        command = [shell, "-c", task["run"]]
        settings = {**project.env, **task.get("env", {})}
        codes = [fixes.run(command, folder, 60, **settings)[0] for _ in range(2)]
        fixes.reset(project.home)
        alone[name] = codes[0] if codes[0] == codes[1] else "changes"
    text = "".join(section(name, task) for name, task in tasks.items())
    names = json.dumps(list(tasks))
    project.write(
        f"{text}[pipelines.ci]\ntasks = {names}\nfail_fast = false\nparallel = 1\n"
    )
    _, found, _ = project.ci()
    return {
        name: [code, found.get(name, {}).get("exitCode")]
        for name, code in alone.items()
    }


def section(name, task):
    kept = {key: task[key] for key in ("run", "shell", "cwd") if key in task}
    lines = [f"{key} = {json.dumps(value)}" for key, value in kept.items()]
    settings = task.get("env", {}).items()
    lines += [f"env.{json.dumps(key)} = {json.dumps(value)}" for key, value in settings]
    return "\n".join([f"[tasks.{json.dumps(name)}]", *lines, "", ""])


def measure(arguments):
    row, work, rasp, seconds, out, wanted = arguments
    kind, name, digest, url = row
    target = out / f"{kind}-{name.replace('/', '_')}.json"
    if target.exists():
        return json.loads(target.read_text())
    home = fixes.project_folder(work, kind, name, digest, url)
    project = Project(kind, name, home, work / "homes" / home.name, rasp, seconds)
    result = {"kind": kind, "name": name, "url": url, "tasks": {}, "changes": {}}
    try:
        clean(project)
        result["import"] = imported(project)
        clean(project)
        tasks = commands(kind, home)
        project.write(configuration(tasks))
        alone, fastest = {}, None
        for task, command in tasks.items():
            start = time.monotonic()
            code, text = project.direct(command)
            took = time.monotonic() - start
            again, second = project.direct(command)
            alone[task] = (code, text, again, second)
            if code == again == 0 and (fastest is None or took < fastest[0]):
                fastest = (took, command)
        in_time = {name: tasks[name] for name in tasks if alone[name][0] != "timeout"}
        project.write(configuration(in_time))
        code, found, said = project.ci()
        for task, (one, text, two, second) in alone.items():
            entry = found.get(task, {})
            log = text_of(entry.get("log", ""))
            steady = text & second
            loose = (text | second) - steady
            result["tasks"][task] = {
                "exit": one,
                "steady": one == two,
                "rasp": entry.get("exitCode"),
                "status": entry.get("status"),
                "missing": list((steady - log).elements())[:20],
                "extra": list((log - steady - loose).elements())[:20],
            }
        if fastest and fastest[0] < 20:
            result["probe"] = fastest[1]
            for change in wanted:
                verdict, said = judged(project, change, fastest[1])
                result["changes"][change] = verdict
                if verdict not in {"right", "nothing to change"}:
                    result.setdefault("said", {})[change] = said
        target.write_text(json.dumps(result, indent=1))
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        result["error"] = repr(error)
    finally:
        clean(project)
        shutil.rmtree(project.scratch, ignore_errors=True)
    return result


def main():
    parser = argparse.ArgumentParser(
        description="Run the checks of real projects with and without rasp and look for a cache that hides a failure"
    )
    parser.add_argument("--rasp", type=Path, default=fixes.ROOT / "target/release/rasp")
    parser.add_argument("--work", type=Path, default=Path.home() / "fix-effects")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--projects", default="")
    parser.add_argument("--changes", default=",".join(CHANGES))
    parser.add_argument("--jobs", type=int, default=3)
    parser.add_argument("--seconds", type=int, default=120)
    parser.add_argument("--data", type=Path)
    options = parser.parse_args()
    work = options.work.resolve()
    out = (options.out or work / "local-ci").resolve()
    out.mkdir(parents=True, exist_ok=True)
    fixes.tools(work / "tools")
    wanted = re.compile(options.projects)
    jobs = [
        (
            row,
            work,
            options.rasp.resolve(),
            options.seconds,
            out,
            options.changes.split(","),
        )
        for row in fixes.pinned()
        if wanted.search(f"{row[0]}-{row[1]}")
    ]
    totals, results = {}, []
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for result in pool.map(measure, jobs):
            results.append(result)
            tasks = {
                name: (
                    task["exit"],
                    task["rasp"],
                    len(task["missing"]),
                    len(task["extra"]),
                )
                for name, task in result["tasks"].items()
            }
            print(
                result["kind"],
                result["name"],
                tasks,
                result["changes"],
                result.get("error", ""),
                flush=True,
            )
            for change, verdict in result["changes"].items():
                totals.setdefault(change, Counter())[verdict] += 1
    for change, counts in totals.items():
        print(change, dict(counts))
    if options.data:
        options.data.write_text(data(results, options.rasp.resolve()))
    return 0


def data(results, rasp):
    done = [result for result in results if "error" not in result]
    tasks = [task for result in done for task in result["tasks"].values()]
    steady = [task for task in tasks if task["steady"] and task["exit"] != "timeout"]
    imports = [result["import"] for result in done if result.get("import")]
    ran = [
        pair
        for one in imports
        for pair in one["ran"].values()
        if pair[0] not in {"changes", "timeout"} and pair[1] is not None
    ]
    changes = {}
    for change in CHANGES:
        verdicts = Counter(result["changes"].get(change) for result in done)
        changes[change] = {
            "right": verdicts["right"] + verdicts["cached, same result"],
            "hidden": verdicts["hidden"],
            "wrong": verdicts["wrong"],
            "never_cached": verdicts["never cached"],
        }
    said = fixes.run([rasp, "--version"], HERE)[1].split()
    report = {
        "rasp": said[-1] if said else "",
        "projects": len(done),
        "kinds": dict(sorted(Counter(result["kind"] for result in done).items())),
        "tasks": len(steady),
        "failing_tasks": sum(task["exit"] != 0 for task in steady),
        "same_exit": sum(task["exit"] == task["rasp"] for task in steady),
        "same_log": sum(not task["missing"] and not task["extra"] for task in steady),
        "imports": len(imports),
        "imported": sum(one["exit"] == 0 for one in imports),
        "imported_tasks": sum(one["tasks"] for one in imports),
        "imported_ran": len(ran),
        "imported_same": sum(alone == through for alone, through in ran),
        "changes": changes,
        "names": [f"{result['kind']}/{result['name']}" for result in done],
    }
    return json.dumps(report, indent=2) + "\n"


if __name__ == "__main__":
    sys.exit(main())
