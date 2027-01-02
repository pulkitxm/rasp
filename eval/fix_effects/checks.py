import json
import os
import re
import subprocess
import tomllib
from collections import Counter

PYTEST = ["pytest", "pytest-cov", "pytest-timeout", "mypy"]
MODULES = {
    "yaml": "pyyaml",
    "dateutil": "python-dateutil",
    "attr": "attrs",
    "bson": "pymongo",
}
MISSING = re.compile(r"(?:No module named|filter module) '(\w+)")
MISSING_GEM = re.compile(r"cannot load such file -- ([\w-]+)")
GROUPS = ("test", "tests", "testing", "dev", "typing", "all")
SCRIPTS = (
    "test-spec",
    "borp",
    "tests-only",
    "test:unit",
    "unit",
    "test-only",
    "test:core",
    "test--mocha",
)
LINTS = re.compile(
    r"\b(?:lint\w*|eslint|standard|xo|prettier|biome|format|audit|aud)\b"
)
COVERAGE = re.compile(r"^(?:c8|nyc)\s+(?:-\S+\s+)*(?=[a-z])")
RUNNERS = {
    "vitest": ["vitest", "run", "--reporter=json"],
    "jest": ["jest", "--ci", "--json"],
    "mocha": ["mocha", "--reporter", "json", "--exit"],
}
COUNT = re.compile(
    r"(?:^|\s)[#ℹ]?\s*(\d+)\s+(passing|failing|passed|failed|pending|skipped|runs|assertions|failures|errors|examples|tests)\b"
    r"|^[#ℹ]\s+(tests|pass|fail|skipped|todo|ok)\s+(\d+)",
    re.MULTILINE,
)
PLACE = re.compile(r":\d+(?::\d+)?|\(\d+,\d+\)|(?<= on line )\d+")


def quiet(command, folder, seconds=600, **extra):
    environment = {**os.environ, "CI": "true", **extra}
    try:
        return (
            subprocess.run(
                [str(part) for part in command],
                cwd=folder,
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=seconds,
                check=False,
            ).returncode
            == 0
        )
    except subprocess.TimeoutExpired:
        return False


def table(path):
    try:
        return tomllib.loads(path.read_text())
    except (OSError, ValueError):
        return {}


def prepare(kind, home, venv, run):
    if kind == "py":
        python = venv / "bin/python"
        quiet(["uv", "venv", "-q", "-p", "3.12", "--clear", venv], home)
        pip = ["uv", "pip", "install", "-q", "-p", python]
        quiet([*pip, *PYTEST], home)
        quiet([*pip, "-e", "."], home) or quiet([*pip, "."], home)
        manifest = table(home / "pyproject.toml")
        extras = manifest.get("project", {}).get("optional-dependencies", {})
        groups = manifest.get("dependency-groups", {})
        for name in GROUPS:
            if name in extras:
                quiet([*pip, "-e", f".[{name}]"], home)
            if name in groups:
                quiet([*pip, "--group", name], home)
        for path in sorted(home.glob("*requirements*/*test*.txt")) + sorted(
            home.glob("*test*requirements*.txt")
        ):
            quiet([*pip, "-r", path], home)
        more = [name for name in ("pytest-asyncio", "pytest-mock") if names(home, name)]
        quiet([*pip, *PYTEST, *more], home)
        look = [python, "-m", "pytest", "--collect-only", "-q"]
        until_whole(
            lambda: run([*look, "-p", "no:cacheprovider"], home, 60),
            MISSING,
            lambda name: quiet([*pip, MODULES.get(name, name)], home),
        )
    elif kind == "js":
        install = ["--ignore-scripts"]
        if (home / "pnpm-lock.yaml").exists():
            done = quiet(["pnpm", "install", "--frozen-lockfile", *install], home)
        elif (home / "yarn.lock").exists():
            done = quiet(["yarn", "install", "--frozen-lockfile", *install], home)
        else:
            done = False
        if not done:
            quiet(
                ["npm", "install", "--no-audit", "--no-fund", "--legacy-peer-deps"]
                + [*install, "--no-package-lock"],
                home,
            )
    elif kind == "go":
        quiet(["go", "mod", "download"], home)
    elif kind == "rs":
        quiet(["cargo", "fetch"], home)
    elif kind == "rb":
        gems = venv / "gems"
        gem = ["gem", "install", "--silent", "--no-document", "-i", gems]
        quiet(
            [*gem, "rspec", "minitest:5.25.5", "rake", "test-unit", "mocha:2.7.1"], home
        )
        for name in needed_gems(home):
            quiet([*gem, name], home)
        until_whole(
            lambda: ruby_run(home, 60, run, venv)[1:],
            MISSING_GEM,
            lambda name: quiet([*gem, name], home),
        )


