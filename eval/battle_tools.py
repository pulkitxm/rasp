import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from pathlib import Path

import run
import wide
import wide_tools
from twice import BROKEN_CONFIG

JUDGES = Path(__file__).resolve().parent / "battle"
RELEASES = {"dart": "3.14.5", "mago": "1.74.1", "sqruff": "0.46.0"}
PACKAGES = {"ruff": "0.17.8"}
RUST = "1.101.0"
BUILT_IN = {"mago": "1.66.3", "sqruff": "0.44.0"}
SWIFTFORMAT = "0.64.8"
OXFMT = "0.85.0"
SWIFT = "6.4.4"
SWIFT_IMAGE = f"{SWIFT}-noble"
REGISTRY = "https://registry-1.docker.io/v2/library/swift"
TOKEN = "https://auth.docker.io/token?service=registry.docker.io&scope=repository:library/swift:pull"
OTHER = {
    **dict.fromkeys(
        (
            "javascript",
            "typescript",
            "css",
            "scss",
            "less",
            "json",
            "markdown",
            "mdx",
            "yaml",
            "graphql",
            "html",
            "vue",
            "svelte",
            "astro",
        ),
        "prettier",
    ),
    "python": "ruff",
    "go": "gofmt",
    "rust": "rustfmt",
    "java": "google-java-format",
    "kotlin": "ktlint",
    "swift": "swift-format",
    "c": "clang-format",
    "cpp": "clang-format",
    "ruby": "rubocop",
    "php": "mago",
    "dart": "dart",
    "shell": "shfmt",
    "sql": "sqruff",
    "terraform": "terraform",
}
PEERS = {
    "black": ("python",),
    "oxfmt": (
        "javascript",
        "typescript",
        "css",
        "scss",
        "less",
        "json",
        "markdown",
        "yaml",
        "graphql",
        "html",
        "vue",
    ),
    "swiftformat": ("swift",),
}
METER = str(Path(__file__).resolve().parent / "battle_meter.py")
PLUGINS = ("prettier-plugin-svelte", "prettier-plugin-astro")
ARGUMENTS = {
    "rasp": ["fmt"],
    "biome": ["format", "--write", "--colors=off", "--max-diagnostics=none"],
    "ruff": ["format", "--no-cache"],
    "black": ["--quiet", "--no-cache", "--workers=1"],
    "swiftformat": ["--cache", "ignore", "--quiet"],
    "gofmt": ["-w"],
    "rustfmt": ["--config=skip_children=true"],
    "google-java-format": ["--replace"],
    "ktlint": ["--format", "--log-level=error"],
    "swift-format": ["format", "--in-place"],
    "clang-format": ["-i"],
    "rubocop": ["--autocorrect", "--only", "Layout", "--cache", "false"],
    "mago": [],
    "dart": ["format"],
    "shfmt": ["-w"],
    "sqruff": [
        f"--config={Path(__file__).resolve().parent / 'battle' / 'sqruff.cfg'}",
        "fix",
    ],
    "terraform": ["fmt"],
    "oxfmt": ["--write"],
}
SQL_DIALECTS = "postgres", "mysql", "oracle", "sqlite", "tsql", "bigquery"
REFUSALS = {
    "prettier": r"^\[error\] (?P<path>[^:\n]+): (?P<why>.*)",
    "ruff": r"^error: Failed to (?:parse|format) (?P<path>[^:\n]+):(?P<why>.*)",
    "black": r"^error: (?:cannot (?:parse|format))(?: for target version \S+)?:? (?P<path>[^:\n]+):(?P<why>.*)",
    "swiftformat": r"^error: (?P<why>.*) in (?P<path>[^:\n]+\.swift)",
    "oxfmt": r"^(?P<why>.*)\n\s*,-\[(?P<path>[^:\]\n]+):",
    "gofmt": r"^(?P<path>[^:\n]+\.go):\d+:\d+: (?P<why>.*)",
    "rustfmt": r"^(?P<why>error.*)\n\s*--> (?:\./)?(?P<path>[^:\n]+):",
    "biome": r"^(?P<path>\S+?)(?::\d+:\d+)? (?P<why>parse|format) ━",
    "google-java-format": r"^(?P<path>[^:\n]+\.java):(?:\d+:\d+: )?(?P<why>error.*)",
    "ktlint": r"^(?P<path>[^:\n]+\.kts?):\d+:\d+: (?P<why>Not a valid Kotlin file.*)",
    "swift-format": r"^(?P<path>[^:\n]+\.swift):(?P<why>.*error.*)",
    "clang-format": r"^(?P<path>[^:\n]+): (?P<why>error.*)",
    "rubocop": r"^(?P<path>[^:\n]+\.rb):\d+:\d+: (?P<why>[FE]: .*)",
    "mago": r"(?P<why>(?:error|Failed)[^\n]*?)[`' ](?P<path>[^`'\s:]+\.php)",
    "dart": r"^Could not format because the source could not be parsed:(?P<why>)[\s\S]*?line \d+, column \d+ of (?P<path>[^:\n]+):",
    "shfmt": r"^(?P<path>[^:\n]+):\d+:\d+: (?P<why>.*)",
    "sqruff": r"^== \[(?P<path>[^\]]+)\] FAIL\n(?P<why>(?:L: .*\n)*?L: .*(?:PRS|LXR|\?\?\?\?).*)",
    "terraform": r"^(?P<why>Error: .*)\n\n\s*on (?P<path>\S+) line",
}
GAVE_UP = re.compile(
    r"^\[error\] (?:Invalid configuration|Cannot find (?:package|module))|^error: Failed to parse \S+\.toml|^ruff failed|^\s*ERROR PHP version",
    re.MULTILINE,
)
CRASHED = re.compile(
    r"^Traceback \(most recent|panicked at|^Unhandled exception|StackOverflowError|"
    r"^Exception in thread|Fatal error: |JavaScript heap out of memory|An internal error occurred",
    re.MULTILINE,
)


