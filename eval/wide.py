#!/usr/bin/env python3
import argparse
import json
import math
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import traceback
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run
import wide_report
import wide_tools

RESULTS = run.RESULTS / "wide"
RUNS = 10
WARMUPS = 2
MOSTLY_START_UP = 0.7
LIST_BYTES = {"windows": 30_000, "macos": 900_000, "linux": 1_500_000}
MANIFESTS = {
    "package.json",
    "pyproject.toml",
    "Cargo.toml",
    "go.mod",
    "build.gradle",
    "build.gradle.kts",
    "pom.xml",
    "pubspec.yaml",
    "composer.json",
    "Package.swift",
}
NOT_A_PACKAGE = re.compile(
    r"(^|/)(\.[^/]*|tests?|__tests__|testdata|fixtures?|examples?|templates?|samples?|vendor|third_party|node_modules)(/|$)",
    re.IGNORECASE,
)
VENDORED = re.compile(r"(^|/)(vendor|third_party|node_modules)/", re.IGNORECASE)
HANDLED = re.compile(
    r"\b(?:Scanned|Linted|Checked)\s+([\d,]+) files?\b|\b([\d,]+) files? (?:already formatted|would be reformatted)"
)
SPELLING = re.compile(r"([\d,]+) errors? and ([\d,]+) warnings?")
TYPO = re.compile(r"^error: ", re.MULTILINE)
UNFORMATTED = re.compile(r"([\d,]+) files? could not be formatted")
LEFT_ALONE = re.compile(r"\bleft the \w+ files that .+ formats with .+ as they are\b")
PATTERN = "TODO|FIXME"
KEPT_ENV = (
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMFILES",
    "PROGRAMDATA",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USER",
    "LANG",
    "HTTPS_PROXY",
    "SSL_CERT_FILE",
)
FORBIDDEN_ON_PATH = ("cargo", "go")
SYSTEM_FOLDERS = ("/bin", "/usr/bin")
RUNNERS = {
    "linux": ("x86_64-unknown-linux-musl", "ubuntu-latest"),
    "macos": ("aarch64-apple-darwin", "macos-latest"),
    "windows": ("x86_64-pc-windows-msvc", "windows-latest"),
}
SWIFTLINT_CACHES = ("/var/tmp/SwiftLint", "~/Library/Caches/SwiftLint")
RUFF_BROKEN = r"^ruff failed"
INCOMPLETE = r"\bincomplete: "


@dataclass
class Tool:
    args: list
    ok: tuple = (0, 1)
    partial: tuple = ()
    uncached: tuple = ()
    cached: object = None
    finished: str = ""
    broken: str = ""


@dataclass
class Case:
    name: str
    rasp: list
    tools: dict
    suffixes: tuple = ()
    paths: object = None
    lister: object = None


def prettier_cache(folder):
    return ["--cache", "--cache-location", f"{folder}/prettier"], {}


def eslint_cache(folder):
    return ["--cache", "--cache-location", f"{folder}/eslint"], {}


def ruff_cache(folder):
    return ["--cache-dir", f"{folder}/ruff"], {}


def rubocop_cache(folder):
    return ["--cache", "true", "--cache-root", f"{folder}/rubocop"], {}


def swiftlint_cache(folder):
    return ["--cache-path", f"{folder}/swiftlint"], {}


def user_cache(folder):
    return {"XDG_CACHE_HOME": folder, "LOCALAPPDATA": folder}


def black_cache(folder):
    return [], {"BLACK_CACHE_DIR": f"{folder}/black"}


def workflow(path):
    return path.startswith(".github/workflows/") and path.endswith((".yml", ".yaml"))


def dockerfile(path):
    name = path.rsplit("/", 1)[-1]
    return name in ("Dockerfile", "Containerfile") or name.endswith(".dockerfile")


FMT = ["fmt", "--check"]
LINT = ["lint"]


