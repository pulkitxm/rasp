import os
import re
import shutil
import subprocess
import time
from pathlib import Path

LIMIT_S = int(os.environ.get("RASP_DOWNLOAD_TIMEOUT", "600"))
BUDGET_S = int(os.environ.get("RASP_DOWNLOAD_BUDGET", "1200"))
SKIPPED = re.compile(r"(^|/)(vendor|node_modules|third_party|testdata)/")
PLUGINS = {
    "lint_roller",
    "rubocop-ast",
    "rubocop-capybara",
    "rubocop-discourse",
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
PLUGIN_KEYS = ("plugins", "require", "inherit_gem")


def tracked(path, *patterns):
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--", *patterns],
        cwd=path,
        capture_output=True,
        text=True,
        check=False,
    ).stdout
    return sorted(
        name for name in listed.split("\0") if name and not SKIPPED.search(name)
    )


def named(filename):
    return filename, f"**/{filename}"


def plugins(text):
    found, inside = set(), False
    for line in text.splitlines():
        if line[:1] not in (" ", "-", "#", ""):
            key, _, rest = line.partition(":")
            inside = key in PLUGIN_KEYS
            line = rest if inside else ""
        if inside:
            entry = line.split("#")[0].strip().removeprefix("- ")
            for part in re.split(r":(?:\s|$)", entry)[0].strip("[] ").split(","):
                name = part.strip("'\" ").replace("/", "-")
                found.update({name} & PLUGINS)
    return found


_deadline = float("inf")


def target(path):
    return Path(f"{path}-target")


def attempt(command, cwd):
    left = _deadline - time.monotonic()
    if left <= 0:
        return None, f"{' '.join(command)}: the time to download is used up"
    try:
        done = subprocess.run(
            command,
            cwd=cwd,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=min(LIMIT_S, left),
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        return None, f"{' '.join(command)}: {type(error).__name__}"
    if done.returncode == 0:
        return done.stdout, None
    lines = [line for line in done.stderr.splitlines() if line.strip()]
    return None, f"{' '.join(command)}: {(lines or ['failed'])[-1][:200]}"


def go(path):
    for name in tracked(path, *named("go.mod")):
        folder = path / Path(name).parent
        yield attempt(["go", "mod", "download"], folder)[1]
        attempt(["go", "mod", "tidy", "-diff"], folder)


def rust(path):
    for name in tracked(path, *named("rust-toolchain.toml"), *named("rust-toolchain")):
        folder = path / Path(name).parent
        yield attempt(["rustup", "toolchain", "install"], folder)[1]
        yield attempt(["rustup", "component", "add", "clippy", "rustfmt"], folder)[1]
    workspaces = set()
    for name in tracked(path, *named("Cargo.toml")):
        folder = path / Path(name).parent
        found, _ = attempt(
            ["cargo", "locate-project", "--workspace", "--message-format=plain"],
            folder,
        )
        if found:
            workspaces.add(Path(found.strip()).parent)
    for workspace in sorted(workspaces):
        yield attempt(["cargo", "fetch"], workspace)[1]


def ruby(path):
    names = tracked(path, ".rubocop*", "**/.rubocop*", "**/.rubocop/*")
    texts = [
        (path / name).read_text(errors="replace")
        for name in names
        if (path / name).is_file()
    ]
    for gem in sorted(set().union(*map(plugins, texts))):
        install = ["gem", "install", "--user-install", "--no-document"]
        yield attempt([*install, "--conservative", gem], path.parent)[1]


def prepare(path):
    global _deadline
    _deadline = time.monotonic() + BUDGET_S
    home = target(path)
    os.environ["CARGO_TARGET_DIR"] = str(home / "build")
    os.environ["CARGO_HOME"] = str(home / "cargo")
    os.environ["GOMODCACHE"] = str(home / "go")
    os.environ["GOFLAGS"] = "-modcacherw"
    return [
        note for language in (go, rust, ruby) for note in language(path) if note
    ]


def clean(path):
    shutil.rmtree(target(path), ignore_errors=True)
