import posixpath
import re

VERDICTS = ("whole", "part", "keep", "unclear", "setup")

SAME = {
    "prettier": "fmt",
    "ruff format": "fmt",
    "ruff check": "lint",
    "oxlint": "lint",
    "shellcheck": "lint",
    "shfmt": "fmt",
    "hadolint": "lint",
    "actionlint": "lint",
    "lychee": "lint",
    "clang-format": "fmt",
    "clang-tidy": "lint",
    "google-java-format": "fmt",
    "checkstyle": "lint",
    "ktlint": "lint",
    "buf": "lint",
    "terraform fmt": "fmt",
    "tflint": "lint",
    "rubocop": "lint",
    "gofmt": "fmt",
    "go vet": "lint",
    "rustfmt": "fmt",
    "clippy": "lint",
    "swiftlint": "lint",
    "typos": "spell",
    "sqruff": "lint",
    "mago": "lint",
    "dart format": "fmt",
}
OTHER = {
    "eslint": "lint",
    "biome": "lint",
    "black": "fmt",
    "isort": "fmt",
    "flake8": "lint",
    "codespell": "spell",
    "cspell": "spell",
    "knip": "deadcode",
    "vulture": "deadcode",
}
COMMANDS = [
    (r"cargo (?:\+\S+ )?fmt\b", "rustfmt"),
    (r"cargo (?:\+\S+ )?clippy\b", "clippy"),
    (r"ruff format\b", "ruff format"),
    (r"ruff (?:check\b|\.|--)", "ruff check"),
    (r"terraform fmt\b", "terraform fmt"),
    (r"dart format\b", "dart format"),
    (r"go vet\b", "go vet"),
    (r"(?:rake|rails) rubocop\b", "rubocop"),
    (r"(?:mvn|\./mvnw)\b.* checkstyle:check\b", "checkstyle"),
    (
        r"(prettier|oxlint|shellcheck|shfmt|hadolint|actionlint|lychee|clang-format"
        r"|clang-tidy|google-java-format|checkstyle|ktlint|buf|tflint|rubocop|gofmt"
        r"|rustfmt|swiftlint|typos|sqruff|mago|eslint|biome|black|isort|flake8"
        r"|codespell|cspell|knip|vulture)(?=[@=\s]|$)",
        None,
    ),
]
ACTIONS = {
    "astral-sh/ruff-action": "ruff check",
    "chartboost/ruff-action": "ruff check",
    "psf/black": "black",
    "isort/isort-action": "isort",
    "crate-ci/typos": "typos",
    "codespell-project/actions-codespell": "codespell",
    "streetsidesoftware/cspell-action": "cspell",
    "lycheeverse/lychee-action": "lychee",
    "ludeeus/action-shellcheck": "shellcheck",
    "hadolint/hadolint-action": "hadolint",
    "rhysd/actionlint": "actionlint",
    "raven-actions/actionlint": "actionlint",
    "biomejs/setup-biome": None,
    "jidicula/clang-format-action": "clang-format",
    "actions-rs/clippy-check": "clippy",
    "actionsx/prettier": "prettier",
    "creyd/prettier_action": "prettier",
    "norio-nomura/action-swiftlint": "swiftlint",
    "reviewdog/action-eslint": "eslint",
    "reviewdog/action-shellcheck": "shellcheck",
    "reviewdog/action-hadolint": "hadolint",
    "reviewdog/action-actionlint": "actionlint",
    "reviewdog/action-rubocop": "rubocop",
    "luizm/action-sh-checker": "shellcheck",
    "reviewdog/action-typos": "typos",
    "redhat-plumbers-in-action/differential-shellcheck": "shellcheck",
    "pipeline-components/shellcheck": "shellcheck",
    "actions-rust-lang/rustfmt": "rustfmt",
    "bjw-s/action-actionlint": "actionlint",
    "docker://docker.io/rhysd/actionlint:1.7.12": "actionlint",
    "docker://rhysd/actionlint:latest": "actionlint",
    "doozyx/clang-format-lint-action": "clang-format",
    "zedthree/clang-tidy-review": "clang-tidy",
    "py-actions/flake8": "flake8",
    "bufbuild/buf-action": "buf",
    "clowdhaus/terraform-composite-actions/pre-commit": "pre-commit",
}
SETUP_ACTION = re.compile(
    r"^(?:actions/(?:checkout|cache|setup-\S+)|pnpm/action-setup|oven-sh/setup-bun"
    r"|astral-sh/setup-uv|ruby/setup-ruby|shivammathur/setup-php|dtolnay/rust-toolchain"
    r"|actions-rs/toolchain|swatinem/rust-cache|hashicorp/setup-\S+"
    r"|bufbuild/buf-setup-action|biomejs/setup-biome|step-security/harden-runner"
    r"|subosito/flutter-action|dart-lang/setup-dart|gradle/\S+|denoland/setup-deno)(?:@|$)",
    re.IGNORECASE,
)
SETUP_COMMAND = re.compile(
    r"^(?:sudo )?(?:npm (?:ci|install|i)\b|pnpm (?:install|i)\b|yarn(?: install.*)?$"
    r"|bun install\b|corepack\b|(?:python3? -m )?pip3? install\b|uv (?:sync|pip|venv)\b"
    r"|poetry install\b|pipx install\b|bundle install\b|gem install\b|composer install\b"
    r"|apt(?:-get)? \b|brew install\b|rustup\b|go install\b|cargo install\b"
    r"|curl\b|wget\b|chmod\b|echo\b|cd\b|set\b|mkdir\b|export\b|git config\b|source\b|:$)"
)
RUNNER = re.compile(
    r"^(?:[A-Z_][A-Z0-9_]*=\S* )*(?:sudo |time )?"
    r"(?:(?:npx|bunx|pnpx)(?: --?\S+)* |(?:pnpm|yarn|npm|bun)(?: exec| dlx| x)(?: --)? "
    r"|(?:pnpm|yarn)(?: run)? (?!run\b)"
    r"|uvx |uv run(?: --(?:group|extra|with|python|package) \S+| --\S+)* |poetry run |pipenv run |hatch run |pipx run "
    r"|bundle exec |python3? -m |[\w.$/{}-]*bin/|(?:\./)?node_modules/\.bin/)?"
)
HIDING = re.compile(
    r"^(?:\S+=\S* )*(?:sudo |time |xvfb-run (?:-\S+ )*)?(?:make|gmake|ninja|just|task|tox|nox|rake|hatch"
    r"|gradle|(?:\./)?gradlew|mvn|(?:\./)?mvnw|composer|cargo (?:make|xtask)|docker (?:run|compose|build)"
    r"|(?:npx |pnpm |yarn |bunx )?(?:nx|turbo|lerna|moon|lage)|(?:pnpm|yarn|npm|bun) .*"
    r"|(?:bash|sh|zsh|python3?|node|ruby|perl|php|deno run|tsx|bun)\b.*\.\w+|\S+\.(?:sh|py|js|mjs|ts|rb|pl|php))"
    r"(?=\s|$)"
)
PLAIN = re.compile(
    r"^(?:pnpm|yarn|npm|bun) (?:exec|dlx|x|publish|pack|version|audit)\b"
)
SCRIPT = re.compile(
    r"^(?:npm run|npm run-script|npm(?= test\b)|yarn run|yarn|pnpm run|pnpm|bun run)"
    r"(?: -\S+)* ([\w:./-]+)"
)


