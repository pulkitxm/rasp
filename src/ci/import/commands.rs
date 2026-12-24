use std::collections::{BTreeMap, BTreeSet};

use super::script::{Lang, Step};
use super::shell::{commands, joined, program};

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
    ("composer", &["install"], "php"),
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

pub(super) fn only_shows(script: &str) -> bool {
    let found = commands(script);
    found.iter().all(|command| {
        let name = command.words.first().map_or("", |word| program(word));
        let asks_version = command.words.len() == 2
            && command.words.last().is_some_and(|word| {
                matches!(
                    word.as_str(),
                    "--version" | "-v" | "-V" | "version" | "-version"
                )
            });
        command.writes.is_empty()
            && (asks_version || matches!(name, "" | "echo" | "pwd" | "ls" | "date" | "uname"))
    }) && !script.contains("<<")
}

pub(super) fn only_prepares(script: &str) -> bool {
    commands(script).iter().all(|command| {
        let name = command.words.first().map_or("", |word| program(word));
        let verb = command.words.get(1).map_or("", String::as_str);
        let installs = MANAGERS
            .iter()
            .any(|(manager, verbs, _)| *manager == name && verbs.contains(&verb));
        let asks_version = command.writes.is_empty()
            && matches!(command.words.as_slice(), [_, last] if last == "--version");
        asks_version
            || installs
            || matches!(
                name,
                "" | "cd" | "echo" | "export" | "ls" | "mkdir" | "pwd" | "set"
            )
    })
}

const BUILDS_NOTHING: &[&str] = &[
    "lint", "fmt", "format", "tidy", "cppcheck", "style", "docs", "doc", "help", "version", "spell",
];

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

#[derive(Debug, Default)]
pub(super) struct Folders {
    pub(super) kept: BTreeSet<String>,
    pub(super) configured: BTreeMap<String, Configured>,
}

#[derive(Debug, Default)]
pub(super) struct Configured {
    pub(super) keeps: &'static [&'static str],
    pub(super) commands: Vec<String>,
}

const CMAKE_KEEPS: &[&str] = &["CMakeCache.txt", "CMakeFiles"];
const MESON_KEEPS: &[&str] = &["meson-private", "meson-info"];

fn builds_nothing(rest: &[&str]) -> bool {
    let mut targets = rest
        .iter()
        .filter(|word| !word.starts_with('-') && !word.contains('='))
        .peekable();
    targets.peek().is_some()
        && targets.all(|target| {
            target
                .split(['-', '_', ':'])
                .any(|part| BUILDS_NOTHING.contains(&part))
        })
}

fn folder_of(name: &str, rest: &[&str], dir: &str) -> Option<(String, &'static [&'static str])> {
    let after = |flag: &str| {
        rest.iter().enumerate().find_map(|(at, word)| {
            let value = word.strip_prefix(flag)?;
            if value.is_empty() {
                return rest.get(at + 1).copied();
            }
            Some(value.trim_start_matches('='))
        })
    };
    let has = |flags: &[&str]| rest.iter().any(|word| flags.contains(word));
    match name {
        "cmake" if has(&["--build", "--install", "-E", "-P", "--version", "--help"]) => None,
        "cmake" if has(&["--preset"]) || rest.iter().any(|word| word.starts_with("--preset=")) => {
            Some((format!("of the preset {}", after("--preset")?), &[]))
        }
        "cmake" => Some((inside(dir, after("-B").unwrap_or_default()), CMAKE_KEEPS)),
        "meson" if has(&["test", "compile", "install", "--version"]) => None,
        "meson" => {
            let folder = rest
                .iter()
                .filter(|word| !word.starts_with('-'))
                .find(|word| **word != "setup");
            Some((inside(dir, folder?), MESON_KEEPS))
        }
        "make" | "gmake" | "ninja" if !builds_nothing(rest) => {
            Some((inside(dir, after("-C").unwrap_or_default()), &[]))
        }
        "configure" => Some((dir.to_owned(), &[])),
        _ => None,
    }
}

pub(super) fn build_folders(steps: &[Step]) -> Folders {
    let mut folders = Folders::default();
    for step in steps {
        let mut dir = step.dir.clone().unwrap_or_default();
        for command in commands(&step.run) {
            let mut words = command.words.iter();
            let name = words.next().map_or("", |word| program(word));
            let rest: Vec<&str> = words.map(String::as_str).collect();
            if name == "cd" {
                dir = inside(&dir, rest.first().copied().unwrap_or_default());
            }
            match folder_of(name, &rest, &dir) {
                Some((folder, &[])) => _ = folders.kept.insert(folder),
                Some((folder, keeps)) => {
                    let configured = folders.configured.entry(folder).or_default();
                    configured.keeps = keeps;
                    configured.commands.push(rest.join(" "));
                }
                None => {}
            }
        }
    }
    let Folders { kept, configured } = &mut folders;
    kept.retain(|folder| !configured.contains_key(folder));
    folders
}

pub(super) fn others_in(script: &str, why: &str) -> Vec<String> {
    const SMALL: &[&str] = &[
        "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
        "{", "}", "", "[", "[[", ":", "cd", "echo", "exit", "export", "mkdir", "printf", "set",
        "sudo", "test", "true",
    ];
    let mut names: Vec<String> = Vec::new();
    for command in commands(script) {
        let name = command.words.first().map_or("", |word| program(word));
        let is_new = !names.iter().any(|known| known == name);
        if is_new && !SMALL.contains(&name) && !why.contains(name) {
            names.push(name.to_owned());
        }
    }
    names
}

pub(super) fn relocks(script: &str, mut has: impl FnMut(&str) -> bool) -> Option<String> {
    const SETTINGS: &[&str] = &["UV_RESOLUTION", "UV_PRERELEASE", "UV_EXCLUDE_NEWER"];
    const FLAGS: &[&str] = &[
        "--upgrade",
        "-U",
        "--upgrade-package",
        "-P",
        "--resolution",
        "--prerelease",
        "--exclude-newer",
        "--fork-strategy",
    ];
    let script = joined(script);
    script
        .split(['\n', ';', '&', '|', '(', ')'])
        .find_map(|part| {
            let mut words = part
                .split_whitespace()
                .skip_while(|word| program(word) != "uv");
            let verb = words
                .nth(1)
                .filter(|verb| matches!(*verb, "sync" | "run"))?;
            let own: Vec<&str> = words
                .take_while(|word| verb == "sync" || word.starts_with('-'))
                .filter_map(|word| word.split('=').next())
                .collect();
            if own
                .iter()
                .any(|word| matches!(*word, "--frozen" | "--locked"))
            {
                return None;
            }
            let flag = FLAGS.iter().find(|flag| own.contains(flag));
            flag.or_else(|| SETTINGS.iter().find(|name| has(name)))
                .map(|cause| {
                    format!("{cause} makes `uv {verb}` write uv.lock anew, which git tracks")
                })
        })
}

fn inside(dir: &str, name: &str) -> String {
    let from_the_root = ["$RASP_ROOT", "${RASP_ROOT}"]
        .iter()
        .find_map(|root| name.strip_prefix(root));
    let mut parts: Vec<&str> = if from_the_root.is_some() {
        Vec::new()
    } else {
        dir.split('/').filter(|part| !part.is_empty()).collect()
    };
    for part in from_the_root.unwrap_or(name).split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::install;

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
        ] {
            assert!(install(line).is_none(), "{line}");
        }
    }
}
