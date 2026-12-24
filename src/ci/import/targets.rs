use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context as _, Result};

use super::risk::{self, Project};
use super::script::Step;
use super::shell;
use super::{Found, Job, commands, slug, yaml};
use crate::hooks::run::quote;

#[derive(Debug, Default)]
struct Target {
    name: String,
    deps: Vec<String>,
    body: Vec<String>,
    needs_arguments: bool,
}

const CHECKS: &[&str] = &[
    "ci",
    "check",
    "checks",
    "lint",
    "linter",
    "test",
    "tests",
    "typecheck",
    "tsc",
    "types",
    "vet",
    "verify",
    "validate",
    "clippy",
    "fmtcheck",
    "build",
    "compile",
];

const QUALIFIERS: &[&str] = &["check", "verify", "lint", "test", "diff", "ci"];

const CHANGES: &[&str] = &[
    "fix", "write", "watch", "update", "dev", "serve", "start", "publish", "deploy", "release",
    "clean", "install", "push", "e2e", "bench", "docker", "image", "debug", "ui", "open",
];

fn words(name: &str) -> Vec<String> {
    name.to_ascii_lowercase()
        .split([':', '-', '_', '.', '/'])
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_check(name: &str) -> bool {
    let words = words(name);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let is_named = words
        .first()
        .is_some_and(|word| CHECKS.contains(&word.as_str()));
    let is_format_check = words
        .iter()
        .any(|word| matches!(word.as_str(), "fmt" | "format" | "style" | "prettier"))
        && has(QUALIFIERS);
    (is_named || is_format_check) && !has(CHANGES)
}

fn is_aggregate(name: &str) -> bool {
    matches!(
        name,
        "ci" | "check" | "checks" | "verify" | "validate" | "test"
    )
}

fn chosen(targets: &[Target]) -> Vec<&Target> {
    let find = |name: &str| targets.iter().find(|target| target.name == name);
    let start: Vec<&Target> = find("ci").map_or_else(
        || {
            targets
                .iter()
                .filter(|target| is_check(&target.name) && !target.needs_arguments)
                .collect()
        },
        |ci| vec![ci],
    );
    let mut found: Vec<&Target> = Vec::new();
    let mut covered = BTreeSet::new();
    let mut queue: Vec<&Target> = start;
    queue.reverse();
    let mut seen = BTreeSet::new();
    while let Some(target) = queue.pop() {
        if !seen.insert(target.name.clone()) {
            continue;
        }
        let parts: Option<Vec<&Target>> = (target.body.is_empty() && !target.deps.is_empty())
            .then(|| target.deps.iter().map(|dep| find(dep)).collect())
            .flatten();
        if let Some(parts) = parts.filter(|_| is_aggregate(&target.name)) {
            queue.extend(parts.into_iter().rev());
        } else {
            covered.extend(target.deps.iter().cloned());
            found.push(target);
        }
    }
    found.retain(|target| !covered.contains(&target.name));
    found
}

struct Runner<'a> {
    file: String,
    command: &'a dyn Fn(&str) -> String,
    why: &'a dyn Fn(&Target) -> Option<String>,
}

fn is_uncached(target: &Target) -> bool {
    words(&target.name).iter().any(|word| {
        matches!(
            word.as_str(),
            "build" | "compile" | "generate" | "gen" | "docs"
        )
    })
}

fn jobs(targets: &[Target], runner: &Runner<'_>) -> Found {
    let mut found = Found {
        files: vec![runner.file.clone()],
        ..Found::default()
    };
    for target in chosen(targets) {
        if let Some(why) = (runner.why)(target) {
            found.leave_out(&target.name, "", why);
            continue;
        }
        let uses = |name: &String| target.deps.contains(name);
        let writes = targets
            .iter()
            .any(|other| uses(&other.name) && is_uncached(other));
        found.jobs.push(Job {
            source: format!("{}#{}", runner.file, target.name),
            name: slug(&target.name),
            steps: vec![Step::plain((runner.command)(&target.name))],
            uncached: is_uncached(target) || writes,
            ..Job::default()
        });
    }
    if found.jobs.is_empty() && found.left_out.is_empty() {
        found.files.clear();
    }
    found
}