def split(text):
    text = re.sub(r"\\\n\s*", " ", text)
    for line in text.splitlines():
        line = re.sub(r"(?:^|\s)#.*$", "", line).strip()
        if not line:
            continue
        yield from (
            part.strip() for part in re.split(r"\s*(?:&&|\|\||;)\s*", line) if part
        )


def tool_of(command):
    command = re.sub(r"^(?:if |! )+", "", command).replace('"', "")
    rest = RUNNER.sub("", command, count=1)
    rest = re.sub(r"^([\w-]+)(?:==|@)[\w.^~-]+", r"\1", rest)
    for pattern, name in COMMANDS:
        found = re.match(pattern, rest)
        if found:
            return name or found.group(1)
    inner = re.search(r"\|\s*xargs((?:\s+-\S+(?:\s+\d+)?)*)\s+(.+)", rest)
    inner = inner or re.match(r"(find)\b.*\s-exec\s+(.+)", rest)
    return tool_of(inner.group(2)) if inner else None


def script_folder(command, folder):
    found = re.match(
        r"(?:pnpm|npm|yarn|bun)(?: run)? (?:-C|--dir|--cwd|--prefix)[ =](\S+) ", command
    )
    if not found:
        return command, folder
    return command.replace(
        found.group(0), command.split()[0] + " ", 1
    ), posixpath.normpath(posixpath.join(folder, found.group(1)))


