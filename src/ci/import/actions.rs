use serde_yaml_ng::Value as Yaml;

use super::script::{Lang, Step};
use super::yaml;

#[derive(Debug)]
pub(super) enum Action {
    Skip,
    Tool(String, Option<String>),
    Run(Vec<Step>),
    Prepare(String, Option<String>, Vec<Step>),
    Refuse(&'static str),
    Unknown,
}

const NOT_NEEDED: &[&str] = &[
    "actions/checkout",
    "actions/cache",
    "actions/cache/restore",
    "actions/cache/save",
    "actions/upload-artifact",
    "actions/download-artifact",
    "Swatinem/rust-cache",
    "mozilla-actions/sccache-action",
    "docker/setup-buildx-action",
    "docker/setup-qemu-action",
    "step-security/harden-runner",
    "styfle/cancel-workflow-action",
    "browser-actions/setup-chrome",
    "nrwl/nx-set-shas",
];

const VALIDATES_THE_WRAPPER: &[&str] = &[
    "gradle/actions/wrapper-validation",
    "gradle/wrapper-validation-action",
];

const TOOLS: &[(&str, &str, &[&str])] = &[
    (
        "actions/setup-node",
        "node",
        &["node-version", "node-version-file"],
    ),
    (
        "actions/setup-python",
        "python",
        &["python-version", "python-version-file"],
    ),
    ("actions/setup-go", "go", &["go-version", "go-version-file"]),
    (
        "actions/setup-java",
        "java",
        &["java-version", "java-version-file"],
    ),
    ("actions/setup-dotnet", "dotnet", &["dotnet-version"]),
    ("dtolnay/rust-toolchain", "rust", &["toolchain"]),
    ("actions-rs/toolchain", "rust", &["toolchain"]),
    (
        "actions-rust-lang/setup-rust-toolchain",
        "rust",
        &["toolchain"],
    ),
    ("moonrepo/setup-rust", "rust", &["channel"]),
    ("pnpm/action-setup", "pnpm", &["version"]),
    ("pnpm/setup", "pnpm", &["version"]),
    ("oven-sh/setup-bun", "bun", &["bun-version"]),
    ("denoland/setup-deno", "deno", &["deno-version"]),
    ("astral-sh/setup-uv", "uv", &["version"]),
    ("snok/install-poetry", "poetry", &["version"]),
    ("ruby/setup-ruby", "ruby", &["ruby-version"]),
    ("shivammathur/setup-php", "php", &["php-version"]),
    ("erlef/setup-beam", "elixir", &["elixir-version"]),
    ("dart-lang/setup-dart", "dart", &["sdk"]),
    ("subosito/flutter-action", "flutter", &["flutter-version"]),
    ("swift-actions/setup-swift", "swift", &["swift-version"]),
    (
        "hashicorp/setup-terraform",
        "terraform",
        &["terraform_version"],
    ),
    ("opentofu/setup-opentofu", "tofu", &["tofu_version"]),
    ("gradle/actions/setup-gradle", "gradle", &["gradle-version"]),
    ("arduino/setup-protoc", "protoc", &["version"]),
    ("bufbuild/buf-setup-action", "buf", &["version"]),
    ("extractions/setup-just", "just", &["just-version"]),
    ("arduino/setup-task", "task", &["version"]),
    ("azure/setup-helm", "helm", &["version"]),
    ("goto-bus-stop/setup-zig", "zig", &["version"]),
    ("mlugg/setup-zig", "zig", &["version"]),
    ("cachix/install-nix-action", "nix", &[]),
];

const PUBLISHING: &[&str] = &[
    "deploy",
    "publish",
    "release",
    "pages",
    "login-action",
    "build-push",
    "configure-aws",
    "/auth",
    "upload-assets",
];

const REPORTING: &[&str] = &[
    "codecov",
    "coveralls",
    "sonar",
    "codeql",
    "upload-sarif",
    "test-reporter",
    "comment",
    "labeler",
    "github-script",
    "slack",
    "stale",
];

pub(super) fn is_ready(uses: &str) -> bool {
    let is_of_the_project = uses.starts_with(['.', '$']);
    !is_of_the_project
        && matches!(
            of(uses, &|_| None),
            Action::Skip | Action::Tool(..) | Action::Prepare(..)
        )
}

pub(super) fn version_keys(uses: &str) -> &'static [&'static str] {
    let name = uses.split('@').next().unwrap_or(uses);
    let known = TOOLS
        .iter()
        .find(|(known, ..)| known.eq_ignore_ascii_case(name));
    known.map_or(&["toolchain"], |(.., keys)| *keys)
}