def other(name, kind):
    return name if name == "biome" or name in PEERS else OTHER[kind]


def nearest(root, path, name):
    for folder in Path(path).parents:
        try:
            return (root / folder / name).read_text(errors="replace")
        except OSError:
            continue
    return ""


def lowest(text, pattern):
    found = re.search(pattern, text, re.MULTILINE)
    versions = re.findall(r"(?<![\d.<])(\d+)(?:\.(\d+))?", found[1]) if found else []
    return (
        ".".join(map(str, min((int(a), int(b or 0)) for a, b in versions)))
        if versions
        else ""
    )


class Tool:
    def __init__(self, name, command, version):
        self.name, self.command, self.version = name, command, version

    def groups(self, root, files):
        grouped = {}
        for path in files:
            grouped.setdefault(self.settings(root, path), []).append(path)
        return [(list(extra), found) for extra, found in grouped.items()]

    def settings(self, root, path):
        if self.name == "rustfmt":
            edition = wide.rust_edition(root, (root / path).parent) or "2015"
            return (f"--edition={edition}",)
        if self.name == "dart":
            sdk = lowest(nearest(root, path, "pubspec.yaml"), r"^\s+sdk:(.*)$")
            width = re.search(
                r"^formatter:\n(?:[ #].*\n)*?\s+page_width:\s*(\d+)",
                nearest(root, path, "analysis_options.yaml"),
                re.MULTILINE,
            )
            return (
                *((f"--language-version={sdk}",) if sdk else ()),
                *((f"--page-width={width[1]}",) if width else ()),
            )
        if self.name == "mago":
            php = lowest(nearest(root, path, "composer.json"), r'"php"\s*:\s*"([^"]*)"')
            version = php if php and int(php.partition(".")[0]) >= 8 else "8.0"
            return ("--php-version", version, "format")
        if self.name == "prettier" and path.endswith(".astro"):
            astro = lowest(
                nearest(root, path, "package.json"), r'"astro"\s*:\s*"([^"]*\d[^"]*)"'
            )
            if astro and int(astro.partition(".")[0]) < 7:
                return ("--astro-compress-html=html",)
        return ()

    def crashed(self, code, text):
        if code < 0 or code in (101, 134, 137, 139):
            return True
        return self.name != "rasp" and bool(CRASHED.search(text))

    def only_refused(self, code, text):
        return self.name == "rustfmt" and code == 101 and not CRASHED.search(text)

    def gave_up(self, text):
        if self.name == "rasp" and re.search(r"^failed /", text, re.MULTILINE):
            return True
        return bool(GAVE_UP.search(text) or BROKEN_CONFIG.search(text))

    def refused(self, text, files):
        known, found = set(files), {}
        for match in re.finditer(REFUSALS[self.name], text, re.MULTILINE):
            path = match["path"].strip().removeprefix("./")
            if path in known:
                found.setdefault(path, match["why"].strip()[:300])
        if self.name == "clang-format":
            for match in re.finditer(
                r"^(?P<why>Configuration file.* Objective-C): (?P<folder>.*)/",
                text,
                re.MULTILINE,
            ):
                for path in files:
                    if path.startswith(f"{match['folder']}/") and path.endswith(
                        (".mm", ".m")
                    ):
                        found[path] = match["why"]
        return found


def named(line, known):
    words = line.split(" ")
    for start in range(len(words)):
        for end in range(len(words), start, -1):
            name = re.sub(r"(?::\d+)*:?$", "", " ".join(words[start:end]))
            if name in known:
                return name, line.partition(name)[2].lstrip(": ")
    return None, ""


