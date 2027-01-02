use std::collections::BTreeSet;
use std::path::Path;

use super::ways::{self, writes_to};

pub(crate) const WHOLE: &str = "\0whole";

pub(super) const PACKAGE: &str = "\0package ";

const WRAPPERS: [&str; 12] = [
    "--",
    "bunx",
    "command",
    "cross-env",
    "dlx",
    "dotenv",
    "env",
    "exec",
    "npx",
    "pnpx",
    "sudo",
    "time",
];

const RUN_SCRIPTS: [&str; 11] = [
    "bun",
    "concurrently",
    "node",
    "npm",
    "npm-run-all",
    "npm-run-all2",
    "pnpm",
    "run-p",
    "run-s",
    "wireit",
    "yarn",
];

const RUN_THE_WORKSPACE: [&str; 6] = ["lage", "lerna", "moon", "nx", "rush", "turbo"];

const LISTS_OF_COMMANDS: [(&str, &[&str]); 2] = [
    ("make", &["GNUmakefile", "makefile", "Makefile"]),
    ("just", &["justfile", "Justfile", ".justfile"]),
];

const LONGEST_CHAIN: usize = 64;

fn of_every_package(program: &str, word: &str) -> bool {
    match program {
        "cargo" => matches!(word, "--workspace" | "--all"),
        "pnpm" => matches!(word, "-r" | "-w" | "--recursive" | "--workspace-root"),
        "npm" => matches!(word, "-ws" | "--workspaces"),
        "yarn" => word == "workspaces",
        _ => false,
    }
}

fn of_a_package(program: &str, word: &str) -> bool {
    match program {
        "cargo" => matches!(word, "-p" | "--package"),
        "pnpm" => matches!(word, "-F" | "--filter"),
        "npm" => matches!(word, "-w" | "--workspace"),
        "yarn" => word == "workspace",
        "bun" => word == "--filter",
        _ => false,
    }
}

fn is_up(path: &str) -> bool {
    let path = path.strip_suffix("/...").unwrap_or(path);
    let path = path.strip_prefix("./").unwrap_or(path);
    let path = path.trim_end_matches('/');
    !path.is_empty() && path.split('/').all(|part| part == "..")
}

fn words(text: &str) -> Vec<&str> {
    let is_a_quote = |sign| matches!(sign, '"' | '\'' | '`');
    let words = text.split_whitespace();
    let words = words.map(|word| word.trim_matches(is_a_quote));
    words.filter(|word| !word.is_empty()).collect()
}

fn add_command(text: &str, found: &mut BTreeSet<String>) {
    let words = words(text);
    for (at, word) in words.iter().enumerate() {
        let (name, value) = word.split_once('=').unwrap_or(("", word));
        let before = at.checked_sub(1).and_then(|at| words.get(at));
        let is_written = writes_to(name) || before.is_some_and(|before| writes_to(before));
        if is_up(value) && !is_written {
            let path = value.strip_suffix("/...").unwrap_or(value);
            let path = path.strip_prefix("./").unwrap_or(path);
            _ = found.insert(path.trim_end_matches('/').to_owned());
        }
    }
    let is_set_before = |word: &&&str| word.contains('=') || WRAPPERS.contains(*word);
    let skipped = words.iter().take_while(is_set_before).count();
    let Some((program, rest)) = words.get(skipped..).and_then(<[&str]>::split_first) else {
        return;
    };
    let program = program.rsplit('/').next().unwrap_or(program);
    let runs_all = RUN_THE_WORKSPACE.contains(&program)
        || rest.iter().any(|word| {
            of_every_package(program, word)
                || RUN_SCRIPTS.contains(&program) && RUN_THE_WORKSPACE.contains(word)
        });
    if runs_all {
        _ = found.insert(WHOLE.to_owned());
    }
    for (at, word) in rest.iter().enumerate() {
        let (name, value) = word
            .split_once('=')
            .map_or((*word, None), |(name, value)| (name, Some(value)));
        if of_a_package(program, name)
            && let Some(wanted) = value.or_else(|| rest.get(at + 1).copied())
        {
            _ = found.insert(format!("{PACKAGE}{wanted}"));
        }
    }
}

