import http.client
import json
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run

GITHUB = "https://github.com"
JS_PACKAGES = [
    package
    for tool in ("prettier", "eslint", "knip")
    for package in run.JS_PACKAGES[tool]
]
PY_PACKAGES = [
    *(package for packages in run.PY_PACKAGES.values() for package in packages),
    "vulture==2.16",
    "clang-format==23.1.8",
]
RUST = "1.100.1"
RUBOCOP = "1.93.0"
TOKEI = "15.0.0"
NODE_SCRIPTS = {
    "prettier": ("prettier", "bin/prettier.cjs"),
    "eslint": ("eslint", "bin/eslint.js"),
    "knip": ("knip", "bin/knip.js"),
}
PYTHON_COMMANDS = ("ruff", "black", "flake8", "vulture", "clang-format")
RELEASES = {
    "rg": (
        "16.0.0",
        f"{GITHUB}/BurntSushi/ripgrep/releases/download/{{version}}/ripgrep-{{version}}-{{platform}}",
        {
            "linux": "x86_64-unknown-linux-musl.tar.gz",
            "macos": "aarch64-apple-darwin.tar.gz",
            "windows": "x86_64-pc-windows-msvc.zip",
        },
    ),
    "fd": (
        "10.5.2",
        f"{GITHUB}/sharkdp/fd/releases/download/v{{version}}/fd-v{{version}}-{{platform}}",
        {
            "linux": "x86_64-unknown-linux-musl.tar.gz",
            "macos": "aarch64-apple-darwin.tar.gz",
            "windows": "x86_64-pc-windows-msvc.zip",
        },
    ),
    "typos": (
        "1.53.0",
        f"{GITHUB}/crate-ci/typos/releases/download/v{{version}}/typos-v{{version}}-{{platform}}",
        {
            "linux": "x86_64-unknown-linux-musl.tar.gz",
            "macos": "aarch64-apple-darwin.tar.gz",
            "windows": "x86_64-pc-windows-msvc.zip",
        },
    ),
    "biome": (
        "2.6.11",
        f"{GITHUB}/biomejs/biome/releases/download/%40biomejs%2Fbiome%40{{version}}/biome-{{platform}}",
        {"linux": "linux-x64", "macos": "darwin-arm64", "windows": "win32-x64.exe"},
    ),
    "oxlint": (
        "1.98.0",
        f"{GITHUB}/oxc-project/oxc/releases/download/oxlint_v{{version}}/oxlint-{{platform}}",
        {
            "linux": "x86_64-unknown-linux-gnu.tar.gz",
            "macos": "aarch64-apple-darwin.tar.gz",
            "windows": "x86_64-pc-windows-msvc.zip",
        },
    ),
    "shfmt": (
        "3.15.0",
        f"{GITHUB}/mvdan/sh/releases/download/v{{version}}/shfmt_v{{version}}_{{platform}}",
        {
            "linux": "linux_amd64",
            "macos": "darwin_arm64",
            "windows": "windows_amd64.exe",
        },
    ),
    "shellcheck": (
        "0.12.0",
        f"{GITHUB}/koalaman/shellcheck/releases/download/v{{version}}/shellcheck-v{{version}}.{{platform}}",
        {
            "linux": "linux.x86_64.tar.gz",
            "macos": "darwin.aarch64.tar.gz",
            "windows": "zip",
        },
    ),
    "hadolint": (
        "2.16.1",
        f"{GITHUB}/hadolint/hadolint/releases/download/v{{version}}/hadolint-{{platform}}",
        {
            "linux": "linux-x86_64",
            "macos": "macos-arm64",
            "windows": "windows-x86_64.exe",
        },
    ),
    "actionlint": (
        "1.7.12",
        f"{GITHUB}/rhysd/actionlint/releases/download/v{{version}}/actionlint_{{version}}_{{platform}}",
        {
            "linux": "linux_amd64.tar.gz",
            "macos": "darwin_arm64.tar.gz",
            "windows": "windows_amd64.zip",
        },
    ),
    "sqruff": (
        "0.44.0",
        f"{GITHUB}/quarylabs/sqruff/releases/download/v{{version}}/sqruff-{{platform}}",
        {
            "linux": "linux-x86_64-musl.tar.gz",
            "macos": "darwin-aarch64.tar.gz",
            "windows": "windows-x86_64.zip",
        },
    ),
    "gofmt": (
        "1.27.5",
        "https://proxy.golang.org/golang.org/toolchain/@v/v0.0.1-go{version}.{platform}.zip",
        {
            "linux": "linux-amd64",
            "macos": "darwin-arm64",
            "windows": "windows-amd64",
        },
    ),
    "ktlint": (
        "2.0.0",
        f"{GITHUB}/pinterest/ktlint/releases/download/{{version}}/ktlint",
        {"linux": "", "macos": "", "windows": ""},
    ),
    "google-java-format": (
        "2.0.0",
        f"{GITHUB}/google/google-java-format/releases/download/v{{version}}/google-java-format_{{platform}}",
        {
            "linux": "linux-x86-64",
            "macos": "darwin-arm64",
            "windows": "windows-x86-64.exe",
        },
    ),
    "dart": (
        "3.14.4",
        "https://storage.googleapis.com/dart-archive/channels/stable/release/{version}/sdk/dartsdk-{platform}-release.zip",
        {"linux": "linux-x64", "macos": "macos-arm64", "windows": "windows-x64"},
    ),
    "terraform": (
        "1.17.3",
        "https://releases.hashicorp.com/terraform/{version}/terraform_{version}_{platform}.zip",
        {
            "linux": "linux_amd64",
            "macos": "darwin_arm64",
            "windows": "windows_amd64",
        },
    ),
    "swiftlint": (
        "0.65.1",
        f"{GITHUB}/realm/SwiftLint/releases/download/{{version}}/{{platform}}",
        {
            "linux": "swiftlint_linux_amd64.zip",
            "macos": "portable_swiftlint.zip",
            "windows": "SwiftLint.amd64.zip",
        },
    ),
    "mago": (
        "1.66.3",
        f"{GITHUB}/carthage-software/mago/releases/download/{{version}}/mago-{{version}}-{{platform}}",
        {
            "linux": "x86_64-unknown-linux-gnu.tar.gz",
            "macos": "aarch64-apple-darwin.tar.gz",
            "windows": "x86_64-pc-windows-msvc.zip",
        },
    ),
}
EXECUTABLES = {"swiftlint": {"linux": "swiftlint-static"}}
SAMPLES = {
    "a.sh": "echo hi\n",
    "Dockerfile": "FROM alpine:3.20\n",
    ".github/workflows/a.yml": "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n",
    "a.swift": "let a = 1\n",
    "a.kt": "val a = 1\n",
    "a.tf": 'variable "a" {}\n',
    "a.c": "int a;\n",
    "A.java": "class A {}\n",
    "a.proto": 'syntax = "proto3";\npackage a;\n',
    "a.php": "<?php\n\necho 1;\n",
}


