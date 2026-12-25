import argparse
import concurrent.futures
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

IMAGES = {
    "x86_64": (
        "debian:stable-slim",
        "debian:oldstable-slim",
        "ubuntu:22.04",
        "ubuntu:24.04",
        "ubuntu:26.04",
        "fedora:latest",
        "alpine:latest",
        "archlinux:latest",
        "opensuse/leap:latest",
        "opensuse/tumbleweed:latest",
        "amazonlinux:2023",
        "gcr.io/distroless/static-debian12",
    ),
    "aarch64": (
        "debian:stable-slim",
        "debian:oldstable-slim",
        "ubuntu:22.04",
        "ubuntu:24.04",
        "fedora:latest",
        "alpine:latest",
        "amazonlinux:2023",
    ),
}
FILES = {
    ".github/workflows/ci.yml": "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ${{ foo.bar }}\n",
    "Dockerfile": "FROM alpine\nRUN cd /tmp\n",
    "README.md": "# demo\n\nSee [guide](missing.md).\n",
    "main.tf": 'variable "x" {}\nresource "aws_instance" "a" { ami="x" }\n',
    "notes.txt": "trailing \n",
    "package.json": '{\n  "name": "demo",\n  "private": true\n}\n',
    "src/a.css": "a{color:red;color:blue}\n",
    "src/a.php": "<?php\nfunction f( $a ) { return $b; }\n",
    "src/a.proto": 'syntax = "proto3";\nmessage a { string  B = 1; }\n',
    "src/a.sql": "select a,b from t where  a=1\n",
    "src/a.swift": "let x:Int = 1 ;\nlet y = x as! Int\n",
    "src/app.js": "debugger;\nconst answer=42\nconsole.log(answer)\n",
    "src/app.py": "import os\nx=1\n",
    "src/app.ts": "export const answer:number=42\n",
    "src/main.c": "int main( ) { int a=2; return sizeof(sizeof(a)); }\n",
    "src/main.go": "package main\nfunc main( ) { }\n",
    "src/run.sh": "#!/bin/sh\necho   $1\n",
}
RULES = {
    "actionlint": ".github/workflows/ci.yml",
    "buf": "src/a.proto",
    "clang-tidy": "src/main.c",
    "hadolint": "Dockerfile",
    "links": "README.md",
    "mago": "src/a.php",
    "shellcheck": "src/run.sh",
    "sqruff": "src/a.sql",
    "swiftlint": "src/a.swift",
    "tflint": "main.tf",
}
FORMATTED = {
    "main.tf",
    "src/a.css",
    "src/a.php",
    "src/a.proto",
    "src/a.sql",
    "src/app.js",
    "src/app.py",
    "src/app.ts",
    "src/main.c",
    "src/main.go",
    "src/run.sh",
}


MACHINE = platform.machine().replace("arm64", "aarch64").replace("AMD64", "x86_64")


def unsupported(system):
    if system == "native" and os.name == "nt":
        return {"src/a.swift"}
    clang_tidy = "distroless" not in system and (system, MACHINE) != (
        "alpine:latest",
        "aarch64",
    )
    return set() if clang_tidy else {"src/main.c"}


class System:
    def __init__(self, name, binary, work):
        self.name = name
        self.binary = binary.resolve()
        self.project = work / "project"
        self.home = work / "home"
        self.home.mkdir()
        self.files = {p: t for p, t in FILES.items() if p not in unsupported(name)}
        for path, text in self.files.items():
            target = self.project / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(text.encode())
        subprocess.run(["git", "init", "-q", self.project], check=True)

    def command(self, args):
        settings = {
            "NO_COLOR": "1",
            "RASP_CACHE_DIR": "/home/rasp/cache",
            "RASP_TOOLS_DIR": "/home/rasp/tools",
        }
        if self.name == "native":
            settings["RASP_CACHE_DIR"] = str(self.home / "cache")
            settings["RASP_TOOLS_DIR"] = str(self.home / "tools")
            hidden = {"GITHUB_ACTIONS", "CI"}
            kept = {k: v for k, v in os.environ.items() if k not in hidden}
            return [str(self.binary), *args], {**kept, **settings}
        user = f"{os.getuid()}:{os.getgid()}"
        docker = ["docker", "run", "--rm", "--user", user, "--workdir", "/project"]
        for key, value in settings.items():
            docker += ["--env", f"{key}={value}"]
        docker += os.environ.get("FIRST_RUN_DOCKER_ARGS", "").split()
        for host, inside in (
            (self.binary, "/usr/local/bin/rasp:ro"),
            (self.project, "/project"),
            (self.home, "/home/rasp"),
        ):
            docker += ["--volume", f"{host}:{inside}"]
        docker += ["--entrypoint", "/usr/local/bin/rasp", self.name, *args]
        return docker, dict(os.environ)

    def rasp(self, *args):
        command, env = self.command(args)
        cwd = self.project if self.name == "native" else None
        started = time.monotonic()
        done = subprocess.run(
            command,
            cwd=cwd,
            env=env,
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            timeout=600,
            check=False,
        )
        return done, time.monotonic() - started