pub(super) fn of(uses: &str, with: &dyn Fn(&str) -> Option<String>) -> Action {
    let (name, version) = uses.split_once('@').unwrap_or((uses, ""));
    let is = |known: &&&str| known.eq_ignore_ascii_case(name);
    if NOT_NEEDED.iter().any(|known| is(&known)) {
        return Action::Skip;
    }
    if VALIDATES_THE_WRAPPER.iter().any(|known| is(&known)) {
        let why = "compares the Gradle wrapper with the checksums that Gradle publishes";
        return Action::Refuse(why);
    }
    if let Some((_, tool, keys)) = TOOLS
        .iter()
        .find(|(known, ..)| known.eq_ignore_ascii_case(name))
    {
        let pinned = keys.iter().find_map(|key| with(key));
        let from_ref = (*tool == "rust" && is_channel(version))
            .then(|| version.to_owned())
            .filter(|_| name.eq_ignore_ascii_case("dtolnay/rust-toolchain"));
        let version = pinned.or(from_ref);
        let installs = installs_of(&name.to_ascii_lowercase(), with);
        return if installs.is_empty() {
            Action::Tool((*tool).to_owned(), version)
        } else {
            Action::Prepare((*tool).to_owned(), version, installs)
        };
    }
    let lower = name.to_ascii_lowercase();
    let short = lower
        .split_once('/')
        .map_or(lower.as_str(), |(_, short)| short);
    if only_fetches(short) {
        return Action::Skip;
    }
    if lower == "awalsh128/cache-apt-pkgs-action" {
        let packages = with("packages").unwrap_or_default();
        return Action::Tool(
            Vec::from_iter(packages.split_whitespace()).join(" and "),
            None,
        );
    }
    if matches!(
        lower.as_str(),
        "taiki-e/install-action" | "taiki-e/cache-cargo-install-action"
    ) {
        let tools = with("tool").unwrap_or_else(|| version.to_owned());
        return Action::Tool(tools.replace(',', " and "), None);
    }
    if lower == "dtolnay/install" {
        return Action::Tool(version.to_owned(), None);
    }
    if let Some(run) = equivalent(&lower, with) {
        return run;
    }
    if PUBLISHING.iter().any(|part| lower.contains(part)) {
        return Action::Refuse("publishes or deploys");
    }
    if reports(&lower) {
        return Action::Refuse("reports to a service");
    }
    if short.contains("toolchain") {
        return Action::Tool("rust".to_owned(), with("toolchain"));
    }
    if let Some((_, tool)) = short.split_once("setup-") {
        let tool = tool.trim_end_matches("-action");
        return Action::Tool(tool.trim_start_matches("cached-").to_owned(), None);
    }
    Action::Unknown
}

fn only_fetches(name: &str) -> bool {
    const DOES_MORE: &[&str] = &[
        "apt",
        "build",
        "clean",
        "clear",
        "delete",
        "deploy",
        "install",
        "invalidate",
        "pkgs",
        "publish",
        "purge",
        "release",
        "run",
        "sdist",
        "setup",
        "test",
        "upload",
    ];
    let has = |wanted: &[&str]| {
        name.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| wanted.contains(&part))
    };
    has(&["cache", "caching", "checkout"]) && !has(DOES_MORE)
}

fn installs_of(name: &str, with: &dyn Fn(&str) -> Option<String>) -> Vec<Step> {
    let in_dir = |run: String, dir: Option<String>| Step {
        dir: dir
            .map(|dir| {
                dir.trim_start_matches("./")
                    .trim_end_matches('/')
                    .to_owned()
            })
            .filter(|dir| !dir.is_empty() && dir != "."),
        ..Step::plain(run)
    };
    match name {
        "ruby/setup-ruby" if with("bundler-cache").as_deref() == Some("true") => {
            vec![in_dir(
                "bundle install".to_owned(),
                with("working-directory"),
            )]
        }
        "pnpm/setup" if with("install").as_deref() != Some("false") => {
            let is_locked = with("require-lockfile").as_deref() == Some("true");
            let lock = if is_locked { " --frozen-lockfile" } else { "" };
            vec![in_dir(
                format!("pnpm install{lock}"),
                with("working-directory"),
            )]
        }
        "pnpm/action-setup" => {
            let asked = with("run_install").unwrap_or_default();
            let asked: Yaml = serde_yaml_ng::from_str(&asked).unwrap_or_default();
            let runs = match asked {
                Yaml::Bool(true) => return vec![Step::plain("pnpm install")],
                Yaml::Sequence(runs) => runs,
                run @ Yaml::Mapping(_) => vec![run],
                _ => Vec::new(),
            };
            let each = runs.iter().map(|run| {
                let is_recursive = run.get("recursive").and_then(Yaml::as_bool) == Some(true);
                let mut words = vec!["pnpm".to_owned()];
                words.extend(is_recursive.then(|| "recursive".to_owned()));
                words.push("install".to_owned());
                let args = yaml::strings(run.get("args"));
                words.extend(args.iter().map(|arg| crate::hooks::run::quote(arg)));
                in_dir(words.join(" "), yaml::text(run, "cwd"))
            });
            each.collect()
        }
        _ => Vec::new(),
    }
}

