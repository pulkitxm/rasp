use std::collections::BTreeSet;
use std::path::Path;

use super::commands::only_prepares;
use super::risk::is_an_install;
use super::script::Step;
use super::shell::{Command, commands, program};

const BUILD: &[&str] = &[
    "assemble",
    "autogen",
    "autoreconf",
    "bake",
    "bootstrap",
    "build",
    "bundle",
    "cc",
    "clang",
    "cmake",
    "codegen",
    "compile",
    "configure",
    "dist",
    "esbuild",
    "g++",
    "gcc",
    "generate",
    "grunt",
    "gulp",
    "mage",
    "make",
    "meson",
    "ninja",
    "package",
    "prepare",
    "rollup",
    "tsc",
    "wasm",
    "webpack",
];
const CHECK: &[&str] = &[
    "audit",
    "bench",
    "check",
    "clean",
    "clippy",
    "coverage",
    "deploy",
    "doc",
    "docs",
    "e2e",
    "fmt",
    "format",
    "lint",
    "publish",
    "scan",
    "spec",
    "test",
    "tests",
    "typecheck",
    "upload",
    "validate",
    "validator",
    "verify",
];
const FETCH: &[&str] = &[
    "add", "ci", "config", "dedupe", "get", "i", "install", "set", "update", "upgrade",
];
const SHELL: &[&str] = &[
    ".", "source", "[", "[[", "}", "break", "continue", "done", "esac", "fi", "for", "return",
    "shift", "exit", "false", "read", "test",
];
const CHECKERS: &[&str] = &[
    "sed",
    "actionlint",
    "ansible-lint",
    "biome",
    "black",
    "codecov",
    "codespell",
    "corepack",
    "coveralls",
    "ctest",
    "curl",
    "docker",
    "echo",
    "eslint",
    "flake8",
    "gh",
    "git",
    "golangci-lint",
    "gpg",
    "hadolint",
    "isort",
    "jest",
    "jq",
    "kill",
    "killall",
    "markdownlint",
    "mocha",
    "mypy",
    "nox",
    "oxfmt",
    "oxlint",
    "phpcs",
    "phpstan",
    "phpunit",
    "playwright",
    "pre-commit",
    "printf",
    "prettier",
    "ps",
    "psalm",
    "pylint",
    "pyright",
    "pytest",
    "rm",
    "rspec",
    "rubocop",
    "ruff",
    "rustfmt",
    "semgrep",
    "shellcheck",
    "shfmt",
    "sleep",
    "ssh-add",
    "ssh-agent",
    "tox",
    "tr",
    "trivy",
    "typos",
    "vitest",
    "vulture",
    "wget",
    "yamllint",
    "zizmor",
];
const BUILD_BY_THEMSELVES: &[&str] = &["cargo", "go"];
const BUILDING: &[&str] = &[
    "b", "build", "install", "r", "run", "rustc", "t", "test", "zigbuild",
];
const LASTING: &[&str] = &["b", "build", "install", "rustc", "zigbuild"];
const INTERPRETERS: &[&str] = &["bash", "java", "node", "python", "python3", "ruby", "sh"];
const GENERATE: &[&str] = &["codegen", "generate", "xtask"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Builds,
    Checks,
    Unknown,
}

#[derive(Debug)]
struct Script {
    label: String,
    kind: Kind,
    is_work: bool,
    is_vague: bool,
}

#[derive(Debug, Default)]
pub(super) struct Lost {
    scripts: Vec<Script>,
    folders: Vec<(String, String)>,
}

fn uses_folder(step: &Step, folder: &str) -> bool {
    const ROOTS: &[&str] = &[
        "./",
        "$RASP_ROOT/",
        "${RASP_ROOT}/",
        "$GITHUB_WORKSPACE/",
        "${GITHUB_WORKSPACE}/",
    ];
    let is_inside = |path: &str| {
        let path = ROOTS
            .iter()
            .find_map(|root| path.strip_prefix(root))
            .unwrap_or(path);
        path.strip_prefix(folder)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    step.dir.as_deref().is_some_and(is_inside)
        || commands(&step.run)
            .iter()
            .flat_map(|command| {
                let given = command.sets.iter().map(|(_, value)| value);
                command.words.iter().chain(given)
            })
            .any(|word| {
                let value = word
                    .split_once('=')
                    .map_or(word.as_str(), |(_, value)| value);
                value.split(':').any(is_inside)
            })
}

fn is_work(why: &str) -> bool {
    !is_an_install(why) && !why.contains("needs the secret")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '+'))
}