def file_cases(eslint_config, shellcheck, edition=None, rust=()):
    return [
        Case(
            "fmt-prettier",
            FMT,
            {
                "prettier": Tool(
                    ["--check"],
                    partial=(2,),
                    cached=prettier_cache,
                    finished=r"All matched files use|Code style issues|Error occurred when checking",
                )
            },
            lister="prettier",
        ),
        Case(
            "fmt-biome",
            FMT,
            {
                "biome": Tool(
                    ["format", "--files-ignore-unknown=true"],
                    finished=r"^Checked \d+ files?",
                )
            },
            lister="biome",
        ),
        Case(
            "fmt-ruff",
            [*FMT, "--force-exclude"],
            {
                "ruff": Tool(
                    ["format", "--check", "--force-exclude"],
                    partial=(2,),
                    uncached=("--no-cache",),
                    cached=ruff_cache,
                    broken=RUFF_BROKEN,
                )
            },
            lister="python",
        ),
        Case(
            "fmt-black",
            [*FMT, "--force-exclude"],
            {
                "black": Tool(
                    ["--check", "--quiet"],
                    broken="required version",
                    partial=(123,),
                    uncached=("--no-cache",),
                    cached=black_cache,
                )
            },
            lister="python",
        ),
        Case("fmt-go", FMT, {"gofmt": Tool(["-l"], partial=(2,))}, (".go",)),
        Case(
            "fmt-rust",
            FMT,
            {
                "rustfmt": Tool(
                    [
                        "--check",
                        "-l",
                        *([f"--edition={edition}"] if edition else []),
                        "--config=skip_children=true",
                    ],
                    broken=r"^Could not parse TOML|failed to parse\.$",
                )
            },
            paths=rust.__contains__,
        ),
        Case(
            "fmt-c",
            FMT,
            {
                "clang-format": Tool(
                    ["--dry-run", "-Werror", "-ferror-limit=1"],
                    broken=r"^Error reading .*clang-format",
                )
            },
            (".c", ".cc", ".cpp", ".cxx", ".h", ".hpp", ".hh"),
        ),
        Case(
            "fmt-java",
            FMT,
            {"google-java-format": Tool(["--dry-run", "--set-exit-if-changed"])},
            (".java",),
        ),
        Case("fmt-kotlin", FMT, {"ktlint": Tool([])}, (".kt", ".kts")),
        Case(
            "fmt-dart",
            FMT,
            {
                "dart": Tool(
                    ["format", "--output=none", "--set-exit-if-changed"],
                    partial=(65,),
                )
            },
            (".dart",),
        ),
        Case("fmt-shell", FMT, {"shfmt": Tool(["-l"])}, (".sh", ".bash", ".bats")),
        Case(
            "fmt-terraform",
            FMT,
            {"terraform": Tool(["fmt", "-check"], ok=(0, 3), partial=(2,))},
            (".tf", ".tfvars"),
        ),
        Case(
            "fmt-php",
            FMT,
            {"mago": Tool(["format", "--check"])},
            (".php",),
        ),
        Case(
            "fmt-ruby",
            FMT,
            {
                "rubocop": Tool(
                    ["--only", "Layout", "--format", "files", "--force-exclusion"],
                    uncached=("--cache", "false"),
                    cached=rubocop_cache,
                )
            },
            (".rb",),
        ),
        Case(
            "lint-eslint",
            LINT,
            {
                "eslint": Tool(
                    ["--config", eslint_config, "--no-warn-ignored"],
                    cached=eslint_cache,
                )
            },
            lister="eslint",
        ),
        Case(
            "lint-oxlint",
            LINT,
            {"oxlint": Tool([], finished=r"^Finished in")},
            lister="oxlint",
        ),
        Case(
            "lint-ruff",
            [*LINT, "--force-exclude"],
            {
                "ruff": Tool(
                    ["check", "--quiet", "--force-exclude"],
                    uncached=("--no-cache",),
                    cached=ruff_cache,
                    broken=RUFF_BROKEN,
                )
            },
            lister="python",
        ),
        Case(
            "lint-flake8",
            [*LINT, "--force-exclude"],
            {"flake8": Tool(["--quiet"], broken=r"^Traceback|critical error")},
            lister="python",
        ),
        Case(
            "lint-shell",
            LINT,
            {"shellcheck": Tool([], partial=(2,))},
            (".sh", ".bash", ".bats"),
        ),
        Case(
            "lint-docker",
            LINT,
            {"hadolint": Tool([], broken="Error parsing your config")},
            paths=dockerfile,
        ),
        Case(
            "lint-actions",
            LINT,
            {"actionlint": Tool([f"-shellcheck={shellcheck}"])},
            paths=workflow,
        ),
        Case("lint-sql", LINT, {"sqruff": Tool(["lint"])}, (".sql",)),
        Case("lint-php", LINT, {"mago": Tool(["lint"])}, (".php",)),
        Case(
            "lint-ruby",
            LINT,
            {
                "rubocop": Tool(
                    ["--force-exclusion"],
                    uncached=("--cache", "false"),
                    cached=rubocop_cache,
                )
            },
            (".rb",),
        ),
        Case("lint-kotlin", LINT, {"ktlint": Tool([])}, (".kt", ".kts")),
        Case(
            "lint-swift",
            LINT,
            {
                "swiftlint": Tool(
                    ["lint", "--quiet", "--force-exclude"],
                    ok=(0, 2),
                    uncached=("--no-cache",),
                    cached=swiftlint_cache,
                )
            },
            lister="swiftlint",
        ),
    ]