def classify(command, scripts, hooks, folder=".", depth=0):
    if SETUP_COMMAND.match(command):
        return ["setup"]
    tool = tool_of(command)
    if tool:
        return [tool]
    if re.match(r"(?:\S+ )*?pre-commit run\b", command):
        return hooks or ["unclear"]
    command, folder = script_folder(command, folder)
    script = SCRIPT.match(command)
    known = scripts.get(folder, {})
    if script and depth < 4 and script.group(1) in known:
        out = []
        for part, place in placed(known[script.group(1)], folder):
            out += classify(part, scripts, hooks, place, depth + 1)
        return out or ["keep"]
    if HIDING.match(command) and not PLAIN.match(command):
        return ["unclear"]
    return ["keep"]


def placed(text, folder):
    for command in split(text):
        moved = re.match(r"cd ([\w./-]+)$", command)
        if moved:
            folder = posixpath.normpath(posixpath.join(folder, moved.group(1)))
        yield command, folder


def hook_tools(config):
    names = {
        "ruff": "ruff check",
        "ruff-check": "ruff check",
        "ruff-format": "ruff format",
        "terraform_fmt": "terraform fmt",
        "terraform_tflint": "tflint",
        "cargo-fmt": "rustfmt",
        "fmt": "rustfmt",
    }
    out = []
    for repo in (config or {}).get("repos") or []:
        for hook in repo.get("hooks") or []:
            name = str(hook.get("id", "")).removesuffix("-py").removesuffix("-docker")
            name = names.get(name, name)
            out.append(name if name in SAME or name in OTHER else "keep")
    return out


def step_tools(step, scripts, hooks, folder="."):
    uses = step.get("uses")
    if uses:
        name = uses.split("@")[0].lower()
        if name == "pre-commit/action" or ACTIONS.get(name) == "pre-commit":
            return hooks or ["unclear"]
        if ACTIONS.get(name):
            return [ACTIONS[name]]
        if name.startswith("./"):
            return ["unclear"]
        return ["setup"] if SETUP_ACTION.match(uses) else ["keep"]
    out = []
    folder = posixpath.normpath(step.get("working-directory") or folder)
    for command, place in placed(str(step.get("run") or ""), folder):
        out += classify(command, scripts, hooks, place)
    return out or ["setup"]


def verdict(kinds):
    work = [kind for kind in kinds if kind != "setup"]
    known = [kind for kind in work if kind not in ("keep", "unclear")]
    if not work:
        return "setup"
    if not known:
        return "unclear" if "unclear" in work else "keep"
    return "part" if len(known) < len(work) else "whole"


def run_folder(place, default="."):
    found = place.get("defaults")
    run = found.get("run") if isinstance(found, dict) else None
    return (run.get("working-directory") if isinstance(run, dict) else None) or default


def job_report(job, scripts, hooks, folder="."):
    folder = run_folder(job, folder)
    steps = [
        step_tools(step, scripts, hooks, folder)
        for step in job.get("steps") or []
        if isinstance(step, dict)
    ]
    kinds = [kind for step in steps for kind in step]
    if job.get("uses"):
        kinds.append("unclear")
    return {
        "verdict": verdict(kinds),
        "tools": sorted(set(kinds) - {"setup", "keep", "unclear"}),
    }


def workflow_report(workflow, scripts, hooks):
    jobs = workflow.get("jobs") if isinstance(workflow, dict) else None
    return {
        name: job_report(job, scripts, hooks, run_folder(workflow))
        for name, job in (jobs or {}).items()
        if isinstance(job, dict)
    }