def names(home, word):
    listed = [*home.glob("*.toml"), *home.glob("*.cfg"), *home.glob("*.ini")]
    listed += [*home.glob("*requirements*.txt"), *home.glob("requirements/*")]
    return any(
        word in path.read_text(errors="replace") for path in listed if path.is_file()
    )


def until_whole(look, pattern, install):
    tried = set()
    for _ in range(5):
        said = "".join(str(part) for part in look())
        missing = set(pattern.findall(said)) - tried
        if not missing:
            return
        for name in sorted(missing):
            install(name)
        tried |= missing


def needed_gems(home):
    found = set()
    for spec in home.glob("*.gemspec"):
        found.update(
            re.findall(
                r"add_(?:runtime_|development_)?dependency\s*\(?\s*[\"']([\w-]+)",
                spec.read_text(errors="replace"),
            )
        )
    for gemfile in home.glob("Gemfile"):
        found.update(
            re.findall(
                r"^\s*gem\s+[\"']([\w-]+)",
                gemfile.read_text(errors="replace"),
                re.MULTILINE,
            )
        )
    return sorted(found - {"rubocop", "rspec", "minitest", "rake", "bundler", "mocha"})


def lines(text):
    return Counter(
        PLACE.sub("", line).strip() for line in text.splitlines() if line.strip()
    )


def messages(text, needle):
    return dict(lines("\n".join(line for line in text.splitlines() if needle in line)))


def python(home, seconds, run, venv):
    path = f"{venv}/bin:{os.environ['PATH']}"
    extra = {"PATH": path, "VIRTUAL_ENV": str(venv), "PYTHONDONTWRITEBYTECODE": "1"}
    report = venv / "report.xml"
    report.unlink(missing_ok=True)
    code, _, _ = run(
        ["python", "-m", "pytest", "-q", "--timeout=60", "--no-cov"]
        + ["-p", "no:cacheprovider", "-p", "no:randomly", f"--junitxml={report}"]
        + ["--continue-on-collection-errors"],
        home,
        seconds,
        **extra,
    )
    tests = {}
    if report.exists():
        for name, outcome in cases(report.read_text(errors="replace")):
            tests[name] = outcome
    found = {"test": {"exit": code, "tests": tests}}
    package = package_of(home)
    if package:
        code, out, _ = run(
            ["python", "-m", "mypy", "--cache-dir", venv / "mypy", package],
            home,
            seconds,
            **extra,
        )
        found["types"] = {"exit": code, "messages": messages(out, ": error:")}
    return found


def package_of(home):
    settings = table(home / "pyproject.toml").get("tool", {}).get("mypy", {})
    if settings.get("files") or settings.get("packages"):
        return "--show-error-codes"
    for folder in (home / "src", home):
        found = [
            path.parent
            for path in sorted(folder.glob("*/__init__.py"))
            if path.parent.name not in {"tests", "test", "docs", "examples"}
        ]
        if found:
            return found[0].relative_to(home)
    return None