def tree_cases(languages):
    dead = {
        "js": Case(
            "deadcode-js",
            ["deadcode", "--lang", "js"],
            {
                "knip": Tool(
                    [],
                    partial=(2,),
                    finished=r"\(\d+\)\s*$",
                    broken="^ERROR: Error loading",
                )
            },
        ),
        "python": Case(
            "deadcode-python",
            ["deadcode", "--lang", "python", "--no-deps"],
            {"vulture": Tool(["."], ok=(0, 3), partial=(1,))},
        ),
    }
    return [
        Case("startup", ["--version"], {}),
        Case("check", ["check"], {}),
        Case("fmt", [*FMT, "."], {}),
        Case("lint", LINT, {}),
        Case("spell", ["spell"], {"typos": Tool([], ok=(0, 2))}),
        Case("doctor", ["doctor"], {}),
        Case("deadcode", ["deadcode"], {}),
        *(case for language, case in dead.items() if language in languages),
        Case("grep", ["grep", PATTERN], {"rg": Tool([PATTERN])}),
        Case("files", ["files"], {"fd": Tool([])}),
        Case("loc", ["loc"], {"tokei": Tool([])}),
    ]


PATH_CASES = {
    "check": (["check"], {}),
    "spell": (["spell"], {"typos": Tool([], ok=(0, 2))}),
    "grep": (["grep", PATTERN], {"rg": Tool([PATTERN])}),
    "loc": (["loc"], {"tokei": Tool([])}),
}
CACHED = ("check", "fmt", "lint", "spell")


def command_of(case):
    return case.partition("-")[0]


