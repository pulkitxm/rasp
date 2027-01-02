import os
import re
import shutil
import signal
import subprocess
import time
from pathlib import Path

LIMIT_S = int(os.environ.get("RASP_DOWNLOAD_TIMEOUT", "600"))
BUDGET_S = int(os.environ.get("RASP_DOWNLOAD_BUDGET", "3600"))
REPO_S = BUDGET_S / 4
SKIPPED = re.compile(r"(^|/)(vendor|node_modules|third_party|testdata)/")
UNREACHED = re.compile(
    r"TimeoutExpired|connection re(?:fused|set)|no such host|resolve host|timed? ?out"
    r"|network is unreachable|TLS handshake|could not download file|getaddrinfo|unexpected EOF"
    r"|name resolution|name or service not known|curl: \((?:6|7|28|35|52|56)\)|\[(?:6|7|28|35|52|56)\] |context deadline exceeded|\b(?:got|http|http error) (?:50[0-9]|429)\b"
    r"|\b50[0-9] (?:bad|gateway|internal|service)|\b429 too",
    re.IGNORECASE,
)
OUT_OF_TIME = "the time to download is used up, so this repo was not checked"
VARIABLES = (
    "CARGO_TARGET_DIR",
    "CARGO_HOME",
    "GOMODCACHE",
    "GOCACHE",
    "GOTMPDIR",
    "GOFLAGS",
    "GEM_HOME",
    "GEM_PATH",
)
PLUGINS = {
    "lint_roller",
    "rubocop-ast",
    "rubocop-capybara",
    "rubocop-discourse",
    "rubocop-exception_messages",
    "rubocop-factory_bot",
    "rubocop-github",
    "rubocop-graphql",
    "rubocop-i18n",
    "rubocop-md",
    "rubocop-minitest",
    "rubocop-packaging",
    "rubocop-performance",
    "rubocop-rails",
    "rubocop-rails-omakase",
    "rubocop-rake",
    "rubocop-require_tools",
    "rubocop-rspec",
    "rubocop-rspec_rails",
    "rubocop-sequel",
    "rubocop-shopify",
    "rubocop-sorbet",
    "rubocop-thread_safety",
    "standard",
    "standard-custom",
    "standard-performance",
    "standard-rails",
    "test-prof",
}


def tracked(path, *patterns):
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--", *patterns],
        cwd=path,
        capture_output=True,
        check=False,
    ).stdout
    return sorted(
        name
        for name in os.fsdecode(listed).split("\0")
        if name and not SKIPPED.search(name)
    )


def named(filename):
    return filename, f"**/{filename}"


def plugins(text):
    words = (re.findall(r"[\w/-]+", line.split("#")[0]) for line in text.splitlines())
    return {word.replace("/", "-") for line in words for word in line} & PLUGINS


_spent = 0
_deadline = float("inf")
_toolchains = None
_before = {}


class OutOfTime(ValueError):
    pass


def target(path):
    return Path(f"{path}-target")


def environment():
    kept = {
        name: value
        for name, value in os.environ.items()
        if not name.startswith(("GITHUB_", "ACTIONS_", "RUNNER_"))
    }
    return kept | {"RUSTC": "rustc", "RUSTC_WRAPPER": "", "RUSTC_WORKSPACE_WRAPPER": ""}


def run(command, cwd, timeout):
    with subprocess.Popen(
        command,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        errors="replace",
        env=environment(),
        start_new_session=True,
    ) as child:
        try:
            out, err = child.communicate(timeout=timeout)
        except BaseException:
            os.killpg(child.pid, signal.SIGKILL)
            raise
    return subprocess.CompletedProcess(command, child.returncode, out, err)


def shortened(line):
    cause = UNREACHED.search(line)
    start = max(0, cause.end() - 200) if cause else 0
    return line[start : start + 200]


def attempt(command, cwd):
    left = _deadline - time.monotonic()
    if left <= 0:
        raise OutOfTime(OUT_OF_TIME)
    try:
        done = run(command, cwd, min(LIMIT_S, left))
    except (OSError, subprocess.TimeoutExpired) as error:
        if isinstance(error, subprocess.TimeoutExpired) and left < LIMIT_S:
            raise OutOfTime(OUT_OF_TIME) from None
        return None, f"{' '.join(command)}: {type(error).__name__}"
    if done.returncode == 0:
        return done.stdout, None
    lines = [line for line in done.stderr.splitlines() if line.strip()]
    lines += [line for line in lines if UNREACHED.search(line)][-1:]
    return None, f"{' '.join(command)}: {shortened((lines or ['failed'])[-1])}"


