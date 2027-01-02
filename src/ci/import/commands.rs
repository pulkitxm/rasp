use std::collections::BTreeMap;
use std::path::Path;

use super::known;
use super::risk;
use super::script::{Lang, Step};
use super::shell::{Command, commands, program};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Install {
    pub(super) command: String,
    pub(super) dir: Option<String>,
    pub(super) family: &'static str,
    pub(super) env: BTreeMap<String, String>,
}

const MANAGERS: &[(&str, &[&str], &str)] = &[
    ("npm", &["ci", "install", "i"], "npm"),
    ("pnpm", &["install", "i"], "npm"),
    ("yarn", &["", "install"], "npm"),
    ("bun", &["install", "i"], "npm"),
    ("pip", &["install"], "python"),
    ("pip3", &["install"], "python"),
    ("poetry", &["install"], "python"),
    ("pipenv", &["install", "sync"], "python"),
    ("pdm", &["install", "sync"], "python"),
    ("uv", &["sync"], "python"),
    ("bundle", &["install"], "ruby"),
    ("composer", &["install", "update"], "php"),
    ("go", &["mod"], "go"),
    ("cargo", &["fetch"], "cargo"),
    ("dotnet", &["restore"], "dotnet"),
    ("mix", &["deps.get"], "elixir"),
    ("dart", &["pub"], "dart"),
    ("flutter", &["pub"], "dart"),
];

pub(super) fn install(line: &str) -> Option<Install> {
    let line = line.trim();
    if line.contains(['$', '`', '<', '>', '{', '\\', '"', '\'', '#']) {
        return None;
    }
    let parsed = commands(line);
    let [command] = parsed.as_slice() else {
        return None;
    };
    let words: Vec<&str> = command.words.iter().map(String::as_str).collect();
    let is_python = line.starts_with("python -m pip ") || line.starts_with("python3 -m pip ");
    if !is_python && line.split_whitespace().next() != words.first().copied() {
        return None;
    }
    let (program, rest) = words.split_first()?;
    let (.., family) = MANAGERS.iter().find(|(name, verbs, _)| {
        name == program && verbs.contains(&rest.first().copied().unwrap_or(""))
    })?;
    match *program {
        "go" if rest != ["mod", "download"] => return None,
        "dart" | "flutter" if rest != ["pub", "get"] => return None,
        "composer" if rest.iter().skip(1).any(|word| !word.starts_with('-')) => return None,
        "npm" | "pnpm" | "yarn" | "bun"
            if rest
                .iter()
                .skip(1)
                .any(|word| !word.starts_with('-') || matches!(*word, "-g" | "--global")) =>
        {
            return None;
        }
        _ => {}
    }
    Some(Install {
        command: line.to_owned(),
        dir: None,
        family,
        env: BTreeMap::new(),
    })
}

pub(super) fn is_an_update(command: &str) -> bool {
    command.starts_with("composer update")
}

const READ_BY_INSTALLS: &[&str] = &[
    "NODE_ENV",
    "NPM_",
    "npm_",
    "PNPM_",
    "YARN_",
    "BUN_",
    "PIP_",
    "UV_",
    "POETRY_",
    "PUPPETEER_",
    "PLAYWRIGHT_",
    "CYPRESS_",
    "ELECTRON_",
    "HUSKY",
    "BUNDLE_",
    "COMPOSER_",
    "GOFLAGS",
    "GOPRIVATE",
    "CARGO_",
];