def named_by_rasp(tool, base, files):
    refused, left = {}, {}
    known = set(files)
    for start in range(0, len(files), 1000):
        out = subprocess.run(
            [
                *tool.command,
                "--check",
                "--output-format",
                "json",
                *files[start : start + 1000],
            ],
            cwd=base,
            env=environment(tool),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            errors="replace",
        )
        for line in run.ANSI.sub("", out.stderr).splitlines():
            path, why = named(line.strip(), known)
            kept = re.match(r"needs formatting .*  not fixed: (.*)", line)
            if path and kept:
                left[path] = kept[1][:300]
            elif path and why.startswith("belongs to "):
                left[path] = why[:300]
            elif path and re.match(r"(error|warning|failed)\b", line):
                refused[path] = why[:300]
            kept = re.match(r"note: .*because they are ([\w ]+): (.*)", line)
            if kept:
                paths = known & set(kept[2].split(", "))
                name = re.sub(r"^(.*) files$", r"a \1 file", kept[1])
                left |= dict.fromkeys(paths, f"is {name}")
        for entry in json.loads(out.stdout)["skipped"]:
            is_left = entry.get("byDesign") or entry["reason"].startswith("belongs to ")
            into = left if is_left else refused
            into[entry["path"]] = entry["reason"][:300]
    for path in left:
        refused.pop(path, None)
    return refused, left


def same_in_a_dialect(command, texts):
    found = set()
    for dialect in SQL_DIALECTS:
        with tempfile.TemporaryDirectory() as folder:
            for path, (source, _) in texts.items():
                into = Path(folder, path)
                into.parent.mkdir(parents=True, exist_ok=True)
                into.write_bytes(source)
            for _ in range(2):
                subprocess.run(
                    [command[0], "--dialect", dialect, *command[1:], "."],
                    cwd=folder,
                    stdin=subprocess.DEVNULL,
                    capture_output=True,
                    check=False,
                )
            found |= {
                path
                for path, (_, ours) in texts.items()
                if Path(folder, path).read_bytes() == ours
            }
        texts = {path: pair for path, pair in texts.items() if path not in found}
    return found


def same_in_the_version_of_rasp(tool, root, texts):
    command = [str(wide_tools.find(tool.name, run.TOOLS / "bin" / built_in(tool.name)))]
    found = set()
    with tempfile.TemporaryDirectory() as folder:
        for path, (source, _) in texts.items():
            into = Path(folder, path)
            into.parent.mkdir(parents=True, exist_ok=True)
            into.write_bytes(source)
            arguments = [*tool.command[1:], *tool.settings(root, path), path]
            for _ in range(2):
                subprocess.run(
                    [*command, *arguments],
                    cwd=folder,
                    stdin=subprocess.DEVNULL,
                    capture_output=True,
                    check=False,
                )
            if into.read_bytes() == texts[path][1]:
                found.add(path)
    return found


def built_in(name):
    return f"{name}-{BUILT_IN[name]}"


def environment(tool):
    env = {
        **os.environ,
        "NO_COLOR": "1",
        "CHECKPOINT_DISABLE": "1",
        "RASP_NO_CACHE": "1",
        "RASP_TOOLS_DIR": str(run.TOOLS / "managed"),
    }
    for name in ("GITHUB_ACTIONS", "GITHUB_STEP_SUMMARY", "CI"):
        env.pop(name, None)
    if tool.name == "rubocop":
        home = str(Path(tool.command[1]).parent.parent)
        env |= {"GEM_PATH": home, "GEM_HOME": home}
    return env


def metered(command, limit, report, **options):
    process = subprocess.Popen(
        [sys.executable, "-I", "-S", METER, report, *command],
        start_new_session=True,
        **options,
    )
    try:
        process.wait(limit)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait()
        return {"code": -signal.SIGKILL, "cpu_s": limit, "memory_kb": 0}, True
    found = json.loads(report.read_text())
    report.unlink()
    return found, False


def fetch(url, token, accept="*/*"):
    request = urllib.request.Request(url, headers={"Accept": accept})
    request.add_unredirected_header("Authorization", f"Bearer {token}")
    return urllib.request.urlopen(request, timeout=120)