def system():
    return {"Linux": "linux", "Darwin": "macos", "Windows": "windows"}[
        platform.system()
    ]


def runner():
    machine = {"amd64": "x64", "x86_64": "x64", "aarch64": "arm64"}.get(
        platform.machine().lower(), platform.machine().lower()
    )
    return f"{system()}-{machine}"


def exe(name):
    return f"{name}.exe" if system() == "windows" else name


def python_bin(tools):
    return tools / "py" / ("Scripts" if system() == "windows" else "bin")


def download(url, dest):
    for attempt in range(4):
        try:
            with (
                urllib.request.urlopen(url, timeout=60) as body,
                dest.open("wb") as out,
            ):
                shutil.copyfileobj(body, out)
            return
        except (OSError, http.client.HTTPException):
            if attempt == 3:
                raise
            time.sleep(2**attempt)


def unpack(archive, dest):
    if archive.name.endswith(".zip"):
        with zipfile.ZipFile(archive) as opened:
            opened.extractall(dest)
        return True
    if archive.name.endswith((".tar.gz", ".tar.xz")):
        with tarfile.open(archive) as opened:
            opened.extractall(dest, filter="data")
        return True
    return False


def release(name, tools):
    version, template, platforms = RELEASES[name]
    url = template.format(version=version, platform=platforms[system()])
    home = tools / "bin" / f"{name}-{version}"
    marker = home / ".done"
    if not marker.exists():
        shutil.rmtree(home, ignore_errors=True)
        home.mkdir(parents=True)
        archive = home / url.rsplit("/", 1)[1]
        download(url, archive)
        if unpack(archive, home):
            archive.unlink()
        else:
            archive.replace(home / exe(name))
        marker.write_text(url)
    found = find(name, home)
    if system() != "windows":
        for file in found.parent.iterdir():
            if file.is_file():
                file.chmod(0o755)
    return found


def find(name, home):
    wanted = EXECUTABLES.get(name, {}).get(system(), exe(name))
    found = [
        file
        for file in home.rglob(f"{Path(wanted).stem}*")
        if file.is_file()
        and (
            file.name == wanted
            or (name == "oxlint" and file.name.startswith("oxlint-"))
        )
    ]
    if not found:
        raise FileNotFoundError(f"{wanted} is not in {home}")
    return min(found, key=lambda file: (len(file.parts), str(file)))