fn kind_of_word(word: &str) -> Option<Kind> {
    words(word).find_map(|part| {
        if BUILD.contains(&part) {
            Some(Kind::Builds)
        } else {
            (CHECK.contains(&part) || part.ends_with("lint")).then_some(Kind::Checks)
        }
    })
}

fn kind_of_command(command: &Command) -> Kind {
    let mut words = command.words.as_slice();
    if words.first().is_some_and(|word| program(word) == "sudo") {
        let is_an_option = |word: &String| word.starts_with('-') || word.contains('=');
        let options = words.iter().skip(1).take_while(|word| is_an_option(word));
        words = words.get(1 + options.count()..).unwrap_or_default();
    }
    let Some((first, rest)) = words.split_first() else {
        return Kind::Checks;
    };
    let name = program(first);
    let is_judged = |word: &String| word == "$" || word.contains("ssh-agent");
    if name == "eval" && rest.iter().all(is_judged) {
        return Kind::Checks;
    }
    if name == "bundle" {
        let inside = rest.strip_prefix(&["exec".to_owned()]);
        return inside.map_or(Kind::Checks, |inside| {
            kind_of_command(&Command {
                words: inside.to_vec(),
                ..Command::default()
            })
        });
    }
    if BUILD_BY_THEMSELVES.contains(&name) {
        let generates = |word: &String| GENERATE.contains(&word.as_str());
        return if rest.iter().any(generates) {
            Kind::Builds
        } else {
            Kind::Checks
        };
    }
    let given: Vec<&str> = rest
        .iter()
        .map(String::as_str)
        .filter(|word| !word.starts_with('-') && !word.contains('='))
        .take(3)
        .collect();
    let by_name = kind_of_word(name);
    let fetches = given.iter().any(|word| FETCH.contains(word));
    let told: Vec<Kind> = given.iter().filter_map(|word| kind_of_word(word)).collect();
    let is_a_checker = SHELL.contains(&name) || CHECKERS.contains(&name) && name != "docker";
    if is_a_checker || by_name != Some(Kind::Builds) && fetches {
        Kind::Checks
    } else if told.contains(&Kind::Builds) {
        Kind::Builds
    } else if !told.is_empty() || given.iter().any(|word| CHECKERS.contains(word)) {
        Kind::Checks
    } else {
        by_name.unwrap_or(Kind::Unknown)
    }
}

fn kind_of(run: &str) -> Kind {
    let mut kind = Kind::Checks;
    for command in commands(run) {
        match kind_of_command(&command) {
            Kind::Builds => return Kind::Builds,
            Kind::Unknown => kind = Kind::Unknown,
            Kind::Checks => {}
        }
    }
    if kind == Kind::Unknown && only_prepares(run) {
        return Kind::Checks;
    }
    kind
}

fn package_scripts(run: &str, folder: &Path, seen: &mut BTreeSet<String>) -> String {
    const CALLS: &[&str] = &["run", "run-script", "exec"];
    let package = rasp_write::own_text(&folder.join("package.json")).unwrap_or_default();
    let package: serde_json::Value = serde_json::from_str(&package).unwrap_or_default();
    let mut whole = run.to_owned();
    for command in commands(run) {
        let mut words = command.words.iter().map(String::as_str);
        let is_a_manager = words
            .next()
            .is_some_and(|word| matches!(program(word), "npm" | "pnpm" | "yarn" | "bun"));
        let script = words.find(|word| !word.starts_with('-') && !CALLS.contains(word));
        let Some(script) = script.filter(|_| is_a_manager) else {
            continue;
        };
        for name in [
            format!("pre{script}"),
            script.to_owned(),
            format!("post{script}"),
        ] {
            let text = package.get("scripts").and_then(|all| all.get(&name));
            let text = text.and_then(serde_json::Value::as_str);
            if let Some(text) = text.filter(|_| seen.insert(name)) {
                whole.push('\n');
                whole.push_str(&package_scripts(text, folder, seen));
            }
        }
    }
    whole
}