fn called(body: &str, runners: &[&str]) -> Vec<String> {
    shell::commands(body)
        .into_iter()
        .filter(|command| {
            command
                .words
                .first()
                .is_some_and(|word| runners.contains(&shell::program(word)))
        })
        .flat_map(|command| command.words.into_iter().skip(1))
        .filter(|word| !word.starts_with('-') && word != "run")
        .collect()
}

fn risk(root: &Path, target: &Target, targets: &[Target], runners: &[&str]) -> Option<String> {
    let mut queue = vec![target];
    let mut seen = BTreeSet::new();
    while let Some(next) = queue.pop() {
        if !seen.insert(next.name.clone()) {
            continue;
        }
        let body = next.body.join("\n");
        if let Some(why) = risk::risk_in(&body, &Project::at(root, None)) {
            return Some(why);
        }
        let calls = called(&body, runners);
        let hooks = [format!("pre{}", next.name), format!("post{}", next.name)];
        queue.extend(targets.iter().filter(|other| {
            next.deps.contains(&other.name)
                || calls.contains(&other.name)
                || (runners.contains(&"npm") && hooks.contains(&other.name))
        }));
    }
    None
}

fn first_file(root: &Path, names: &[&str]) -> Result<Option<(String, String)>> {
    let listed: BTreeSet<String> = std::fs::read_dir(root).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    });
    for name in names.iter().filter(|name| listed.contains(**name)) {
        if let Some(text) = yaml::read(root, name)? {
            return Ok(Some(((*name).to_owned(), text)));
        }
    }
    Ok(None)
}

pub(super) fn make(root: &Path) -> Result<Found> {
    let Some((file, text)) = first_file(root, &["GNUmakefile", "makefile", "Makefile"])? else {
        return Ok(Found::default());
    };
    let targets = make_targets(&text);
    Ok(jobs(
        &targets,
        &Runner {
            file,
            command: &|name| format!("make {}", quote_word(name)),
            why: &|target| risk(root, target, &targets, &["make", "gmake"]),
        },
    ))
}

fn quote_word(name: &str) -> String {
    let is_plain = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.:/".contains(c));
    if is_plain {
        name.to_owned()
    } else {
        quote(name)
    }
}

fn make_targets(text: &str) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut defines = false;
    for line in text.replace("\\\n", " ").lines() {
        if let Some(recipe) = line.strip_prefix('\t') {
            for index in &open {
                if let Some(target) = targets.get_mut(*index) {
                    let recipe = recipe.trim_start_matches(['@', '-', '+', ' ']);
                    let mut recipe = recipe.replace("$(MAKE)", "make").replace("${MAKE}", "make");
                    for name in ["HOME", "CURDIR", "TMPDIR"] {
                        recipe = recipe.replace(&format!("$({name})"), &format!("${name}"));
                    }
                    target.body.push(recipe.replace("$$", "$"));
                }
            }
            continue;
        }
        let line = line.split(" #").next().unwrap_or_default().trim_end();
        if line.starts_with("define ") {
            defines = true;
        }
        if line.trim() == "endef" {
            defines = false;
        }
        if defines || line.trim().is_empty() || line.starts_with([' ', '#', '.']) {
            continue;
        }
        open.clear();
        let Some((names, rest)) = line.split_once(':') else {
            continue;
        };
        let rest = rest.trim_start_matches(':');
        if rest.starts_with('=') || names.contains(['=', '$', '%', '(']) || rest.contains('=') {
            continue;
        }
        let (deps, inline) = rest
            .split_once(';')
            .map_or((rest, None), |(deps, body)| (deps, Some(body)));
        let deps: Vec<String> = deps
            .split('|')
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        for name in names.split_whitespace() {
            let index = targets
                .iter()
                .position(|target| target.name == name)
                .unwrap_or_else(|| {
                    targets.push(Target {
                        name: name.to_owned(),
                        ..Target::default()
                    });
                    targets.len() - 1
                });
            if let Some(target) = targets.get_mut(index) {
                target.deps.extend(deps.iter().cloned());
                target
                    .body
                    .extend(inline.map(|body| body.trim().to_owned()));
            }
            open.push(index);
        }
    }
    targets
}

