import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

LIMIT = 45
FILES = {
    "Dockerfile": "FROM alpine\nRUN cd /tmp\n",
    "long.js": "".join(f"const  value{n}  =  {{a:{n}}}\n" for n in range(4000)),
    "main.tf": 'variable "x" {}\nresource "aws_instance" "a" { ami="x" }\n',
    "src/a.css": "".join(f"a{n}{{color:red}}\n" for n in range(4000)),
    "src/a.proto": 'syntax = "proto3";\nmessage a { string  B = 1; }\n',
    "src/a.py": "x=1\n" * 4000,
    "src/main.c": "int main( ) { return 0; }\n",
    "src/run.sh": "#!/bin/sh\necho   $1\n",
    "d é/ü.py": "y=2\n",
}
JAVA = "echo 'class  A {}' > A.java; rasp fmt; code=$?; rm A.java; exit $code"
FILL = "dd if=/dev/zero of=fill bs=1024 2>/dev/null; sync;"
FULL = f"cp -r /project/. /small && cd /small && {FILL} rasp fmt; code=$?; rm fill; cp -r . /after; exit $code"


@dataclass(frozen=True)
class Case:
    name: str
    command: str
    codes: tuple
    docker: tuple = ()
    tools: bool = True
    writable: bool = True
    says: str = ""


CASES = (
    Case("no network, fmt", JAVA, (2,), tools=False, says="not be installed"),
    Case("no network, lint", "rasp lint", (2,), tools=False, says="not be installed"),
    Case("no network, tools installed", "rasp fmt", (0,)),
    Case(
        "a proxy that does not answer",
        JAVA,
        (2,),
        ("--env", "HTTPS_PROXY=http://127.0.0.1:9"),
        tools=False,
        says="not be installed",
    ),
    Case("read-only home", "rasp fmt", (0,), ("--read-only", "--tmpfs", "/tmp")),
    Case("no HOME", "unset HOME; rasp lint", (1,)),
    Case("read-only project", "rasp fmt", (2,), writable=False, says="Read-only"),
    Case("full disk", FULL, (0, 2), ("--tmpfs", "/small:size=400k")),
    Case("256 MB of memory", "rasp fmt", (0,), ("--memory", "256m")),
    Case("one CPU", "rasp fmt", (0,), ("--cpus", "1")),
    Case("C locale", "rasp fmt", (0,), ("--env", "LC_ALL=C")),
)


def write(root, files):
    for path, text in files.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(text.encode())
    (root / ".git").mkdir(exist_ok=True)


def native(binary, tools, cwd, *args, command=None):
    env = {k: v for k, v in os.environ.items() if k not in {"GITHUB_ACTIONS", "CI"}}
    env |= {
        "NO_COLOR": "1",
        "RASP_CACHE_DIR": f"{tools}-cache",
        "RASP_TOOLS_DIR": str(tools),
    }
    return subprocess.run(
        command or [str(binary), *args],
        cwd=cwd,
        env=env,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=600,
        check=False,
    )


def changed(root, formatted):
    problems = []
    for path in root.rglob("*"):
        rel = path.relative_to(root).as_posix()
        if path.is_dir() or rel.startswith((".git/", ".ruff_cache/")):
            continue
        if rel not in FILES:
            problems.append(f"{rel} was left behind")
        elif path.read_bytes() not in (FILES[rel].encode(), formatted[rel]):
            problems.append(f"{rel} is neither the old nor the new text")
    problems += [f"{rel} is gone" for rel in FILES if not (root / rel).is_file()]
    return problems