fn may_make_a_program(run: &str) -> bool {
    const FETCHING: &[&str] = &["clone", "cp", "download", "pull"];
    commands(run).iter().any(|command| {
        let names: Vec<&str> = command.words.iter().map(|word| program(word)).collect();
        let has = |known: &[&str]| names.iter().any(|name| known.contains(name));
        let is_a_builder = has(BUILD_BY_THEMSELVES) && has(BUILDING);
        let fetches = has(&["curl", "wget"])
            || has(&["aws", "docker", "gh", "git", "gsutil"]) && has(FETCHING);
        is_a_builder || fetches || kind_of_command(command) == Kind::Unknown
    }) && !only_prepares(run)
}

fn runs_what_is_built(step: &Step, root: &Path) -> bool {
    const INSTALLED: &[&str] = &["node_modules", ".venv", "venv", "vendor"];
    let folder = root.join(step.dir.as_deref().unwrap_or_default());
    let mut inside = String::new();
    commands(&step.run).iter().any(|command| {
        let Some((first, rest)) = command.words.split_first() else {
            return false;
        };
        if first == "cd" {
            inside.push_str(rest.first().map_or("", String::as_str));
            inside.push('/');
            return false;
        }
        let given = rest.iter().find(|word| !word.starts_with('-'));
        let file = given
            .filter(|_| INTERPRETERS.contains(&program(first)))
            .unwrap_or(first);
        let is_a_path = file.contains('/') || file != first;
        let is_ours = !file.starts_with(['/', '~', '$'])
            && !file.split('/').any(|part| INSTALLED.contains(&part));
        let is_built = |path: &str| crate::hooks::git::ignores(&folder, path);
        is_a_path && is_ours && (is_built(file) || is_built(&format!("{inside}{file}")))
    })
}

fn cloned_into(command: &Command) -> Option<&str> {
    const TAKE_A_VALUE: &[&str] = &[
        "-b", "-c", "-j", "-o", "--branch", "--config", "--depth", "--filter", "--jobs", "--origin",
    ];
    let mut words = command.words.iter().map(String::as_str);
    if words.next().map(program) != Some("git") || words.next() != Some("clone") {
        return None;
    }
    let mut given = Vec::new();
    while let Some(word) = words.next() {
        if TAKE_A_VALUE.contains(&word) {
            _ = words.next();
        } else if !word.starts_with('-') {
            given.push(word);
        }
    }
    let address = given
        .first()?
        .trim_end_matches('/')
        .trim_end_matches(".git");
    given
        .get(1)
        .copied()
        .or_else(|| address.rsplit(['/', ':']).next())
}

impl Lost {
    fn push(&mut self, label: &str, kind: Kind, is_work: bool) {
        self.scripts.push(Script {
            label: label.to_owned(),
            kind,
            is_work,
            is_vague: false,
        });
    }

    pub(super) fn add(&mut self, label: &str, run: &str, why: &str, folder: &Path) {
        let kind = match kind_of(&package_scripts(run, folder, &mut BTreeSet::new())) {
            Kind::Builds => Kind::Builds,
            _ => kind_of(run),
        };
        if kind == Kind::Builds || is_work(why) || may_make_a_program(run) {
            self.push(label, kind, is_work(why));
        }
        for place in commands(run).iter().filter_map(cloned_into) {
            self.checkout(label, place, folder);
        }
    }

    pub(super) fn checkout(&mut self, label: &str, path: &str, root: &Path) {
        let folder = path.trim().trim_start_matches("./").trim_matches('/');
        if !folder.is_empty() && folder != "." && !root.join(folder).exists() {
            self.folders.push((label.to_owned(), folder.to_owned()));
        }
    }

    pub(super) fn skip(&mut self, label: &str, run: &str) {
        let kind = kind_of(run);
        if kind == Kind::Builds || may_make_a_program(run) {
            self.push(label, kind, false);
        }
    }

