use std::path::Path;

use super::commands::only_prepares;
use super::risk::is_an_install;
use super::script::Step;
use super::shell::{Command, commands, program};

const BUILD: &[&str] = &[
    "assemble",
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
const CHECKERS: &[&str] = &[
    ".",
    "source",
    "[",
    "[[",
    "}",
    "break",
    "continue",
    "done",
    "esac",
    "fi",
    "for",
    "return",
    "shift",
    "exit",
    "false",
    "read",
    "sed",
    "test",
    "actionlint",
    "ansible-lint",
    "biome",
    "black",
    "codecov",
    "codespell",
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
    "tox",
    "trivy",
    "typos",
    "vitest",
    "vulture",
    "wget",
    "yamllint",
    "zizmor",
];
const BUILD_BY_THEMSELVES: &[&str] = &["cargo", "go"];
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
}

#[derive(Debug, Default)]
pub(super) struct Lost {
    scripts: Vec<Script>,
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
    let is_a_checker = CHECKERS.contains(&name) && name != "docker";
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

fn runs_what_is_built(step: &Step, root: &Path) -> bool {
    let folder = root.join(step.dir.as_deref().unwrap_or_default());
    commands(&step.run).iter().any(|command| {
        command.words.first().is_some_and(|first| {
            let is_a_path = first.contains('/') && !first.starts_with(['/', '~', '$']);
            is_a_path && crate::hooks::git::succeeds(&folder, &["check-ignore", "-q", "--", first])
        })
    })
}

impl Lost {
    pub(super) fn add(&mut self, label: &str, run: &str, why: &str) {
        let kind = kind_of(run);
        if kind == Kind::Builds || is_work(why) {
            self.scripts.push(Script {
                label: label.to_owned(),
                kind,
            });
        }
    }

    pub(super) fn skip(&mut self, label: &str, run: &str) {
        if kind_of(run) == Kind::Builds {
            self.scripts.push(Script {
                label: label.to_owned(),
                kind: Kind::Builds,
            });
        }
    }

    pub(super) fn skip_action(&mut self, label: &str, uses: &str) {
        if words(uses).any(|part| ["bake", "build", "compile", "wasm"].contains(&part)) {
            self.scripts.push(Script {
                label: label.to_owned(),
                kind: Kind::Builds,
            });
        }
    }

    pub(super) fn needed_by(&self, step: &Step, root: &Path) -> Option<String> {
        let last = self.scripts.last().filter(|_| !only_prepares(&step.run))?;
        let of_kind = |kind: Kind| self.scripts.iter().rfind(|script| script.kind == kind);
        let builds = || runs_what_is_built(step, root).then_some(last);
        if let Some(script) = of_kind(Kind::Builds).or_else(builds) {
            return Some(format!(
                "`{}` is left out, and a later step may need what it builds",
                script.label
            ));
        }
        let script = of_kind(Kind::Unknown)?;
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
        ] {
            assert!(kind_of(run) == Kind::Checks, "{run}");
        }
    }
}