def run_case(case, binary, tools, image, formatted):
    work = Path(tempfile.mkdtemp(prefix="hostile é "))
    write(work / "project", FILES)
    (work / "after").mkdir()
    name = f"hostile-{os.getpid()}-{CASES.index(case)}"
    command = ["docker", "run", "--rm", "--name", name, "--network", "none"]
    command += ["--user", f"{os.getuid()}:{os.getgid()}", "--workdir", "/project"]
    command += ["--env", "NO_COLOR=1", "--env", "RASP_CACHE_DIR=/tmp/cache"]
    mode = "" if case.writable else ":ro"
    command += ["--volume", f"{work / 'project'}:/project{mode}"]
    command += ["--volume", f"{work / 'after'}:/after"]
    command += ["--volume", f"{binary}:/usr/local/bin/rasp:ro"]
    if case.tools:
        command += ["--volume", f"{tools}:/tools:ro", "--env", "RASP_TOOLS_DIR=/tools"]
    else:
        command += ["--env", "RASP_TOOLS_DIR=/tmp/tools"]
    command += [*case.docker, "--entrypoint", "sh", image, "-c", case.command]
    started = time.monotonic()
    try:
        done = subprocess.run(
            command,
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            timeout=LIMIT * 5,
            check=False,
        )
    except subprocess.TimeoutExpired:
        subprocess.run(["docker", "kill", name], capture_output=True, check=False)
        return [f"still running after {LIMIT * 5}s"], LIMIT * 5
    took = time.monotonic() - started
    output = done.stdout + done.stderr
    problems = report(output, done.returncode, case.codes)
    if case.says not in output:
        problems.append(f"does not say {case.says!r}: {output[-600:]}")
    if took > LIMIT:
        problems.append(f"took {took:.0f}s, more than {LIMIT}s")
    after = "after" if case.command == FULL else "project"
    problems += changed(work / after, formatted)
    shutil.rmtree(work, ignore_errors=True)
    return problems, took


def report(output, code, codes):
    problems = []
    if code not in codes:
        problems.append(f"exit {code}, wanted {codes}: {output[-600:]}")
    if "panicked" in output or "RUST_BACKTRACE" in output:
        problems.append(f"panicked: {output[-600:]}")
    return problems


def windows(binary, tools, work):
    root = work / "sheets"
    write(root, FILES)
    deep = "/".join(["a" * 60] * 6) + "/deep.py"
    target = Path("\\\\?\\" + str(root / deep).replace("/", "\\"))
    target.parent.mkdir(parents=True)
    target.write_text("x=1\n")
    shells = {
        "cmd": f'cmd /d /s /c ""{binary}" fmt --check"',
        "PowerShell": ["powershell", "-NoProfile", "-Command"]
        + [f"& '{binary}' fmt --check; exit $LASTEXITCODE"],
        "Git Bash": [r"C:\Program Files\Git\bin\bash.exe", "-c"]
        + [f"'{binary.as_posix()}' fmt --check"],
    }
    for shell, command in shells.items():
        done = native(binary, tools, root, command=command)
        output = (done.stdout + done.stderr).replace("\\", "/")
        problems = report(output, done.returncode, (1,))
        problems += [
            f"{path} is not listed"
            for path in (deep, "d é/ü.py", "src/a.css")
            if path not in output
        ]
        yield f"{shell}, a path of {len(str(root / deep))} characters", problems


def main():
    parser = argparse.ArgumentParser(description="Run a rasp binary in hostile places")
    parser.add_argument("binary", type=Path)
    parser.add_argument("--image", default="debian:stable-slim")
    args = parser.parse_args()
    binary = args.binary.resolve()
    work = Path(tempfile.mkdtemp(prefix="hostile "))
    tools = work / "tools"
    reference = work / "reference"
    write(reference, FILES)
    ready = [native(binary, tools, reference, step) for step in ("lint", "fmt")]
    if [done.returncode for done in ready] != [1, 0]:
        sys.exit("\n".join(done.stdout + done.stderr for done in ready))
    formatted = {path: (reference / path).read_bytes() for path in FILES}
    failed = 0
    if os.name == "nt":
        results = [
            (name, problems, 0) for name, problems in windows(binary, tools, work)
        ]
    else:
        with ThreadPoolExecutor(2) as pool:
            runs = pool.map(
                lambda case: run_case(case, binary, tools, args.image, formatted), CASES
            )
            results = [(case.name, *run) for case, run in zip(CASES, runs, strict=True)]
    for name, problems, took in results:
        failed += bool(problems)
        print(f"{'FAIL' if problems else 'ok  '} {name} {took:.1f}s")
        for problem in problems:
            print(f"     {problem}")
    shutil.rmtree(work, ignore_errors=True)
    print(f"hostile run: {len(results) - failed} of {len(results)} passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