def go(path):
    for name in tracked(path, *named("go.mod")):
        folder = path / Path(name).parent
        yield attempt(["go", "mod", "download"], folder)[1]
        attempt(["go", "mod", "tidy", "-diff"], folder)


def build_go(path):
    global _deadline
    _deadline = time.monotonic() + LIMIT_S
    try:
        for name in tracked(path, *named("go.mod")):
            attempt(["go", "vet", "./..."], path / Path(name).parent)
    except OutOfTime:
        pass
    temporary = Path(os.environ["GOTMPDIR"])
    shutil.rmtree(temporary, ignore_errors=True)
    temporary.mkdir(exist_ok=True)


def toolchains():
    listed, _ = attempt(["rustup", "toolchain", "list", "--quiet"], Path.home())
    if listed is None:
        return None
    return {line.split()[0] for line in listed.splitlines() if line.strip()}


def rust(path):
    own = set()
    for name in tracked(path, *named("rust-toolchain.toml"), *named("rust-toolchain")):
        folder = path / Path(name).parent
        if re.search(
            r"^\s*path\s*=", (path / name).read_text(errors="replace"), re.MULTILINE
        ):
            own.add(folder)
            continue
        yield attempt(["rustup", "toolchain", "install"], folder)[1]
        yield attempt(["rustup", "component", "add", "clippy", "rustfmt"], folder)[1]
    workspaces = set()
    for name in tracked(path, *named("Cargo.toml")):
        folder = path / Path(name).parent
        if own & {folder, *folder.parents}:
            continue
        found, _ = attempt(
            ["cargo", "locate-project", "--workspace", "--message-format=plain"],
            folder,
        )
        if found:
            workspaces.add(Path(found.strip()).parent)
    for workspace in sorted(workspaces):
        yield attempt(["cargo", "fetch"], workspace)[1]


def ruby(path):
    names = tracked(path, "*rubocop*.yml", "*rubocop*.yaml", "*.rubocop")
    texts = [
        (path / name).read_text(errors="replace")
        for name in names
        if (path / name).is_file()
    ]
    for gem in sorted(set().union(*map(plugins, texts))):
        install = ["gem", "install", "--no-document"]
        yield attempt([*install, "--conservative", gem], path.parent)[1]


def prepare(path):
    global _before, _deadline, _spent, _toolchains
    _before = {name: os.environ.get(name) for name in VARIABLES}
    _deadline = float("inf")
    _toolchains = toolchains()
    system, _ = attempt(["gem", "env", "gempath"], path.parent)
    home = target(path)
    os.environ["CARGO_TARGET_DIR"] = str(home / "build")
    os.environ["CARGO_HOME"] = str(home / "cargo")
    os.environ["GOMODCACHE"] = str(home / "go")
    for name, folder in (("GOCACHE", "go-build"), ("GOTMPDIR", "go-tmp")):
        (home / folder).mkdir(parents=True, exist_ok=True)
        os.environ[name] = str(home / folder)
    os.environ["GOFLAGS"] = "-modcacherw"
    os.environ["GEM_HOME"] = str(home / "gems")
    if system:
        os.environ["GEM_PATH"] = os.pathsep.join([str(home / "gems"), system.strip()])
    began = time.monotonic()
    _deadline = began + min(REPO_S, BUDGET_S - _spent)
    try:
        notes = [
            note for language in (go, rust, ruby) for note in language(path) if note
        ]
    finally:
        _spent += time.monotonic() - began
    build_go(path)
    return notes


def clean(path):
    global _deadline
    _deadline = float("inf")
    if _toolchains is not None:
        for added in sorted((toolchains() or set()) - _toolchains):
            attempt(["rustup", "toolchain", "uninstall", added], Path.home())
    for name, value in _before.items():
        if value is None:
            os.environ.pop(name, None)
        else:
            os.environ[name] = value
    shutil.rmtree(target(path), ignore_errors=True)