def spread_evenly(files, limit_bytes, limit_files):
    kept = files
    if limit_files and len(kept) > limit_files:
        kept = [kept[index * len(kept) // limit_files] for index in range(limit_files)]
    while kept and sum(len(file.encode()) + 9 for file in kept) > limit_bytes:
        size = len(kept) * 9 // 10
        kept = (
            [kept[index * len(kept) // size] for index in range(size)] if size else []
        )
    return kept


def median_file(files, root):
    sized = sorted((os.path.getsize(root / file), file) for file in files)
    return sized[(len(sized) - 1) // 2][1]


def package_of(tracked):
    folders = sorted(
        {
            path.rpartition("/")[0]
            for path in tracked
            if "/" in path
            and path.rpartition("/")[2] in MANIFESTS
            and not NOT_A_PACKAGE.search(path.rpartition("/")[0])
        }
    )
    counted = []
    for folder in folders:
        files = sum(path.startswith(f"{folder}/") for path in tracked)
        if files >= 5:
            counted.append((files, folder))
    if len(counted) < 2:
        return None
    return sorted(counted)[(len(counted) - 1) // 2][1]


def git(root, *args):
    return subprocess.run(
        ["git", *args], cwd=root, check=True, capture_output=True
    ).stdout.decode(errors="surrogateescape")


def rust_edition(root, folder):
    chain = [folder, *folder.parents][: len(folder.relative_to(root).parts) + 1]
    member = True
    for parent in chain:
        try:
            table = tomllib.loads((parent / "Cargo.toml").read_text(errors="replace"))
        except FileNotFoundError:
            continue
        except tomllib.TOMLDecodeError:
            return None
        own = table.get("package", {}).get("edition")
        if member and "package" in table and not isinstance(own, dict):
            return own
        if "workspace" in table or (member and "package" not in table):
            return table.get("workspace", {}).get("package", {}).get("edition")
        member = False
    return None


def rust_files(root, tracked):
    files = [path for path in tracked if path.endswith(".rs")]
    editions = {
        folder: rust_edition(root, root / folder)
        for folder in {Path(path).parent for path in files}
    }
    grouped = {}
    for path in files:
        grouped.setdefault(editions[Path(path).parent], set()).add(path)
    if not grouped:
        return None, set()
    return max(grouped.items(), key=lambda item: (len(item[1]), item[0] or ""))


def tracked_files(root):
    listed = []
    for entry in git(root, "ls-files", "-s", "-z").split("\0"):
        if not entry:
            continue
        mode, path = entry.split(" ", 1)[0], entry.split("\t", 1)[1]
        if mode.startswith("100") and (root / path).is_file():
            listed.append(path)
    return sorted(listed)


def program_folders(tools_path):
    found = {name: shutil.which(name) for name in ("node", "java", "git", "ruby")}
    found = {name: path for name, path in found.items() if path}
    if wide_tools.system() == "windows":
        folders = [str(Path(path).parent) for path in found.values()]
        return [*folders, os.path.join(os.environ["SYSTEMROOT"], "System32")]
    links = tools_path / "path"
    links.mkdir(parents=True, exist_ok=True)
    programs = {
        path.name: str(path)
        for folder in SYSTEM_FOLDERS
        for path in Path(folder).iterdir()
        if path.name not in FORBIDDEN_ON_PATH
    }
    programs |= {name: os.path.realpath(path) for name, path in found.items()}
    for name, path in programs.items():
        link = links / name
        if not link.is_symlink() or os.readlink(link) != path:
            link.unlink(missing_ok=True)
            link.symlink_to(path)
    return [str(links)]


def base_env(tools_path):
    env = {
        key: value
        for key, value in os.environ.items()
        if key.upper() in KEPT_ENV or key.upper().startswith("LC_")
    }
    env["PATH"] = os.pathsep.join(program_folders(tools_path))
    for program in FORBIDDEN_ON_PATH:
        found = shutil.which(program, path=env["PATH"])
        if found:
            raise SystemExit(
                f"{found} is on the benchmark PATH, and rasp lint would build the measured repos with it"
            )
    env["RASP_TOOLS_DIR"] = str(tools_path / "managed")
    located = wide_tools.located(tools_path)
    for name in ("rustfmt", "dart"):
        if name in located:
            env[f"RASP_{name.upper()}"] = located[name][0]
    return env


def ruby_env(located):
    if "rubocop" not in located:
        return {}
    script = located["rubocop"][-1]
    home = str(Path(script).parent.parent)
    if wide_tools.system() == "windows":
        script += ".bat"
    return {"RASP_RUBOCOP": script, "GEM_PATH": home, "GEM_HOME": home}


def stop(process):
    if wide_tools.system() == "windows":
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(process.pid)],
            check=False,
            capture_output=True,
        )
        return
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def execute(argv, cwd, env, limit, output):
    output.seek(0)
    output.truncate()
    expired = threading.Event()
    start = time.perf_counter()
    process = subprocess.Popen(
        argv,
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=output,
        stderr=subprocess.STDOUT,
        start_new_session=wide_tools.system() != "windows",
    )

    def expire():
        expired.set()
        stop(process)

    timer = threading.Timer(limit, expire)
    timer.start()
    cpu = None
    try:
        if hasattr(os, "wait4"):
            _, status, usage = os.wait4(process.pid, 0)
            elapsed = time.perf_counter() - start
            process.returncode = os.waitstatus_to_exitcode(status)
            cpu = usage.ru_utime + usage.ru_stime
        else:
            process.wait()
            elapsed = time.perf_counter() - start
    finally:
        timer.cancel()
    return elapsed, cpu, process.returncode, expired.is_set()


def read_output(output):
    output.seek(0)
    return output.read().decode(errors="replace")


def handled_files(text):
    if LEFT_ALONE.search(text):
        return 0
    failed = sum(int(count.replace(",", "")) for count in UNFORMATTED.findall(text))
    counted = counted_files(text)
    return None if counted is None else counted - failed


def counted_files(text):
    formatted = [
        int(match[1].replace(",", "")) for match in HANDLED.findall(text) if match[1]
    ]
    if formatted:
        return sum(formatted)
    counts = [
        int(match[0].replace(",", "")) for match in HANDLED.findall(text) if match[0]
    ]
    return counts[-1] if counts else None


def findings(text):
    text = run.ANSI.sub("", text)
    summary = SPELLING.search(text)
    if summary:
        return int(summary[1].replace(",", "")) + int(summary[2].replace(",", ""))
    return len(TYPO.findall(text))


class TooSlow(Exception):
    def __init__(self, variant, seconds, expired):
        super().__init__(seconds)
        self.variant = variant
        self.seconds = seconds
        self.expired = expired


def variants(case, files, rasp, located, folder):
    command = command_of(case.name)
    ours = {
        "tool": "rasp",
        "argv": [rasp, *case.rasp, *files],
        "ok": (0, 1),
        "partial": (2,) if command in ("fmt", "lint") else (),
        "finished": "",
        "broken": INCOMPLETE if files and command == "lint" else "",
        "silent": command in ("fmt", "lint") and not files,
    }
    made = [
        {
            **ours,
            "cache": "cold" if command in CACHED else "none",
            "env": {"RASP_NO_CACHE": "1", **user_cache(f"{folder}/rasp-cold")},
            "emptied": f"{folder}/rasp-cold",
            "removed": SWIFTLINT_CACHES if case.name.endswith("-swift") else (),
        }
    ]
    if command in CACHED:
        made.append({**ours, "cache": "warm", "env": user_cache(f"{folder}/rasp-warm")})
    for name, tool in case.tools.items():
        modes = [("cold" if tool.cached else "none", tool.uncached, {})]
        if tool.cached:
            modes.append(("warm", *tool.cached(folder)))
        made += [
            {
                "tool": name,
                "cache": cache,
                "argv": [*located[name], *tool.args, *args, *files],
                "env": env,
                "ok": tool.ok,
                "partial": tool.partial,
                "finished": tool.finished,
                "broken": tool.broken,
                "silent": False,
            }
            for cache, args, env in modes
        ]
    return made


def status_of(variant, code, expired, text):
    if expired:
        return "over limit"
    text = run.ANSI.sub("", text)
    if (
        code != 0
        and variant["broken"]
        and re.search(variant["broken"], text, re.MULTILINE)
    ):
        return "failed"
    if (
        code != 0
        and variant["finished"]
        and not re.search(variant["finished"], text, re.MULTILINE)
    ):
        return "failed"
    if code in variant["ok"]:
        return "ok"
    return "partial" if code in variant["partial"] else "failed"


def last_lines(text, root):
    cleaned = run.ANSI.sub("", text).replace(str(root), "$REPO")
    for secret in (str(run.CACHE), str(Path.home())):
        cleaned = cleaned.replace(secret, "~")
    return "\n".join(line[:200] for line in cleaned.strip().splitlines()[-3:])


def measure(case, files, root, bench):
    group = {"case": case.name, "files": len(files) or None, "variants": []}
    with (
        tempfile.TemporaryDirectory(
            prefix="wide-", dir=bench["scratch"], ignore_cleanup_errors=True
        ) as folder,
        tempfile.TemporaryFile() as output,
    ):
        live = []
        for variant in variants(
            case, files, bench["rasp"], bench["tools"], Path(folder).as_posix()
        ):
            entry = {"tool": variant["tool"], "cache": variant["cache"]}
            group["variants"].append(entry)
            env = {**bench["env"], **variant["env"]}
            if case.name.endswith("-ruby"):
                env |= ruby_env(bench["tools"])

            def once(variant=variant, env=env):
                if "emptied" in variant:
                    shutil.rmtree(variant["emptied"], ignore_errors=True)
                    os.mkdir(variant["emptied"])
                    for path in variant["removed"]:
                        shutil.rmtree(os.path.expanduser(path), ignore_errors=True)
                return execute(variant["argv"], root, env, bench["limit"], output)

            for _ in range(WARMUPS):
                elapsed, _, code, expired = once()
                if len(files) > 1 and elapsed > bench["target"]:
                    raise TooSlow((variant["tool"], variant["cache"]), elapsed, expired)
                text = read_output(output)
                entry["status"] = status_of(variant, code, expired, text)
                if variant["silent"] and code == 2 and counted_files(text) is None:
                    entry["status"] = "failed"
                if entry["status"] in ("over limit", "failed"):
                    break
            entry["exit"] = code
            if variant["tool"] == "rasp" and files:
                entry["handled"] = handled_files(text)
            if case.name == "spell" and entry["status"] in wide_report.MEASURED:
                entry["findings"] = findings(text)
            if entry["status"] in ("partial", "failed"):
                entry["output"] = last_lines(text, root)
            if entry["status"] in wide_report.MEASURED:
                live.append((entry, once))
        if files and case.tools and len({entry["tool"] for entry, _ in live}) < 2:
            live = []
        for entry, _ in live:
            entry["runs_ms"], entry["cpu_ms"] = [], []
        for turn in range(bench["runs"]):
            for offset in range(len(live)):
                entry, once = live[(turn + offset) % len(live)]
                elapsed, cpu, code, expired = once()
                if expired:
                    entry["status"] = "over limit"
                elif code != entry["exit"] and entry["status"] != "over limit":
                    entry["status"] = "unstable"
                    entry["output"] = f"exit {code} after exit {entry['exit']}"
                entry["runs_ms"].append(round(elapsed * 1000, 3))
                if cpu is not None:
                    entry["cpu_ms"].append(cpu * 1000)
        for entry, _ in live:
            cpu = entry.pop("cpu_ms")
            if entry["status"] not in wide_report.MEASURED:
                del entry["runs_ms"]
            elif cpu:
                entry["cpu_ms"] = round(statistics.median(cpu), 1)
    return group


def measure_within_target(case, files, root, bench):
    before = None
    while True:
        try:
            return measure(case, files, root, bench)
        except TooSlow as slow:
            if (
                before
                and before.variant == slow.variant
                and not slow.expired
                and slow.seconds > MOSTLY_START_UP * before.seconds
            ):
                return measure(case, files, root, {**bench, "target": math.inf})
            before = slow
            size = max(1, int(len(files) * 0.9 * bench["target"] / slow.seconds))
            files = [files[index * len(files) // size] for index in range(size)]


def lists(root, tracked, cases, located):
    found, errors = {}, {}
    keep = set(tracked)
    listers = {
        "prettier": lambda: run.node_files("prettier", root),
        "eslint": lambda: run.node_files("eslint", root),
        "biome": lambda: run.biome_files(root, *located["biome"]),
        "oxlint": lambda: run.oxlint_files(root, *located["oxlint"]),
        "python": lambda: run.python_files(root, *located["ruff"], check=True),
        "swiftlint": lambda: (
            swiftlint_files(located["swiftlint"], root)
            if any(path.endswith(".swift") for path in tracked)
            else []
        ),
    }
    named = {}
    for case in cases:
        if case.lister and case.lister not in named:
            try:
                named[case.lister] = [
                    file.replace(os.sep, "/") for file in listers[case.lister]()
                ]
            except subprocess.CalledProcessError as error:
                named[case.lister] = []
                errors[case.lister] = last_lines(
                    f"{error.stdout or ''}\n{error.stderr or ''}", root
                )
        if case.lister:
            if case.lister in errors:
                errors[case.name] = errors[case.lister]
            files = [file for file in named[case.lister] if file in keep]
        else:
            wanted = case.paths or (
                lambda path, case=case: path.endswith(case.suffixes)
            )
            files = [
                file for file in tracked if wanted(file) and not VENDORED.search(file)
            ]
        found[case.name] = sorted(files)
    return found, errors


def swiftlint_files(swiftlint, root):
    listed = run.sh(
        [*swiftlint, "lint", "--no-cache", "--benchmark"], cwd=root, check=False
    )
    reports = sorted(root.glob("benchmark_files_*.txt"))
    lines = [line for path in reports for line in path.read_text().splitlines()]
    for path in root.glob("benchmark_*_*.txt"):
        path.unlink()
    if not reports and "No lintable files found" not in listed.stderr:
        raise subprocess.CalledProcessError(
            listed.returncode, "swiftlint", listed.stdout, listed.stderr
        )
    return run.relative([line.partition(": ")[2] for line in lines], root)


def steal():
    stat = Path("/proc/stat")
    if not stat.exists():
        return None
    return [int(value) for value in stat.read_text().split("\n", 1)[0].split()[1:9]]


def steal_percent(before):
    after = steal()
    if before is None or after is None:
        return None
    spent = [b - a for a, b in zip(before, after, strict=True)]
    return round(100 * spent[7] / sum(spent), 2) if sum(spent) else None


def bench_repo(repo, root, bench):
    start, before = time.monotonic(), steal()
    tracked = tracked_files(root)
    cases = file_cases(
        run.eslint_config(), *bench["tools"]["shellcheck"], *rust_files(root, tracked)
    )
    named, errors = lists(root, tracked, cases, bench["tools"])
    package = package_of(tracked)
    result = {
        **{key: repo[key] for key in ("name", "language", "url", "commit")},
        "tracked_files": len(tracked),
        "package": package,
        "groups": [],
    }
    if errors:
        result["list_errors"] = errors
    languages = set()
    if named["lint-oxlint"] and "package.json" in tracked:
        languages.add("js")
    if named["lint-ruff"]:
        languages.add("python")
    byte_limit = LIST_BYTES[wide_tools.system()]

    def add(scope, case, files, listed):
        began = time.monotonic()
        group = {"scope": scope, **measure_within_target(case, files, root, bench)}
        if bench["verbose"]:
            print(wide_report.progress(group, time.monotonic() - began), flush=True)
        dirty = git(root, "status", "--porcelain", "--untracked-files=no")
        if dirty.strip():
            group["changed"] = dirty.strip().splitlines()[:5]
        git(root, "checkout", "-q", "--", ".")
        git(root, "clean", "-qfdx")
        result["groups"].append({"listed": listed, **group})

    for case in tree_cases(languages):
        add("repo", case, [], None)
    for case in cases:
        files = named[case.name]
        if not files:
            continue
        kept = spread_evenly(files, byte_limit, bench["max_files"])
        add("repo", case, kept, len(files))
        add("file", case, [median_file(files, root)], 1)
        inside = [file for file in files if package and file.startswith(f"{package}/")]
        if inside:
            add(
                "package",
                case,
                spread_evenly(inside, byte_limit, bench["max_files"]),
                len(inside),
            )
    one = median_file(tracked, root) if tracked else None
    for scope, path in (("file", one), ("package", package)):
        if path:
            for name, (command, tools) in PATH_CASES.items():
                add(scope, Case(name, command, tools), [path], None)
    result["steal_percent"] = steal_percent(before)
    result["bench_s"] = round(time.monotonic() - start, 1)
    return result


def distinct(repos):
    seen, kept = set(), []
    for repo in repos:
        key = (repo["name"].rpartition("/")[2].lower(), repo["language"])
        if key not in seen and repo["commit"] not in seen:
            seen |= {key, repo["commit"]}
            kept.append(repo)
    return kept


def across_languages(repos):
    turns = {}
    keyed = []
    for repo in repos:
        turn = turns.get(repo["language"], 0)
        turns[repo["language"]] = turn + 1
        keyed.append((turn, len(keyed), repo))
    return [repo for _, _, repo in sorted(keyed, key=lambda item: item[:2])]


def select(only, count, shard):
    repos = across_languages(distinct(run.load_manifest()))
    if only:
        wanted = {name.strip() for name in only if name.strip()}
        unknown = wanted - {repo["name"] for repo in repos}
        if unknown:
            raise SystemExit(f"not in eval/repos.toml: {', '.join(sorted(unknown))}")
        return [repo for repo in repos if repo["name"] in wanted]
    index, total = (int(part) for part in shard.split("/"))
    if not 1 <= index <= total:
        raise SystemExit(f"shard {shard} is not between 1/{total} and {total}/{total}")
    return (repos[:count] if count else repos)[index - 1 :: total]


def processor():
    system = wide_tools.system()
    if system == "linux":
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    if system == "macos":
        return run.sh(["sysctl", "-n", "machdep.cpu.brand_string"]).stdout.strip()
    return os.environ.get("PROCESSOR_IDENTIFIER", "unknown")


def machine(bench, tools_path):
    return {
        "runner": bench["runner"],
        "cpu": processor(),
        "cores": os.cpu_count(),
        "rasp": run.sh([bench["rasp"], "--version"]).stdout.strip(),
        "rasp_commit": bench["commit"],
        "runs": bench["runs"],
        "limit_s": bench["limit"],
        "target_s": bench["target"],
        "max_files": bench["max_files"],
        "date": time.strftime("%Y-%m-%d", time.gmtime()),
        "tools": wide_tools.versions(wide_tools.located(tools_path)),
    }


def planned_repos(text):
    if not text:
        return {}
    counts = {job["system"]: job["count"] for job in plan(text)[0]}
    return {
        system: [repo["name"] for repo in select(None, count, "1/1")]
        for system, count in counts.items()
    }


def plan(text):
    jobs, targets = [], []
    for part in filter(None, (part.strip() for part in text.split(","))):
        match = re.fullmatch(r"(linux|macos|windows)=(\d+)/(\d+)", part)
        if not match or int(match[2]) < int(match[3]) or int(match[3]) < 1:
            raise SystemExit(
                f"{part!r} is not a runner, its repos and its shards, such as linux=300/20"
            )
        system, count, shards = match[1], int(match[2]), int(match[3])
        target, image = RUNNERS[system]
        targets.append(target)
        jobs += [
            {
                "system": system,
                "image": image,
                "target": target,
                "count": count,
                "shard": f"{index}/{shards}",
                "id": f"{system}-{index}",
            }
            for index in range(1, shards + 1)
        ]
    if not jobs or len(jobs) > 256 or len(set(targets)) != len(targets):
        raise SystemExit(
            f"{text!r} makes {len(jobs)} jobs, not 1 to 256 on distinct runners"
        )
    return jobs, targets


def cmd_plan(args):
    jobs, targets = plan(args.plan)
    print(f"jobs={json.dumps(jobs)}")
    print(f"targets={json.dumps(targets)}")


def cmd_tools(args):
    failed = wide_tools.install(run.TOOLS)
    wide_tools.warm_up_managed_tools(run.rasp_binary(), base_env(run.TOOLS))
    print(wide_tools.describe(run.TOOLS))
    missing = missing_tools(wide_tools.located(run.TOOLS))
    if failed or missing:
        raise SystemExit(f"could not install {', '.join(sorted({*failed, *missing}))}")


def missing_tools(located):
    cases = [*file_cases("", ""), *tree_cases({"js", "python"})]
    return {tool for case in cases for tool in case.tools} - set(located)


def cmd_bench(args):
    out = Path(args.out) if args.out else RESULTS / args.runner
    out.mkdir(parents=True, exist_ok=True)
    env = base_env(run.TOOLS)
    located = wide_tools.located(run.TOOLS)
    if missing_tools(located):
        raise SystemExit("run `python3 eval/wide.py tools` first")
    bench = {
        "rasp": os.path.abspath(run.rasp_binary()),
        "commit": args.rasp_commit,
        "runner": args.runner,
        "env": env,
        "tools": located,
        "runs": args.runs,
        "limit": args.limit,
        "target": args.target,
        "max_files": args.max_files,
        "scratch": args.scratch,
        "verbose": args.verbose,
    }
    about = json.loads(json.dumps(machine(bench, run.TOOLS)))
    repos = select(args.only, args.count, args.shard)
    failures = []
    for index, repo in enumerate(repos, 1):
        dest = out / f"{run.slug(repo['name'])}.json"
        if dest.exists() and not args.force:
            old = json.loads(dest.read_text())
            differ = [
                key for key in wide_report.SHARED if old["machine"][key] != about[key]
            ]
            if differ:
                raise SystemExit(
                    f"{dest} was measured with another {', '.join(differ)}; use --force or another --out"
                )
            if "error" not in old:
                continue
        try:
            root = run.clone(repo)
            result = bench_repo(repo, root, bench)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            failures.append(repo["name"])
            traceback.print_exc()
            result = {
                **{key: repo[key] for key in ("name", "language", "url", "commit")},
                "error": type(error).__name__,
                "groups": [],
            }
        finally:
            if not args.keep:
                shutil.rmtree(
                    run.CACHE / "repos" / run.slug(repo["name"]), ignore_errors=True
                )
        partial = dest.with_suffix(".part")
        partial.write_text(wide_report.dump({"machine": about, **result}))
        partial.replace(dest)
        print(
            f"[{index}/{len(repos)}] {repo['name']} {len(result['groups'])} groups in {result.get('bench_s', 0):.0f}s",
            flush=True,
        )
    if failures:
        raise SystemExit(f"could not measure {', '.join(failures)}")


def main():
    parser = argparse.ArgumentParser(
        description="Benchmark every rasp command in every scope against the tools it replaces"
    )
    sub = parser.add_subparsers(dest="command", required=True)
    tools = sub.add_parser("tools", help="Install every pinned reference tool")
    tools.set_defaults(action=cmd_tools)
    planned = sub.add_parser("plan", help="Print the jobs of a run on GitHub runners")
    planned.add_argument("plan", help="Such as linux=300/20,macos=60/5,windows=60/6")
    planned.set_defaults(action=cmd_plan)
    bench = sub.add_parser("bench", help="Measure the pinned repos")
    bench.add_argument("--only", nargs="*", help="Only these repo names")
    bench.add_argument("--count", type=int, default=0, help="Only the first N repos")
    bench.add_argument("--shard", default="1/1", help="Run part K of N, as K/N")
    bench.add_argument("--runs", type=int, default=RUNS, help="Timed runs per number")
    bench.add_argument(
        "--limit", type=float, default=10, help="Seconds one run may take"
    )
    bench.add_argument(
        "--target",
        type=float,
        default=1,
        help="Shorten a file list until every tool finishes one run in this many seconds or start-up is most of its time",
    )
    bench.add_argument(
        "--max-files",
        type=int,
        default=0,
        help="Take at most this many files of a list, evenly spread; 0 takes all",
    )
    bench.add_argument(
        "--runner", default=wide_tools.runner(), help="Name of the runner"
    )
    bench.add_argument(
        "--rasp-commit", required=True, help="Commit the rasp binary was built from"
    )
    bench.add_argument("--out", help="Results directory")
    bench.add_argument("--scratch", help="Directory for caches written while measuring")
    bench.add_argument("--force", action="store_true", help="Measure again")
    bench.add_argument("--verbose", action="store_true", help="Print every group")
    bench.add_argument("--keep", action="store_true", help="Keep the clones")
    bench.set_defaults(action=cmd_bench)
    report = sub.add_parser("report", help="Write the site data")
    report.add_argument("--results", default=str(RESULTS), help="Results directory")
    report.add_argument("--summary", help="Write the data here instead")
    report.add_argument("--markdown", help="Also write the tables to this file")
    report.add_argument(
        "--planned", help="Name the repos of this plan that have no result"
    )
    report.set_defaults(
        action=lambda args: wide_report.cmd_report(args, planned_repos(args.planned))
    )
    args = parser.parse_args()
    args.action(args)


if __name__ == "__main__":
    main()