pub(super) fn settings(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    env.iter()
        .filter(|(name, _)| READ_BY_INSTALLS.iter().any(|known| name.starts_with(known)))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

pub(super) fn read_by_a_gemfile(
    root: &Path,
    install: &Install,
    env: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    if install.family != "ruby" {
        return BTreeMap::new();
    }
    let gemfile = env.get("BUNDLE_GEMFILE").map_or("Gemfile", String::as_str);
    let folder = root.join(install.dir.as_deref().unwrap_or_default());
    let text = rasp_write::own_text(&folder.join(gemfile)).unwrap_or_default();
    env.iter()
        .filter(|(name, _)| {
            [
                "[\"",
                "['",
                ".fetch(\"",
                ".fetch('",
                ".fetch \"",
                ".fetch '",
            ]
            .iter()
            .any(|before| {
                let read = format!("ENV{before}{name}");
                let mut rest = text.split(&read).skip(1);
                rest.any(|rest| rest.starts_with(['"', '\'']))
            })
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

fn asks_version(command: &Command) -> bool {
    const TOOLCHAINS: &[&str] = &[
        "bun",
        "bundle",
        "bundler",
        "cargo",
        "clang",
        "clang++",
        "cmake",
        "composer",
        "deno",
        "docker",
        "dotnet",
        "elixir",
        "g++",
        "gcc",
        "gem",
        "go",
        "gradle",
        "gradlew",
        "helm",
        "java",
        "javac",
        "kotlinc",
        "lua",
        "make",
        "mvn",
        "mvnw",
        "node",
        "npm",
        "perl",
        "php",
        "pip",
        "pnpm",
        "poetry",
        "python",
        "ruby",
        "rustc",
        "rustup",
        "swift",
        "terraform",
        "uv",
        "yarn",
        "zig",
    ];
    if let Some((first, rest)) = command.words.split_first()
        && known::only_looks_at_versions(program(first), rest)
    {
        return true;
    }
    let [first, last] = command.words.as_slice() else {
        return false;
    };
    let name =
        program(first).trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-'));
    match last.as_str() {
        "--version" | "-version" => true,
        "-v" | "-V" => TOOLCHAINS.contains(&name),
        "version" => TOOLCHAINS.contains(&name) && name != "make",
        _ => false,
    }
}

pub(super) fn only_shows(script: &str) -> bool {
    let found = commands(script);
    found.iter().all(|command| {
        let name = command.words.first().map_or("", |word| program(word));
        command.writes.is_empty()
            && (asks_version(command)
                || matches!(name, "" | "echo" | "pwd" | "ls" | "date" | "uname"))
    }) && !script.contains("<<")
}

fn is_a_download(command: &Command) -> bool {
    command.words.get(2).is_some_and(|word| word == "download")
}

pub(super) fn downloads_from_a_run(script: &str) -> bool {
    commands(script).iter().any(|command| {
        let words: Vec<&str> = command.words.iter().map(String::as_str).collect();
        matches!(words.as_slice(), ["gh", "run", "download", ..])
    })
}

const REPORT: &[&str] = &[
    "", ":", "[", "[[", "case", "do", "done", "echo", "elif", "else", "esac", "exit", "false",
    "fi", "for", "if", "jq", "printf", "read", "set", "test", "then", "true", "while", "{", "}",
];

pub(super) fn only_reports(script: &str) -> bool {
    commands(script).iter().all(|command| {
        let name = command.words.first().map_or("", |word| program(word));
        REPORT.contains(&name)
            || match name {
                "grep" => files_of(command) < 2,
                "cat" => files_of(command) == 0,
                _ => false,
            }
    })
}

pub(super) fn only_works_out(script: &str) -> bool {
    const LOOKS: &[&str] = &[
        "basename", "cat", "cut", "date", "dirname", "find", "grep", "head", "ls", "sed", "sort",
        "tail", "tr", "uname", "uniq", "wc",
    ];
    let lists = |command: &Command| {
        let name = command.words.first().map_or("", |word| program(word));
        let asks = |word: &String| {
            word.starts_with("--list") || word == "-l" || name == "tox" && word == "list"
        };
        matches!(name, "nox" | "tox") && command.words.iter().any(asks)
    };
    let is_quiet = |command: &Command| {
        let name = command.words.first().map_or("", |word| program(word));
        let is_plain = REPORT.contains(&name) && name != "false" || LOOKS.contains(&name);
        is_plain || lists(command) || asks_version(command)
    };
    script.contains("GITHUB_OUTPUT")
        && !super::verdict::can_fail(script)
        && commands(script).iter().all(is_quiet)
}

pub(super) fn swaps_versions(script: &str, comes_later: bool) -> Option<String> {
    let found = commands(script);
    let is_work = |command: &&Command| {
        let name = command.words.first().map_or("", |word| program(word));
        !asks_version(command) && !REPORT.contains(&name)
    };
    let mut comes_later = comes_later;
    for command in found.iter().filter(is_work) {
        let words: Vec<&str> = command.words.iter().map(String::as_str).collect();
        let given = match words.as_slice() {
            ["pip" | "pip3", "install", given @ ..] | ["uv", "pip", "install", given @ ..] => given,
            _ => &[],
        };
        let wanted: Vec<&&str> = given.iter().filter(|word| !word.starts_with('-')).collect();
        let is_capped = |word: &&&str| word.contains('<') && !word.contains(['/', '@']);
        if comes_later
            && wanted.iter().all(is_capped)
            && let Some(first) = wanted.first()
        {
            return Some((**first).to_owned());
        }
        comes_later = true;
    }
    None
}

fn files_of(command: &Command) -> usize {
    let words = command.words.iter().skip(1);
    words.filter(|word| !word.starts_with('-')).count()
}

fn prints_to_the_runner(command: &Command) -> bool {
    const FILES: &[&str] = &[
        "GITHUB_ENV",
        "GITHUB_OUTPUT",
        "GITHUB_PATH",
        "GITHUB_STEP_SUMMARY",
    ];
    let is_known = |file: &String| {
        let name = file.trim_start_matches(['$', '{']).trim_end_matches('}');
        FILES.contains(&name)
    };
    command.words.first().is_some_and(|word| word == "printf")
        && !command.writes.is_empty()
        && command.writes.iter().all(is_known)
}

pub(super) fn only_prepares(script: &str) -> bool {
    commands(script).iter().all(prepares)
}

pub(super) fn only_prepares_or_downloads(script: &str) -> bool {
    let downloads = |command: &Command| {
        let Some((first, rest)) = command.words.split_first() else {
            return false;
        };
        let name = program(first);
        let saved = risk::saved_to(name, rest);
        matches!(name, "curl" | "wget")
            && saved
                .as_deref()
                .into_iter()
                .chain(command.writes.iter().map(String::as_str))
                .any(|file| !file.starts_with("/dev/") && file != "-")
    };
    commands(script)
        .iter()
        .all(|command| prepares(command) || downloads(command))
}

fn prepares(command: &Command) -> bool {
    const LOOK: &[&str] = &[
        "",
        ":",
        "cat",
        "cd",
        "chmod",
        "command",
        "cp",
        "date",
        "echo",
        "env",
        "export",
        "hash",
        "ls",
        "mkdir",
        "mv",
        "printenv",
        "pwd",
        "rm",
        "set",
        "tar",
        "touch",
        "true",
        "type",
        "uname",
        "unzip",
        "venv",
        "virtualenv",
        "which",
    ];
    let mut given = command.words.iter().skip(1).map(String::as_str);
    let name = command.words.first().map_or("", |word| program(word));
    let verb = given.next().unwrap_or_default();
    let installs = MANAGERS.iter().any(|(manager, verbs, _)| {
        *manager == name && verbs.contains(&verb) && (name != "go" || is_a_download(command))
    });
    let asks_for_help = command.words.iter().any(|word| word == "--help");
    command.writes.is_empty() && (asks_version(command) || asks_for_help)
        || installs
        || LOOK.contains(&name)
        || prints_to_the_runner(command)
        || matches!(
            (name, verb),
            (
                "git",
                "branch"
                    | "config"
                    | "describe"
                    | "fetch"
                    | "log"
                    | "rev-parse"
                    | "show"
                    | "status"
            ) | ("deno", "install")
                | ("exit", "0")
                | ("uv", "venv")
        )
        || (name, verb) == ("uv", "pip")
            && given
                .next()
                .is_some_and(|what| matches!(what, "install" | "sync"))
        || matches!(
            name,
            "autogen.sh" | "autoreconf" | "bootstrap" | "bootstrap.sh" | "config" | "configure"
        )
}

pub(super) fn step_only_prepares(root: &Path, step: &Step) -> bool {
    let folder = root.join(step.dir.as_deref().unwrap_or_default());
    let is_an_installer = |command: &Command| {
        let [file] = command.words.as_slice() else {
            return false;
        };
        file.contains('/')
            && command.writes.is_empty()
            && rasp_write::own_text(&folder.join(file))
                .is_some_and(|text| risk::is_shell_script(file, &text) && only_prepares(&text))
    };
    only_prepares_or_downloads(&step.run) || commands(&step.run).iter().all(is_an_installer)
}

pub(super) fn split_installs(step: Step) -> (Vec<Install>, Option<Step>) {
    let mut installs = Vec::new();
    let is_plain = step.env.is_empty()
        && matches!(step.lang, Lang::Shell | Lang::Bash)
        && !step.may_fail
        && step.only_on.is_none();
    if !is_plain {
        return (installs, Some(step));
    }
    let mut rest: Vec<&str> = step.run.lines().collect();
    let mut held: Vec<&str> = Vec::new();
    while let Some(first) = rest.first() {
        if first.trim().is_empty() {
            _ = rest.remove(0);
        } else if let Some(found) = install(first) {
            installs.push(Install {
                dir: step.dir.clone(),
                ..found
            });
            _ = rest.remove(0);
        } else if only_shows(first) && !first.trim_end().ends_with('\\') {
            held.push(rest.remove(0));
        } else {
            break;
        }
    }
    if installs.is_empty() {
        return (installs, Some(step));
    }
    held.extend(rest);
    let run = held.join("\n");
    let left = (!run.trim().is_empty()).then(|| Step {
        run,
        name: step.name.clone(),
        ..step
    });
    (installs, left)
}

pub(super) fn others_in(script: &str, why: &str) -> Vec<String> {
    const SMALL: &[&str] = &[
        "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
        "{", "}", "", "[", "[[", ":", "cd", "echo", "exit", "export", "mkdir", "printf", "set",
        "sudo", "test", "true",
    ];
    let is_told = |name: &str| {
        why.split(|c: char| c.is_whitespace() || c == '`')
            .any(|word| program(word) == name)
    };
    let mut names: Vec<String> = Vec::new();
    for command in commands(script) {
        let name = command.words.first().map_or("", |word| program(word));
        let is_new = !names.iter().any(|known| known == name);
        if is_new && !SMALL.contains(&name) && !is_told(name) {
            names.push(name.to_owned());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::{Step, install, only_prepares, step_only_prepares};

    #[test]
    fn a_command_beside_an_echo_to_the_runner_is_no_preparation() {
        for line in [
            "echo \"a=b; c && d\" >> $GITHUB_ENV",
            "echo \"## Tests | $RUNNER_OS\" >> \"${GITHUB_STEP_SUMMARY}\"",
            "printf 'count=%s\\n' 3 >> \"$GITHUB_OUTPUT\"",
            "echo \"sha=$(git rev-parse HEAD)\" >> $GITHUB_OUTPUT",
            "echo \"$HOME/bin\" >> $GITHUB_PATH",
        ] {
            assert!(only_prepares(line), "{line}");
        }
        for line in [
            "echo \"## Tests\" && cargo test >> $GITHUB_STEP_SUMMARY",
            "echo \"## Tests\"; cargo test >> $GITHUB_STEP_SUMMARY",
            "echo \"## Tests\" || cargo test >> $GITHUB_STEP_SUMMARY",
            "echo \"## Tests\" | cargo test >> $GITHUB_STEP_SUMMARY",
            "echo \"count=$(cargo test)\" >> $GITHUB_OUTPUT",
            "echo \"count=`cargo test`\" >> $GITHUB_OUTPUT",
            "echo <(cargo test) >> $GITHUB_STEP_SUMMARY",
            "printf '%s' \"$(cargo test)\" >> $GITHUB_OUTPUT",
            "printf done",
        ] {
            assert!(!only_prepares(line), "{line}");
        }
    }

    #[test]
    fn an_environment_or_a_script_that_only_installs_is_preparation() {
        for line in [
            "python -m venv .venv\n.venv/bin/pip install -e .[test]",
            "uv venv --allow-existing",
            "uv pip install -e . --group dev",
            "virtualenv .venv",
        ] {
            assert!(only_prepares(line), "{line}");
        }
        for line in ["uv pip check", ".venv/bin/pytest", "uv run pytest"] {
            assert!(!only_prepares(line), "{line}");
        }
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            std::fs::write(dir.path().join(name), format!("#!/bin/sh -e\n{text}\n")).unwrap();
        };
        write("install", "set -x\nuv sync --frozen");
        write("check", "uv sync --frozen\nuv run mypy shop");
        for (run, is_preparation) in [
            ("./install", true),
            ("./check", false),
            ("./install\n./check", false),
            ("./missing", false),
            ("./install --all", false),
        ] {
            let step = Step::plain(run);
            assert_eq!(
                step_only_prepares(dir.path(), &step),
                is_preparation,
                "{run}"
            );
        }
    }

    #[test]
    fn installs_are_whole_lines_without_packages() {
        for line in [
            "npm ci",
            "yarn",
            "yarn install --immutable",
            "pip install -r requirements.txt",
            "python -m pip install -e .",
            "go mod download",
            "npm ci --ignore-scripts",
            "composer update --prefer-dist",
        ] {
            assert!(install(line).is_some(), "{line}");
        }
        for line in [
            "npm install left-pad",
            "npm test",
            "cd web && npm ci",
            "yarn build",
            "FOO=1 npm ci",
            "go mod tidy",
            "npm run ci",
            "composer update acme/shop",
        ] {
            assert!(install(line).is_none(), "{line}");
        }
    }
}