pub(super) fn reports(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    REPORTING.iter().any(|part| lower.contains(part))
        && !PUBLISHING.iter().any(|part| lower.contains(part))
}

fn equivalent(name: &str, with: &dyn Fn(&str) -> Option<String>) -> Option<Action> {
    let given = |key: &str| with(key).unwrap_or_default();
    let in_dir = |run: String, key: &str| {
        Action::Run(vec![Step {
            dir: with(key).filter(|dir| !dir.is_empty()),
            ..Step::plain(run.split_whitespace().collect::<Vec<_>>().join(" "))
        }])
    };
    Some(match name {
        "pulkitxm/rasp" => Action::Refuse("already runs a rasp pipeline"),
        "re-actors/alls-green" => Action::Refuse("only says whether the other jobs passed"),
        "actions-rs/cargo" | "clementtsang/cargo-action" => {
            in_dir(format!("cargo {} {}", given("command"), given("args")), "")
        }
        "actions-rs/clippy-check" | "actions-rs-plus/clippy-check" | "giraffate/clippy-action" => {
            in_dir(format!("cargo clippy {}", given("args")), "")
        }
        "golangci/golangci-lint-action" => in_dir(
            format!("golangci-lint run {}", given("args")),
            "working-directory",
        ),
        "pre-commit/action" => in_dir(
            format!(
                "pre-commit run --all-files {}",
                given("extra_args").replace("--all-files", "")
            ),
            "",
        ),
        "embarkstudios/cargo-deny-action" => in_dir(
            format!(
                "cargo deny {} {} {}",
                given("arguments"),
                with("command").unwrap_or_else(|| "check".to_owned()),
                given("command-arguments")
            ),
            "",
        ),
        "crate-ci/typos" => {
            let config = with("config")
                .filter(|file| !file.is_empty())
                .map_or_default(|file| format!("--config {file}"));
            in_dir(format!("typos {config} {}", given("files")), "")
        }
        "psf/black" => in_dir(
            format!(
                "black {} {}",
                with("options").unwrap_or_else(|| "--check --diff".to_owned()),
                with("src").unwrap_or_else(|| ".".to_owned())
            ),
            "",
        ),
        "chartboost/ruff-action" | "astral-sh/ruff-action" => in_dir(
            format!(
                "ruff {} {}",
                with("args").unwrap_or_else(|| "check".to_owned()),
                with("src").unwrap_or_else(|| ".".to_owned())
            ),
            "",
        ),
        "biomejs/setup-biome" => Action::Tool("biome".to_owned(), with("version")),
        "ludeeus/action-shellcheck" => {
            let folder = given("scandir");
            let folder = folder.trim_start_matches("./").trim_end_matches('/');
            let files = if folder.is_empty() || folder == "." {
                "*.sh".to_owned()
            } else {
                format!("{folder}/*.sh")
            };
            let severity = with("severity")
                .filter(|level| !level.is_empty())
                .map_or_default(|level| format!("--severity={level}"));
            in_dir(
                format!(
                    "git ls-files -z {} | xargs -0 shellcheck {severity}",
                    crate::hooks::run::quote(&files)
                ),
                "",
            )
        }
        "gradle/gradle-build-action" => with("arguments").map_or_else(
            || Action::Tool("gradle".to_owned(), with("gradle-version")),
            |args| in_dir(format!("./gradlew {args}"), "build-root-directory"),
        ),
        "nick-fields/retry" | "nick-invision/retry" => {
            match given("shell").split_whitespace().next() {
                None | Some("bash" | "sh") => Action::Run(vec![Step {
                    lang: Lang::Bash,
                    ..Step::plain(given("command").trim().to_owned())
                }]),
                Some(_) => return None,
            }
        }
        "bahmutov/npm-install" => in_dir("npm ci".to_owned(), "working-directory"),
        _ => return None,
    })
}

pub(super) fn with(step: &Yaml, key: &str) -> Option<String> {
    step.get("with")?.get(key).and_then(yaml::scalar)
}

fn is_channel(version: &str) -> bool {
    let has_date = |rest: &str| {
        rest.is_empty() || rest.starts_with('-') && rest.contains(|c: char| c.is_ascii_digit())
    };
    let is_named = ["stable", "beta", "nightly"]
        .iter()
        .any(|name| version.strip_prefix(name).is_some_and(has_date));
    let is_number = version.contains('.')
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    is_named || is_number
}