pub(super) fn just(root: &Path) -> Result<Found> {
    let Some((file, text)) = first_file(root, &["justfile", "Justfile", ".justfile"])? else {
        return Ok(Found::default());
    };
    let targets = just_targets(&text);
    Ok(jobs(
        &targets,
        &Runner {
            file,
            command: &|name| format!("just {}", quote_word(name)),
            why: &|target| risk(root, target, &targets, &["just"]),
        },
    ))
}

fn just_targets(text: &str) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    let mut in_recipe = false;
    for line in text.replace("\\\n", " ").lines() {
        if line.starts_with([' ', '\t']) {
            if in_recipe && let Some(target) = targets.last_mut() {
                target
                    .body
                    .push(line.trim().trim_start_matches(['@', '-']).to_owned());
            }
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        in_recipe = false;
        if line.starts_with(['#', '[']) {
            continue;
        }
        let Some((head, rest)) = line.split_once(':') else {
            continue;
        };
        if rest.starts_with('=') {
            continue;
        }
        let mut words = head.trim_start_matches('@').split_whitespace();
        let Some(name) = words.next() else { continue };
        if matches!(name, "set" | "alias" | "import" | "mod" | "export")
            && words.clone().next().is_some()
        {
            continue;
        }
        let needs_arguments = words.any(|word| !word.contains('=') && !word.starts_with('*'));
        let deps = rest
            .split(" #")
            .next()
            .unwrap_or_default()
            .replace("&&", " ")
            .replace(['(', ')'], " ")
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        targets.push(Target {
            name: name.to_owned(),
            deps,
            needs_arguments,
            ..Target::default()
        });
        in_recipe = true;
    }
    targets.retain(|target| !target.name.starts_with('_') || !target.body.is_empty());
    targets
}

pub(super) fn taskfile(root: &Path) -> Result<Found> {
    let names = [
        "Taskfile.yml",
        "taskfile.yml",
        "Taskfile.yaml",
        "taskfile.yaml",
        "Taskfile.dist.yml",
        "taskfile.dist.yml",
        "Taskfile.dist.yaml",
        "taskfile.dist.yaml",
    ];
    let Some((file, text)) = first_file(root, &names)? else {
        return Ok(Found::default());
    };
    let parsed = yaml::parse(&text, &file)?;
    let targets: Vec<Target> = yaml::entries(parsed.get("tasks"))
        .into_iter()
        .map(|(name, task)| task_target(name, task))
        .collect();
    Ok(jobs(
        &targets,
        &Runner {
            file,
            command: &|name| format!("task {}", quote_word(name)),
            why: &|target| risk(root, target, &targets, &["task"]),
        },
    ))
}

fn task_target(name: String, task: &serde_yaml_ng::Value) -> Target {
    let mut target = Target {
        name,
        needs_arguments: task.get("requires").is_some()
            || yaml::text(task, "internal").as_deref() == Some("true"),
        ..Target::default()
    };
    let deps = task.get("deps").and_then(serde_yaml_ng::Value::as_sequence);
    for dep in deps.into_iter().flatten() {
        target
            .deps
            .extend(yaml::scalar(dep).or_else(|| yaml::text(dep, "task")));
    }
    let listed = task.get("cmds").or_else(|| task.get("cmd")).unwrap_or(task);
    let commands = match listed {
        serde_yaml_ng::Value::Sequence(items) => items.iter().collect(),
        other => vec![other],
    };
    let mut only_calls = Vec::new();
    for command in commands {
        if let Some(run) = yaml::scalar(command).or_else(|| yaml::text(command, "cmd")) {
            target.body.push(run.replace("{{.HOME}}", "$HOME"));
        } else if let Some(call) = yaml::text(command, "task") {
            only_calls.push(call);
        } else if let Some(last) = command.get("defer") {
            if let Some(run) = yaml::scalar(last) {
                target.body.push(run);
            }
            only_calls.extend(yaml::text(last, "task"));
        }
    }
    target.deps.extend(only_calls);
    target.body.retain(|line| !line.trim().is_empty());
    target
}