def install_swift(home):
    if (home / "usr" / "bin" / "swift-format").exists():
        return
    shutil.rmtree(home, ignore_errors=True)
    home.mkdir(parents=True)
    with urllib.request.urlopen(TOKEN, timeout=60) as body:
        token = json.load(body)["token"]
    kinds = "application/vnd.oci.image.index.v1+json"
    with fetch(f"{REGISTRY}/manifests/{SWIFT_IMAGE}", token, kinds) as body:
        images = json.load(body)["manifests"]
    digest = next(
        image["digest"]
        for image in images
        if image["platform"]["architecture"] == "amd64"
    )
    kinds = "application/vnd.oci.image.manifest.v1+json"
    with fetch(f"{REGISTRY}/manifests/{digest}", token, kinds) as body:
        layers = json.load(body)["layers"]
    largest = max(layers, key=lambda layer: layer["size"])["digest"]
    kept = ("usr/bin/swift-format", "usr/lib/swift/linux/", "usr/lib/swift/host/")
    with (
        fetch(f"{REGISTRY}/blobs/{largest}", token) as body,
        tarfile.open(fileobj=body, mode="r|gz") as layer,
    ):
        for member in layer:
            name = member.name.removeprefix("./")
            if name.startswith(kept[1:]) and ".so" in name or name == kept[0]:
                layer.extract(member, home, filter="data")


def install_judges(home):
    home.mkdir(parents=True, exist_ok=True)
    for name in ("package.json", "judge.mjs"):
        shutil.copyfile(JUDGES / name, home / name)
    if not (home / "node_modules").exists():
        subprocess.run(
            ["npm", "install", "--ignore-scripts", "--no-audit", "--no-fund"],
            cwd=home,
            check=True,
            stdout=subprocess.DEVNULL,
        )


def take_newest():
    for name, version in RELEASES.items():
        wide_tools.RELEASES[name] = version, *wide_tools.RELEASES[name][1:]
    wide_tools.RELEASES["swiftformat"] = (
        SWIFTFORMAT,
        f"{wide_tools.GITHUB}/nicklockwood/SwiftFormat/releases/download/{{version}}/{{platform}}",
        {
            "linux": "swiftformat_linux.zip",
            "macos": "swiftformat.zip",
            "windows": "SwiftFormat.amd64.msi",
        },
    )
    wide_tools.EXECUTABLES["swiftformat"] = {"linux": "swiftformat_linux"}
    wide_tools.PY_PACKAGES = [
        f"{name}=={PACKAGES.get(name, version)}"
        for name, _, version in (
            package.partition("==") for package in wide_tools.PY_PACKAGES
        )
    ]
    wide_tools.RUST = RUST


def install(work):
    take_newest()
    failed = wide_tools.install(run.TOOLS)
    if failed:
        raise SystemExit(f"could not install {failed}")
    for name, version in BUILT_IN.items():
        newest = wide_tools.RELEASES[name]
        wide_tools.RELEASES[name] = version, *newest[1:]
        wide_tools.release(name, run.TOOLS)
        wide_tools.RELEASES[name] = newest
    install_judges(work / "judges")
    install_swift(work / "swift")
    subprocess.run(
        [
            "npm",
            "install",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            *(f"{name}@{version}" for name, version in PLUGIN_VERSIONS.items()),
            BIOME,
            f"oxfmt@{OXFMT}",
        ],
        cwd=run.TOOLS / "js",
        check=True,
        stdout=subprocess.DEVNULL,
    )


BIOME = "@biomejs/biome@2.6.12"
BIOME_KINDS = ("javascript", "typescript", "json", "css", "graphql")
PLUGIN_VERSIONS = {
    name: version
    for name, version in json.loads(
        (JUDGES.parent / "markup" / "package.json").read_text()
    )["dependencies"].items()
    if name in PLUGINS
}


def located(work):
    take_newest()
    install_judges(work / "judges")
    found = wide_tools.located(run.TOOLS)
    versions = wide_tools.versions(found)
    modules = run.TOOLS / "js" / "node_modules"
    plugins = {
        "prettier-plugin-svelte": "plugin.js",
        "prettier-plugin-astro": "dist/index.js",
    }
    ARGUMENTS["prettier"] = [
        "--write",
        "--log-level=warn",
        "--ignore-path=/dev/null",
        *(f"--plugin={modules / name / file}" for name, file in plugins.items()),
    ]
    found["rasp"] = [os.path.abspath(run.rasp_binary())]
    versions["rasp"] = run.sh([*found["rasp"], "--version"]).stdout.split()[-1]
    found["biome"] = [str(modules / ".bin" / "biome")]
    versions["biome"] = BIOME.rpartition("@")[2]
    found["oxfmt"] = [str(modules / ".bin" / "oxfmt")]
    versions["oxfmt"] = OXFMT
    found["swift-format"] = [str(work / "swift" / "usr" / "bin" / "swift-format")]
    versions["swift-format"] = SWIFT
    return {
        name: Tool(name, [*found[name], *arguments], versions[name])
        for name, arguments in ARGUMENTS.items()
    }