def cases(text):
    import xml.etree.ElementTree as tree

    try:
        root = tree.fromstring(text)
    except tree.ParseError:
        return
    for case in root.iter("testcase"):
        kinds = {child.tag for child in case}
        outcome = next(
            (kind for kind in ("failure", "error", "skipped") if kind in kinds),
            "passed",
        )
        yield f"{case.get('classname')}::{case.get('name')}", outcome


def node_command(home, manifest):
    scripts = manifest.get("scripts", {})
    wanted = {**manifest.get("dependencies", {}), **manifest.get("devDependencies", {})}
    own = home / "node_modules/.bin"
    script = next((name for name in SCRIPTS if name in scripts), None)
    if script:
        return without_linters(script, scripts)
    if "test" not in scripts:
        return ["node", "--test"]
    runner = next((name for name in RUNNERS if name in wanted), None)
    if runner and (own / runner).exists():
        return [own / runner, *RUNNERS[runner][1:]]
    return without_linters("test", scripts)


def without_linters(name, scripts):
    around = f"{scripts.get(f'pre{name}', '')} {scripts.get(f'post{name}', '')}"
    steps = [step.strip() for step in scripts[name].split("&&")]
    kept = [COVERAGE.sub("", step) for step in steps if not LINTS.search(step)]
    if kept == steps or not kept:
        alone = ["--ignore-scripts"] if LINTS.search(around) else []
        return ["npm", "run", name, *alone]
    return ["npm", "exec", "--call", " && ".join(kept)]


def node(home, seconds, run):
    command = node_command(home, json.loads((home / "package.json").read_text()))
    code, out, err = run(command, home, seconds)
    found = {"test": {"exit": code, "tests": node_tests(home, out, err)}}
    compiler = home / "node_modules/.bin/tsc"
    if (home / "tsconfig.json").exists() and compiler.exists():
        code, out, _ = run([compiler, "--noEmit", "-p", "."], home, seconds)
        found["types"] = {"exit": code, "messages": messages(out, "error TS")}
    return found


def node_tests(home, out, err):
    start = out.find("{")
    if start >= 0:
        try:
            report, _ = json.JSONDecoder().raw_decode(out[start:])
        except ValueError:
            report = {}
        if "testResults" in report:
            return {
                f"{suite['name'].replace(str(home), '')}::{test['fullName']}": test[
                    "status"
                ]
                for suite in report["testResults"]
                for test in suite.get("assertionResults", [])
            }
        if "passes" in report:
            return {
                **{test["fullTitle"]: "passed" for test in report["passes"]},
                **{test["fullTitle"]: "failure" for test in report["failures"]},
            }
    named = {}
    for line in out.splitlines():
        match = re.match(r"\s*(not ok|ok|✔|✖)\s+(?:\d+\s*)?-?\s*(.*)", line)
        if match:
            name = re.sub(r"\(\d+(?:\.\d+)?ms\)", "", match.group(2)).strip()
            state = "passed" if match.group(1) in {"ok", "✔"} else "failure"
            if named.get(name) != "failure":
                named[name] = state
    if not named:
        for match in COUNT.finditer(out + err):
            count, word, other, amount = match.groups()
            named[f"count of {word or other}"] = count or amount
    return named


def golang(home, seconds, run):
    code, out, _ = run(["go", "test", "-json", "-vet=off", "./..."], home, seconds)
    tests = {}
    for line in out.splitlines():
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if event.get("Test") and event.get("Action") in {"pass", "fail", "skip"}:
            state = "passed" if event["Action"] == "pass" else event["Action"]
            tests[f"{event['Package']}::{event['Test']}"] = state
    built, _, err = run(["go", "build", "./..."], home, seconds)
    vetted, _, said = run(["go", "vet", "./..."], home, seconds)
    return {
        "test": {"exit": code, "tests": tests},
        "build": {"exit": built, "messages": messages(err, ".go:")},
        "types": {"exit": vetted, "messages": messages(said, ".go:")},
    }