fn package_manager(root: &Path, package: &serde_json::Value) -> &'static str {
    let named = package
        .get("packageManager")
        .and_then(serde_json::Value::as_str)
        .and_then(|name| name.split('@').next());
    match named {
        Some("pnpm") => return "pnpm",
        Some("yarn") => return "yarn",
        Some("bun") => return "bun",
        Some("npm") => return "npm",
        _ => {}
    }
    [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ]
    .into_iter()
    .find(|(lock, _)| root.join(lock).exists())
    .map_or("npm", |(_, name)| name)
}

pub(super) fn npm(root: &Path) -> Result<Found> {
    let Some(text) = yaml::read(root, "package.json")? else {
        return Ok(Found::default());
    };
    let package: serde_json::Value = serde_json::from_str(&text)
        .context("package.json is not valid JSON; nothing was written")?;
    let manager = package_manager(root, &package);
    let targets: Vec<Target> = package
        .get("scripts")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, run)| Some((name.clone(), run.as_str()?)))
        .filter(|(_, run)| !run.contains("no test specified"))
        .map(|(name, run)| script_target(name, run))
        .collect();
    let mut found = jobs(
        &targets,
        &Runner {
            file: "package.json".to_owned(),
            command: &|name| format!("{manager} run {}", quote_word(name)),
            why: &|target| risk(root, target, &targets, &["npm", "pnpm", "yarn", "bun"]),
        },
    );
    let has_dependencies = ["dependencies", "devDependencies"].iter().any(|key| {
        package
            .get(key)
            .is_some_and(|value| value.as_object().is_some_and(|map| !map.is_empty()))
    });
    let lock = [
        "package-lock.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "bun.lock",
        "bun.lockb",
    ]
    .iter()
    .any(|lock| root.join(lock).exists());
    if has_dependencies && lock {
        let install = if manager == "npm" {
            "npm ci"
        } else {
            &format!("{manager} install --frozen-lockfile")
        };
        if let Some(install) = commands::install(install) {
            for job in &mut found.jobs {
                job.installs.push(install.clone());
            }
        }
    }
    Ok(found)
}

fn script_target(name: String, run: &str) -> Target {
    let calls: Option<Vec<String>> = run
        .split("&&")
        .map(|part| {
            let words: Vec<&str> = part.split_whitespace().collect();
            match words.as_slice() {
                ["npm" | "pnpm" | "yarn" | "bun", "run", script] | ["yarn" | "pnpm", script]
                    if !script.starts_with('-') && !script.contains('*') =>
                {
                    Some((*script).to_owned())
                }
                ["npm", "test"] => Some("test".to_owned()),
                _ => None,
            }
        })
        .collect();
    let (deps, body) = calls.map_or_else(
        || (Vec::new(), vec![run.to_owned()]),
        |calls| (calls, Vec::new()),
    );
    Target {
        name,
        deps,
        body,
        needs_arguments: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{chosen, just_targets, make_targets};

    #[test]
    fn a_ci_target_that_only_lists_others_is_split() {
        let targets = make_targets(
            "VERSION := 1\n.PHONY: ci lint\nci: lint test\nlint: deps\n\t@ruff check .\ntest:\n\tpytest\ndeps:\n\tpip install x\nfix:\n\truff check --fix\n",
        );
        let names: Vec<&str> = chosen(&targets).iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["lint", "test"], "make");
    }

    #[test]
    fn recipes_that_need_arguments_are_not_checks() {
        let targets = just_targets(
            "set shell := [\"bash\", \"-c\"]\nname := \"shop\"\n\n# run the tests\ntest filter=\"\":\n    cargo test {{filter}}\n\ntest-one name:\n    cargo test {{name}}\n\nfmt-check:\n    cargo fmt --check\nfmt:\n    cargo fmt\n",
        );
        let names: Vec<&str> = chosen(&targets).iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["test", "fmt-check"], "just");
    }
}
