use std::collections::BTreeMap;

use super::script::{Lang, Step};
use super::shell::{commands, program};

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
        matches!(
            name,
            "" | "cd" | "echo" | "export" | "ls" | "mkdir" | "pwd" | "set"
        )
    })
}

pub(super) fn installs_midway(script: &str) -> bool {
    script
        .lines()
        .flat_map(|line| line.split("&&"))
        .filter_map(install)
        .any(|install| !matches!(install.family, "python" | "go" | "cargo"))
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

const WRITES: &[&str] = &[
    "build", "bundle", "compile", "generate", "gen", "codegen", "install", "package", "pack",
    "assemble", "prepare", "docs", "ci",
];

const ALWAYS_WRITE: &[&str] = &[
    "make",
    "just",
    "task",
    "mvn",
    "mvnw",
    "gradle",
    "gradlew",
    "dotnet",
    "cmake",
    "ninja",
    "msbuild",
    "xcodebuild",
];

const LOCKED: &[&str] = &["echo", "cargo", "go", "bazel", "cd", "mkdir", "test", "["];

pub(super) fn writes(script: &str) -> bool {
    commands(script)
        .iter()
        .map(|command| &command.words)
        .any(|words| {
            let name = words.first().map_or("", |word| program(word));
            !LOCKED.contains(&name)
                && (ALWAYS_WRITE.contains(&name)
                    || words.iter().any(|word| {
                        word.split([':', '-', '_', '.', '/'])
                            .any(|part| WRITES.contains(&part))
                    }))
        })
}

pub(super) fn is_dated(words: &[String]) -> bool {
    const FRESH: &[&str] = &[
        "audit",
        "outdated",
        "deny",
        "advisories",
        "lychee",
        "snyk",
        "safety",
        "osv-scanner",
        "trivy",
        "grype",
    ];
    words.iter().any(|word| {
        word.split([':', '-']).any(|part| FRESH.contains(&part)) || FRESH.contains(&word.as_str())
    })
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