def rust(home, seconds, run):
    code, out, _ = run(["cargo", "check", "--all-targets", "-q"], home, seconds)
    found = {"build": {"exit": code, "messages": {}}}
    code, out, _ = run(["cargo", "test", "--no-fail-fast"], home, seconds * 2)
    tests = {}
    for line in out.splitlines():
        match = re.match(
            r"test (.*?)(?: \(line \d+\).*?)? \.\.\. (ok|FAILED|ignored)", line
        )
        if match:
            tests[PLACE.sub("", match.group(1))] = (
                "passed" if match.group(2) == "ok" else match.group(2)
            )
    found["test"] = {"exit": code, "tests": tests}
    return found


def ruby_run(home, seconds, run, venv):
    gems = venv / "gems"
    extra = {
        "GEM_PATH": str(gems),
        "GEM_HOME": str(gems),
        "PATH": f"{gems}/bin:{os.environ['PATH']}",
        "SEED": "1",
    }
    if (home / "spec").is_dir():
        shape = ["--format", "json", "--order", "defined"]
        return run(["rspec", *shape, "-I", "lib", "-I", "spec"], home, seconds, **extra)
    names = sorted(
        str(path.relative_to(home))
        for path in home.glob("test/**/*.rb")
        if re.search(r"_test\.rb$|(^|/)test_[^/]*\.rb$", str(path)) and path.is_file()
    )
    loads = "ARGV.each { |name| require File.expand_path(name) }"
    paths = ["-I", "lib", "-I", "test"]
    return run(["ruby", *paths, "-e", loads, *names], home, seconds, **extra)


def ruby(home, seconds, run, venv):
    code, out, err = ruby_run(home, seconds, run, venv)
    start = out.find('{"version"')
    if start >= 0:
        report, _ = json.JSONDecoder().raw_decode(out[start:])
        tests = {
            case["full_description"]: case["status"] for case in report["examples"]
        }
    else:
        tests = {
            f"count of {word}": count
            for count, word in re.findall(
                r"(\d+) (runs|tests|failures|errors)", out + err
            )
        }
    return {"test": {"exit": code, "tests": tests}}


def observe(kind, home, seconds, run, before):
    venv = home.parent.parent / "homes" / home.name
    if kind == "py":
        return python(home, seconds, run, venv)
    if kind == "js":
        return node(home, seconds, run)
    if kind == "go":
        return golang(home, seconds, run)
    if kind == "rs":
        return rust(home, seconds, run)
    return ruby(home, seconds, run, venv)


def steady(first, second):
    kept = {}
    for name, one in first.items():
        two = second.get(name, {})
        entry = {"exit": one["exit"] if one["exit"] == two.get("exit") else "changes"}
        for part in ("tests", "messages"):
            if part in one:
                entry[part] = {
                    key: value
                    for key, value in one[part].items()
                    if two.get(part, {}).get(key) == value
                }
                entry[f"loose {part}"] = sorted(
                    set(one[part].items()) ^ set(two.get(part, {}).items())
                )[:50]
        kept[name] = entry
    return kept


def worse(before, now):
    found = []
    for name, old in before.items():
        new = now.get(name, {"exit": "missing"})
        if old["exit"] == 0 and new["exit"] != 0:
            found.append(f"{name}: exit {new['exit']}")
        for test, state in old.get("tests", {}).items():
            seen = new.get("tests", {}).get(test, "gone")
            if state != seen and (state == "passed" or test.startswith("count of")):
                found.append(f"{name}: {test}: {state} -> {seen}")
        loose = {key for key, _ in old.get("loose messages", [])}
        for message, count in new.get("messages", {}).items():
            earlier = old.get("messages", {}).get(message, 0)
            if earlier and "TS2307" in message:
                continue
            if count > earlier and message not in loose:
                found.append(f"{name}: {message}")
    return found


def useful(before):
    tests = before.get("test", {}).get("tests", {})
    return any(
        state == "passed" or (name.startswith("count of") and state != "0")
        for name, state in tests.items()
    )
