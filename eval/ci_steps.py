import re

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
    (
        r"(prettier|oxlint|shellcheck|shfmt|hadolint|actionlint|lychee|clang-format"
        r"|clang-tidy|google-java-format|checkstyle|ktlint|buf|tflint|rubocop|gofmt"
        r"|rustfmt|swiftlint|typos|sqruff|mago|eslint|biome|black|isort|flake8"
        r"|codespell|cspell|knip|vulture)(?=[@\s]|$)",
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
    r"|uvx |uv run(?: --\S+)* |poetry run |pipenv run |hatch run |pipx run "
    r"|bundle exec |python3? -m |vendor/bin/|\./node_modules/\.bin/|node_modules/\.bin/)?"
)
SCRIPT = re.compile(
    r"^(?:npm run|npm run-script|yarn run|yarn|pnpm run|pnpm|bun run)(?: -\S+)* ([\w:./-]+)"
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
    rest = RUNNER.sub("", command, count=1)
    for pattern, name in COMMANDS:
        found = re.match(pattern, rest)
        if found:
            return name or found.group(1)
    if re.match(r"(?:find|git ls-files|git diff)\b.*\|\s*xargs", rest):
        inner = rest.split("xargs", 1)[1]
        return tool_of(re.sub(r"^(?:\s+-\S+(?:\s+\d+)?)*\s+", "", inner))
    return None


def classify(command, scripts, hooks, depth=0):
    if SETUP_COMMAND.match(command):
        return ["setup"]
    tool = tool_of(command)
    if tool:
        return [tool]
    if re.match(r"(?:\S+ )*?pre-commit run\b", command):
        return hooks or ["keep"]
    script = SCRIPT.match(command)
    if script and depth < 4 and script.group(1) in scripts:
        out = []
        for part in split(scripts[script.group(1)]):
            out += classify(part, scripts, hooks, depth + 1)
        return out or ["keep"]
    return ["keep"]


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


def step_tools(step, scripts, hooks):
    uses = step.get("uses")
    if uses:
        name = uses.split("@")[0].lower()
        if name == "pre-commit/action":
            return hooks or ["keep"]
        if ACTIONS.get(name):
            return [ACTIONS[name]]
        return ["setup"] if SETUP_ACTION.match(uses) else ["keep"]
    out = []
    for command in split(str(step.get("run") or "")):
        out += classify(command, scripts, hooks)
    return out or ["setup"]


def verdict(kinds):
    work = [kind for kind in kinds if kind != "setup"]
    known = [kind for kind in work if kind != "keep"]
    if not work:
        return "setup"
    if not known:
        return "keep"
    return "part" if len(known) < len(work) else "whole"


def job_report(job, scripts, hooks):
    steps = [
        step_tools(step, scripts, hooks)
        for step in job.get("steps") or []
        if isinstance(step, dict)
    ]
    kinds = [kind for step in steps for kind in step]
    return {
        "verdict": verdict(kinds),
        "steps": len(steps),
        "whole_steps": sum(verdict(step) == "whole" for step in steps),
        "tools": sorted({kind for kind in kinds if kind not in ("setup", "keep")}),
    }


def workflow_report(workflow, scripts, hooks):
    jobs = workflow.get("jobs") if isinstance(workflow, dict) else None
    return {
        name: job_report(job, scripts, hooks)
        for name, job in (jobs or {}).items()
        if isinstance(job, dict)
    }
