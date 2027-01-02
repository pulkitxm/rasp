use crate::areas::{Command, Subject};

type Config = (&'static str, &'static str);

const LINT: &[(&str, Config)] = &[
    ("ruff", ("ruff.toml", "line-length = [\n")),
    ("oxlint", (".oxlintrc.json", "{\n")),
    ("sqruff", (".sqruff", "[sqruff\ndialect ansi\n")),
    ("hadolint", (".hadolint.yaml", "ignored: [\n")),
    (
        "actionlint",
        (".github/actionlint.yaml", "self-hosted-runner: [\n"),
    ),
    ("go vet", ("go/go.mod", "module\n")),
    ("clippy", ("rust/Cargo.toml", "[package\n")),
    ("checkstyle", ("checkstyle.xml", "<module\n")),
    ("swiftlint", (".swiftlint.yml", "disabled_rules: [\n")),
    ("rubocop", (".rubocop.yml", "AllCops: [\n")),
    ("mago", ("mago.toml", "version = [\n")),
    ("tflint", ("infra/.tflint.hcl", "plugin \"a\" {\n")),
    ("buf", ("buf.yaml", "version: [\n")),
];

const FMT: &[(&str, Config)] = &[
    ("ruff", ("ruff.toml", "line-length = [\n")),
    ("oxc", (".oxfmtrc.json", "{\n")),
    ("sqruff", (".sqruff", "[sqruff\ndialect ansi\n")),
    ("rustfmt", ("rust/rustfmt.toml", "max_width = [\n")),
    ("swift-format", (".swift-format", "{\n")),
    ("clang-format", (".clang-format", "BasedOnStyle: [\n")),
    ("mago", ("mago.toml", "version = [\n")),
    ("rubocop", (".rubocop.yml", "AllCops: [\n")),
];

const VERSIONS_OF_LINT: &[(&str, Config)] = &[
    ("ruff", ("ruff.toml", "required-version = \"==0.0.1\"\n")),
    (
        "swiftlint",
        (".swiftlint.yml", "swiftlint_version: 0.0.1\n"),
    ),
    (
        "tflint",
        (
            "infra/.tflint.hcl",
            "tflint {\n  required_version = \">= 99\"\n}\n",
        ),
    ),
    ("buf", ("buf.yaml", "version: v99\n")),
    ("mago", ("mago.toml", "version = \"0.0.1\"\n")),
];

const VERSIONS_OF_FMT: &[(&str, Config)] = &[
    ("ruff", ("ruff.toml", "required-version = \"==0.0.1\"\n")),
    (
        "rustfmt",
        ("rust/rustfmt.toml", "required_version = \"0.0.1\"\n"),
    ),
    ("swift-format", (".swift-format", "{\"version\": 99}\n")),
    ("mago", ("mago.toml", "version = \"0.0.1\"\n")),
];

fn of(list: &[(&str, Config)], engine: &str) -> Option<Config> {
    list.iter()
        .find(|(name, _)| *name == engine)
        .map(|(_, config)| *config)
}

pub(crate) fn broken(command: Command, subject: &Subject) -> Vec<Config> {
    let own = match command {
        Command::Lint => of(LINT, subject.engine),
        Command::Fmt | Command::FmtCheck => of(FMT, subject.engine),
        Command::Ci => of(LINT, subject.engine).or_else(|| of(FMT, subject.engine)),
        Command::Spell => Some(("_typos.toml", "[default\n")),
        Command::Deadcode if subject.engine == "knip" => Some(("web/knip.json", "{\n")),
        Command::Deadcode if subject.engine == "vulture" => {
            Some(("python/pyproject.toml", "[tool.vulture\n"))
        }
        Command::Deadcode => Some(("rust/Cargo.toml", "[package\n")),
        _ => None,
    };
    let reads_settings = command != Command::Deadcode;
    let settings = reads_settings.then_some(("rasp.toml", "[lint\n"));
    own.into_iter().chain(settings).collect()
}

pub(crate) fn version(command: Command, subject: &Subject) -> Option<Config> {
    match command {
        Command::Lint => of(VERSIONS_OF_LINT, subject.engine),
        Command::Fmt | Command::FmtCheck => of(VERSIONS_OF_FMT, subject.engine),
        Command::Ci => of(VERSIONS_OF_LINT, subject.engine)
            .or_else(|| of(VERSIONS_OF_FMT, subject.engine))
            .filter(|_| subject.engine != "rustfmt"),
        _ => None,
    }
}