def install_js(tools):
    home = tools / "js"
    marker = home / ".wide"
    wanted = " ".join(JS_PACKAGES)
    if marker.exists() and marker.read_text() == wanted:
        return
    home.mkdir(parents=True, exist_ok=True)
    (home / "package.json").write_text('{"private": true}\n')
    npm = shutil.which("npm")
    subprocess.run(
        [
            npm,
            "install",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--prefix",
            str(home),
            *JS_PACKAGES,
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    marker.write_text(wanted)


def install_py(tools):
    home = tools / "py"
    marker = home / ".wide"
    wanted = " ".join(PY_PACKAGES)
    if marker.exists() and marker.read_text() == wanted:
        return
    subprocess.run([sys.executable, "-m", "venv", str(home)], check=True)
    subprocess.run(
        [
            str(python_bin(tools) / exe("python")),
            "-m",
            "pip",
            "install",
            "-q",
            "--retries",
            "4",
            *PY_PACKAGES,
        ],
        check=True,
    )
    marker.write_text(wanted)


def install_tokei(tools):
    home = tools / "bin" / f"tokei-{TOKEI}"
    if not (home / "bin" / exe("tokei")).exists():
        subprocess.run(
            [
                "cargo",
                "install",
                "tokei",
                "--version",
                TOKEI,
                "--locked",
                "--root",
                str(home),
            ],
            check=True,
        )


def install_rubocop(tools):
    home = tools / f"rubocop-{RUBOCOP}"
    gem = shutil.which("gem")
    if gem and not (home / "bin").exists():
        subprocess.run(
            [
                gem,
                "install",
                "rubocop",
                "-v",
                RUBOCOP,
                "--no-document",
                "--install-dir",
                str(home),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )


def install_rustfmt(tools):
    run.sh(
        [
            "rustup",
            "toolchain",
            "install",
            RUST,
            "--profile=minimal",
            "--component=rustfmt",
            "--no-self-update",
        ]
    )


def install(tools):
    failed = {}
    tools.mkdir(parents=True, exist_ok=True)
    steps = {
        "js": install_js,
        "py": install_py,
        "tokei": install_tokei,
        "rubocop": install_rubocop,
        "rustfmt": install_rustfmt,
        **{name: lambda home, name=name: release(name, home) for name in RELEASES},
    }

    def attempt(name):
        start = time.monotonic()
        try:
            steps[name](tools)
        except (
            OSError,
            subprocess.CalledProcessError,
            http.client.HTTPException,
        ) as error:
            failed[name] = str(error)
        state = "failed" if name in failed else "ready"
        print(f"{name:20} {state} {time.monotonic() - start:6.1f}s", flush=True)

    with ThreadPoolExecutor(8) as pool:
        list(pool.map(attempt, steps))
    return failed


def located(tools):
    found = {}
    node = shutil.which("node")
    for name, (package, script) in NODE_SCRIPTS.items():
        path = tools / "js" / "node_modules" / package / script
        if node and path.exists():
            found[name] = [os.path.realpath(node), str(path)]
    for name in PYTHON_COMMANDS:
        path = python_bin(tools) / exe(name)
        if path.exists():
            found[name] = [str(path)]
    native = next(
        (tools / "py").rglob(f"clang_format/data/bin/{exe('clang-format')}"), None
    )
    if native:
        found["clang-format"] = [str(native)]
    for name in RELEASES:
        home = tools / "bin" / f"{name}-{RELEASES[name][0]}"
        if (home / ".done").exists():
            found[name] = [str(find(name, home))]
    java = shutil.which("java")
    if "ktlint" in found:
        if java:
            found["ktlint"] = [os.path.realpath(java), "-jar", *found["ktlint"]]
        else:
            del found["ktlint"]
    tokei = tools / "bin" / f"tokei-{TOKEI}" / "bin" / exe("tokei")
    if tokei.exists():
        found["tokei"] = [str(tokei)]
    rubocop = tools / f"rubocop-{RUBOCOP}" / "bin" / "rubocop"
    ruby = shutil.which("ruby")
    if ruby and rubocop.exists():
        found["rubocop"] = [os.path.realpath(ruby), str(rubocop)]
    rustup = shutil.which("rustup")
    if rustup:
        which = run.sh([rustup, "which", "--toolchain", RUST, "rustfmt"], check=False)
        if which.returncode == 0:
            found["rustfmt"] = [which.stdout.strip()]
    return found


def versions(found):
    known = {
        **{name: release[0] for name, release in RELEASES.items()},
        "tokei": TOKEI,
        "rubocop": RUBOCOP,
    }
    for package in JS_PACKAGES:
        name, _, version = package.rpartition("@")
        known[name] = version
    for package in PY_PACKAGES:
        name, _, version = package.partition("==")
        known[name] = version
    if "rustfmt" in found:
        known["rustfmt"] = run.sh([*found["rustfmt"], "--version"]).stdout.split()[1]
    return {name: known[name] for name in sorted(known) if name in found}


def warm_up_managed_tools(rasp, env):
    with tempfile.TemporaryDirectory(prefix="rasp-wide-tools-") as folder:
        root = Path(folder)
        for name, text in SAMPLES.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)
        for command in (["fmt", "--check", "."], ["lint"], ["doctor"]):
            done = subprocess.run(
                [rasp, *command],
                cwd=root,
                env=env,
                check=False,
                capture_output=True,
                text=True,
                errors="replace",
            )
            print(f"rasp {command[0]} exit {done.returncode}", flush=True)
            for line in done.stderr.splitlines():
                if "could not" in line or "not installed" in line:
                    print(f"  {line}", flush=True)


def describe(tools):
    return json.dumps(versions(located(tools)), indent=1)