def check(system):
    problems = []

    def expect(name, done, codes):
        both = done.stdout + done.stderr
        if done.returncode not in codes:
            problems.append(
                f"{name}: exit {done.returncode}, wanted {codes}: {both[-600:]}"
            )
        if "panicked" in both or "RUST_BACKTRACE" in both:
            problems.append(f"{name}: panicked: {both[-600:]}")

    def lint(name):
        done, took = system.rasp("lint", "--output-format", "json", ".")
        expect(name, done, (1,))
        try:
            report = json.loads(done.stdout)
        except ValueError:
            problems.append(f"{name}: no JSON: {(done.stdout + done.stderr)[-600:]}")
            return set(), took
        for failed in report.get("failed") or []:
            problems.append(f"{name}: {failed['message'][:300]}")
        found = {(d["rule"].split("/")[0], d["path"]) for d in report["diagnostics"]}
        for tool, path in RULES.items():
            if path in system.files and (tool, path) not in found:
                problems.append(f"{name}: {tool} reported nothing in {path}")
        return {(d["rule"], d["path"], d["line"]) for d in report["diagnostics"]}, took

    done, _ = system.rasp("--version")
    expect("version", done, (0,))
    if done.returncode:
        return problems, {}
    done, _ = system.rasp("init")
    expect("init", done, (0,))
    done, _ = system.rasp("check")
    expect("check", done, (0,))
    if "notes.txt" not in done.stdout:
        problems.append("check: notes.txt is not reported")
    first, cold = lint("first lint")
    second, warm = lint("second lint")
    if first != second:
        problems.append(f"second lint: other findings: {sorted(first ^ second)[:5]}")
    done, _ = system.rasp("fmt", "--check")
    listed = (done.stdout + done.stderr).replace("\\", "/")
    bare = re.search(r"failed src/a\.swift +swift-format is not installed", listed)
    for path in system.files.keys() & FORMATTED:
        if not re.search(rf"(would reformat|-->) {re.escape(path)}\b", listed):
            problems.append(f"fmt --check: {path} is not listed")
    for line in listed.splitlines():
        if line.startswith("failed ") and not (bare and "src/a.swift" in line):
            problems.append(f"fmt --check: {line[:300]}")
    expect("fmt --check", done, (2,) if bare else (1,))
    done, _ = system.rasp("fmt")
    expect("fmt", done, (2,) if bare else (0,))
    done, _ = system.rasp("fmt", "--check")
    expect("fmt --check after fmt", done, (2,) if bare else (0,))
    if "would reformat" in done.stdout + done.stderr:
        problems.append(f"fmt --check after fmt: not settled: {done.stdout[-600:]}")
    known = {*system.files, "rasp.toml"}
    for path in system.project.rglob("*"):
        rel = path.relative_to(system.project).as_posix()
        if (
            path.is_file()
            and not rel.startswith((".git/", ".ruff_cache/"))
            and rel not in known
        ):
            problems.append(f"{rel} was left in the project")
    return problems, {"first lint": cold, "second lint": warm}


def first_run(name, binary):
    work = Path(tempfile.mkdtemp(prefix="first run é "))
    try:
        return check(System(name, binary, work))
    except (OSError, subprocess.SubprocessError) as error:
        return [f"cannot run: {error}"], {}
    finally:
        shutil.rmtree(work, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(
        description="Run a rasp binary for the first time on clean systems"
    )
    parser.add_argument("binary", type=Path)
    parser.add_argument("--image", action="append", help="check only this image")
    parser.add_argument("--native", action="store_true", help="check this machine")
    args = parser.parse_args()
    names = ["native"] if args.native else args.image or IMAGES[MACHINE]
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        results = pool.map(lambda name: first_run(name, args.binary), names)
        for name, (problems, took) in zip(names, results, strict=True):
            failed += bool(problems)
            times = ", ".join(
                f"{step} {seconds:.1f}s" for step, seconds in took.items()
            )
            print(f"{'FAIL' if problems else 'ok  '} {name} {times}", flush=True)
            for problem in problems:
                print(f"     {problem}", flush=True)
    print(f"first run: {len(names) - failed} of {len(names)} systems passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
