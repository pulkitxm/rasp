use std::path::Path;

use super::commands::only_prepares;
use super::risk::is_an_install;
use super::script::Step;
use super::shell::{commands, program};

const BUILD: &[&str] = &[
    "assemble",
    "bootstrap",
    "build",
    "bundle",
    "cc",
    "clang",
    "cmake",
    "codegen",
    "compile",
    "configure",
    "g++",
    "gcc",
    "generate",
    "make",
    "meson",
    "ninja",
    "prepare",
    "rollup",
    "tsc",
    "webpack",
];
const CHECK: &[&str] = &[
    "check", "clean", "deploy", "doc", "docs", "fmt", "format", "lint", "publish", "test", "tests",
    "upload",
];
const FETCH: &[&str] = &["add", "ci", "get", "i", "install"];
const SAYS: &[&str] = &["echo", "printf"];
const BUILD_BY_THEMSELVES: &[&str] = &["cargo", "go"];

#[derive(Debug)]
struct Script {
    label: String,
    builds: bool,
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

fn builds(run: &str) -> bool {
    commands(run).iter().any(|command| {
        let Some((first, rest)) = command.words.split_first() else {
            return false;
        };
        let name = program(first);
        let given = || {
            rest.iter()
                .filter(|word| !word.starts_with('-') && !word.contains('='))
        };
        let names = |wanted: &[&str]| {
            given()
                .take(3)
                .any(|word| words(word).any(|part| wanted.contains(&part)))
        };
        let is_a_maker = words(name).any(|part| BUILD.contains(&part));
        let fetches = !is_a_maker && given().take(3).any(|word| FETCH.contains(&word.as_str()));
        !fetches
            && !BUILD_BY_THEMSELVES.contains(&name)
            && !SAYS.contains(&name)
            && (is_a_maker && !names(CHECK) || names(BUILD))
    })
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
        let builds = builds(run);
        if builds || is_work(why) {
            self.scripts.push(Script {
                label: label.to_owned(),
                builds,
            });
        }
    }

    pub(super) fn needed_by(&self, step: &Step, root: &Path) -> Option<String> {
        let last = self.scripts.last().filter(|_| !only_prepares(&step.run))?;
        let builds = self.scripts.iter().rfind(|script| script.builds);
        let script = builds.or_else(|| runs_what_is_built(step, root).then_some(last))?;
        Some(format!(
            "`{}` is left out, and a later step may need what it builds",
            script.label
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::builds;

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
        ] {
            assert!(builds(run), "{run}");
        }
        for run in [
            "make lint",
            "make test",
            "grove lint --all",
            "cargo build",
            "go build ./...",
            "echo build",
            "sudo apt-get install -y build-essential cmake",
            "pip install build",
            "npm install -g webpack",
            "make deploy",
            "prettier --write src",
        ] {
            assert!(!builds(run), "{run}");
        }
    }
}