fn scripts_of(dir: &Path) -> Vec<(String, String)> {
    let json = super::read(&dir.join("package.json"));
    let json = json.and_then(|text| crate::lenient_json::parse(&text));
    let scripts = json
        .as_ref()
        .and_then(|json| json.get("scripts")?.as_object());
    let scripts = scripts.into_iter().flatten();
    scripts
        .filter_map(|(name, text)| Some((name.clone(), text.as_str()?.to_owned())))
        .collect()
}

fn names_the_script(word: &str, name: &str) -> bool {
    let word = word.strip_prefix("npm:").unwrap_or(word);
    if let Some(start) = word.strip_suffix('*') {
        return !start.is_empty() && name.starts_with(start);
    }
    let bare = ["pre", "post"]
        .iter()
        .find_map(|start| name.strip_prefix(start));
    word == name || bare == Some(word)
}

pub(crate) fn of_a_task(dir: &Path, command: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut scripts = None;
    let mut seen = BTreeSet::new();
    let mut left = vec![command.to_owned()];
    while let Some(text) = left.pop() {
        if seen.len() > LONGEST_CHAIN || !seen.insert(text.clone()) {
            continue;
        }
        if text.contains("rev-parse --show-toplevel") {
            _ = found.insert(WHOLE.to_owned());
        }
        found.extend(ways::of_a_command(&text));
        for command in text.split(['&', '|', ';', '\n', '(', ')', '{', '}']) {
            add_command(command, &mut found);
            let words = words(command);
            let runs = |program: &str| {
                let mut names = words.iter().filter_map(|word| word.rsplit('/').next());
                names.any(|name| name == program)
            };
            if RUN_SCRIPTS.iter().any(|program| runs(program)) {
                let scripts = scripts.get_or_insert_with(|| scripts_of(dir));
                let named = scripts
                    .iter()
                    .filter(|(name, _)| words.iter().any(|word| names_the_script(word, name)));
                left.extend(named.map(|(_, text)| text.clone()));
            }
            for (program, files) in LISTS_OF_COMMANDS {
                if runs(program) {
                    left.extend(files.iter().find_map(|name| super::read(&dir.join(name))));
                }
            }
            let of_a_shell = words.iter().filter(|word| {
                let end = Path::new(word).extension();
                end.is_some_and(|end| end == "sh" || end == "bash") && !word.contains("..")
            });
            left.extend(of_a_shell.filter_map(|word| super::read(&dir.join(word))));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::of_a_task;

    fn found(files: &[(&str, &str)], command: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        of_a_task(dir.path(), command).into_iter().collect()
    }

    #[test]
    fn a_command_that_reaches_beyond_its_package_is_found() {
        let scripts = r#"{"scripts": {
            "build": "npm run build:js && tsc -p ../..",
            "build:js": "cd ../../.. && node build.js",
            "pretest": "turbo run build",
            "test": "vitest run",
            "lint": "eslint ."
        }}"#;
        let files = [
            ("package.json", scripts),
            ("Makefile", "all:\n\tcd .. && ./run\n"),
            ("go.sh", "cd \"$(git rev-parse --show-toplevel)\"\n"),
        ];
        for (command, wanted) in [
            ("tsc --noEmit -p ../..", &["../.."][..]),
            ("vitest run --root=../../", &["../.."]),
            ("go vet ../...", &[".."]),
            ("cp a ../..b && tsc --outDir ..", &[]),
            ("npm run lint", &[]),
            ("pnpm build", &["../..", "../../.."]),
            ("yarn run test", &["\0whole"]),
            ("npm-run-all 'build:*'", &["../../.."]),
            ("cargo test --workspace", &["\0whole"]),
            ("cargo test -p other", &["\0package other"]),
            (
                "pnpm --filter=web build",
                &["\0package web", "../..", "../../.."],
            ),
            ("npx nx run a:build", &["\0whole"]),
            ("make all", &[".."]),
            ("bash ./go.sh", &["\0whole"]),
            ("FOO=1 node a.js", &[]),
        ] {
            assert_eq!(found(&files, command), wanted, "{command}");
        }
    }
}