    pub(super) fn skip_action(&mut self, label: &str, uses: &str, given: &[String]) {
        const BUILDERS: &[&str] = &[
            "bake",
            "build",
            "cibuildwheel",
            "compile",
            "goreleaser",
            "maturin",
        ];
        let is_a_builder = !words(uses).any(|part| part == "attest")
            && words(uses).any(|part| BUILDERS.contains(&part));
        let builds = is_a_builder || given.iter().any(|run| kind_of(run) == Kind::Builds);
        if !builds && given.is_empty() && super::actions::reports(uses) {
            return;
        }
        self.push(
            label,
            if builds { Kind::Builds } else { Kind::Checks },
            builds,
        );
        if let Some(script) = self.scripts.last_mut() {
            script.is_vague = !builds;
        }
    }

    pub(super) fn ran(&mut self, run: &str) {
        if only_prepares(run) {
            return;
        }
        let builds = |command: &Command| {
            let mut words = command.words.iter().map(|word| program(word));
            let is_a_builder = words.any(|name| BUILD_BY_THEMSELVES.contains(&name));
            is_a_builder
                && words
                    .find(|word| !word.starts_with(['-', '+']))
                    .is_some_and(|verb| LASTING.contains(&verb))
        };
        if kind_of(run) == Kind::Builds || commands(run).iter().any(builds) {
            self.scripts.retain(|script| !script.is_vague);
        }
    }

    pub(super) fn build(&self) -> Option<String> {
        let mut scripts = self.scripts.iter().rev();
        let script = scripts.find(|script| script.kind == Kind::Builds)?;
        Some(script.label.clone())
    }

    pub(super) fn needed_by(&self, step: &Step, root: &Path) -> Option<String> {
        let mut folders = self.folders.iter();
        if let Some((label, folder)) = folders.find(|(_, folder)| uses_folder(step, folder)) {
            return Some(format!(
                "`{label}` is left out, and a later step uses its folder {folder}"
            ));
        }
        if only_prepares(&step.run) {
            return None;
        }
        let last = self.scripts.last()?;
        let built = self
            .scripts
            .iter()
            .rfind(|script| script.kind == Kind::Builds);
        let builds = || runs_what_is_built(step, root).then_some(last);
        if let Some(script) = built.or_else(builds) {
            return Some(format!(
                "`{}` is left out, and a later step may need what it builds",
                script.label
            ));
        }
        let is_unknown = |script: &&Script| script.kind == Kind::Unknown && script.is_work;
        let script = self.scripts.iter().rfind(is_unknown)?;
        Some(format!(
            "`{}` is left out, and a later step may need what it does",
            script.label
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, kind_of};

    #[test]
    fn a_step_that_builds_is_told_from_one_that_checks() {
        for run in [
            "make",
            "make CC=clang -j4",
            "make valgrind",
            "$BUILD_CMD build --locked",
            "frob build",
            "npm run build:css",
            "./scripts/compile.sh",
            "cmake --build out",
            "gcc -o app app.c",
            "sudo apt-get install -y gcc && make build",
            "npm run dist",
            "npx gulp",
            "make test build",
            "sudo make all",
            "sudo ./build.sh",
            "sudo -E npm run build",
            "go generate ./...",
            "node scripts/build.js",
            "npm run bundle",
            "npx tsc -p .",
            "npx esbuild a.ts --outfile=out/a.js",
            "bundle exec rake build",
            "eval $(ssh-agent -s) && ssh-add key && make build",
            "eval $(make build)",
        ] {
            assert!(kind_of(run) == Kind::Builds, "{run}");
        }
        for run in [
            "make lint",
            "sudo rm -rf /opt/thing",
            "source .venv/bin/activate",
            "make test",
            "grove lint --all",
            "cargo build",
            "go build ./...",
            "echo build",
            "sudo apt-get install -y build-essential cmake",
            "pip install build",
            "npm install -g webpack",
            "make deploy",
            "frob check-build-files",
            "go get -v -t -d ./...",
            "npx eslint src/build",
            "scripts/cmakelint.sh",
            "npm config set loglevel error",
            "if [ \"$BASE\" != main ]; then echo no; exit 1; fi",
            "prettier --write src",
            "corepack enable && corepack prepare yarn@stable --activate",
            "bundle config set --local path vendor/bundle",
            "bundle update --bundler",
            "bundle exec rspec",
            "eval $(ssh-agent -s)",
            "eval \"$(ssh-agent -s)\"",
            "ssh-add key",
            "echo \"$KEY\" | tr -d '\\r' | ssh-add -",
        ] {
            assert!(kind_of(run) == Kind::Checks, "{run}");
        }
    }
}
