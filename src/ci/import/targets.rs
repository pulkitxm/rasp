use std::collections::{BTreeMap, BTreeSet};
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

struct Chosen<'a> {
    target: &'a Target,
    after: Vec<&'a str>,
}

fn only_reads(target: &Target) -> bool {
    const READ: &[&str] = &[
        "lint",
        "linter",
        "typecheck",
        "types",
        "tsc",
        "vet",
        "clippy",
        "fmtcheck",
        "fmt",
        "format",
        "style",
        "prettier",
    ];
    let words = words(&target.name);
    words
        .first()
        .is_some_and(|word| READ.contains(&word.as_str()))
        && !words.iter().any(|word| CHANGES.contains(&word.as_str()))
}

fn chosen(targets: &[Target]) -> Vec<Chosen<'_>> {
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
    let mut found: Vec<(&Target, Option<&str>)> = Vec::new();
    let mut covered = BTreeSet::new();
    let mut queue: Vec<(&Target, Option<&str>)> = start
        .into_iter()
        .rev()
        .map(|target| (target, None))
        .collect();
    let mut seen = BTreeSet::new();
    while let Some((target, within)) = queue.pop() {
        if !seen.insert(target.name.clone()) {
            continue;
        }
        let parts: Option<Vec<&Target>> = (target.body.is_empty() && !target.deps.is_empty())
            .then(|| target.deps.iter().map(|dep| find(dep)).collect())
            .flatten();
        if let Some(parts) = parts.filter(|_| is_aggregate(&target.name)) {
            let within = within.or(Some(&target.name));
            queue.extend(parts.into_iter().rev().map(|part| (part, within)));
        } else {
            covered.extend(target.deps.iter().cloned());
            found.push((target, within));
        }
    }
    found.retain(|(target, _)| !covered.contains(&target.name));
    let after = |at: usize, within: Option<&str>| {
        found
            .iter()
            .take(at)
            .filter(|(other, list)| within.is_some() && *list == within && !only_reads(other))
            .map(|(other, _)| other.name.as_str())
            .collect()
    };
    found
        .iter()
        .enumerate()
        .map(|(at, (target, within))| Chosen {
            target,
            after: after(at, *within),
        })
        .collect()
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
    for Chosen { target, after } in chosen(targets) {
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
            needs: after
                .iter()
                .map(|name| format!("{}#{name}", runner.file))
                .collect(),
            ..Job::default()
        });
    }
    if found.jobs.is_empty() && found.left_out.is_empty() {
        found.files.clear();
    }
    found
}

fn risk(project: &Project, target: &Target, targets: &[Target], tool: &str) -> Option<String> {
    let project = project.deeper();
    let mut queue = vec![target];
    while let Some(next) = queue.pop() {
        if !project.first_visit(&format!("{tool}:{}", next.name)) {
            continue;
        }
        let body = next.body.join("\n");
        if tool == "make"
            && let Some(name) = shell::commands(&body)
                .iter()
                .filter_map(|command| command.words.first())
                .find(|word| word.starts_with('$') && word.len() > 1)
        {
            return Some(format!("runs {name}, which the makefile does not set"));
        }
        if let Some(why) = risk::risk_in(&body, &project) {
            return Some(why);
        }
        let hooks = [format!("pre{}", next.name), format!("post{}", next.name)];
        queue.extend(targets.iter().filter(|other| {
            next.deps.contains(&other.name) || tool == "npm" && hooks.contains(&other.name)
        }));
    }
    None
}

const MAKEFILES: &[&str] = &["GNUmakefile", "makefile", "Makefile"];
const JUSTFILES: &[&str] = &["justfile", "Justfile", ".justfile"];
const TASKFILES: &[&str] = &[
    "Taskfile.yml",
    "taskfile.yml",
    "Taskfile.yaml",
    "taskfile.yaml",
    "Taskfile.dist.yml",
    "taskfile.dist.yml",
    "Taskfile.dist.yaml",
    "taskfile.dist.yaml",
];

pub(super) fn risk_of_call(tool: &str, words: &[String], project: &Project) -> Option<String> {
    const FOLDER: &[&str] = &["-C", "--directory", "-d", "--dir", "--working-directory"];
    const FILE: &[&str] = &[
        "-f",
        "--file",
        "--makefile",
        "--justfile",
        "-t",
        "--taskfile",
    ];
    let tool = if tool == "gmake" { "make" } else { tool };
    let mut project = project.deeper();
    let mut file = None;
    let mut wanted: Vec<&str> = Vec::new();
    let mut given = words.iter().map(String::as_str);
    while let Some(word) = given.next() {
        let (flag, value) = word
            .split_once('=')
            .map_or((word, None), |(flag, value)| (flag, Some(value)));
        if FOLDER.contains(&flag) && !(tool == "make" && flag == "-d") {
            project.enter(value.or_else(|| given.next()).unwrap_or_default());
        } else if FILE.contains(&flag) && !(tool == "make" && flag == "-t") {
            file = value.or_else(|| given.next());
        } else if !word.starts_with('-')
            && !word.contains('=')
            && !word.starts_with(char::is_numeric)
        {
            wanted.push(word);
        }
    }
    let names = match tool {
        "make" => MAKEFILES,
        "just" => JUSTFILES,
        _ => TASKFILES,
    };
    let text = file.map_or_else(
        || names.iter().find_map(|name| project.script(name)),
        |file| project.script(file),
    );
    let targets = match (tool, text) {
        ("make", Some(text)) => make_targets(&with_includes(&project, &text, 0)),
        ("just", Some(text)) => just_targets(&text),
        (_, Some(text)) => task_targets(&yaml::parse(&text, "Taskfile").ok()?),
        (_, None) => Vec::new(),
    };
    if wanted.is_empty() {
        let first = targets
            .iter()
            .find(|target| target.name == "default")
            .filter(|_| tool != "make")
            .or_else(|| targets.first());
        wanted.extend(first.map(|target| target.name.as_str()));
    }
    let why = wanted.iter().find_map(|name| {
        let target = targets.iter().find(|target| target.name == *name);
        target.map_or_else(
            || {
                (matches!(*name, "install" | "uninstall") && tool == "make")
                    .then(|| "installs into the system".to_owned())
            },
            |target| risk(&project, target, &targets, tool),
        )
    })?;
    Some(format!("runs {why}"))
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
    let Some((file, text)) = first_file(root, MAKEFILES)? else {
        return Ok(Found::default());
    };
    let targets = make_targets(&with_includes(&Project::at(root, None), &text, 0));
    Ok(jobs(
        &targets,
        &Runner {
            file,
            command: &|name| format!("make {}", quote_word(name)),
            why: &|target| risk(&Project::at(root, None), target, &targets, "make"),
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

fn with_includes(project: &Project, text: &str, depth: usize) -> String {
    let mut all = text.to_owned();
    for line in text.lines().filter(|_| depth < 5) {
        let mut words = line.split_whitespace();
        if matches!(words.next(), Some("include" | "-include" | "sinclude")) {
            for file in words {
                if let Some(text) = project.script(file) {
                    all.push('\n');
                    all.push_str(&with_includes(project, &text, depth + 1));
                }
            }
        }
    }
    all
}

type Variables = BTreeMap<String, String>;

fn is_variable(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn assignment(line: &str) -> Option<(String, bool, bool, String)> {
    let line = ["export ", "override ", "private "]
        .iter()
        .fold(line.trim(), |line, word| {
            line.strip_prefix(word).unwrap_or(line).trim_start()
        });
    let (name, value) = line.split_once('=')?;
    let (adds, is_default) = (name.ends_with('+'), name.ends_with('?'));
    let name = name.trim_end_matches([':', '+', '?', '!']).trim();
    is_variable(name).then(|| (name.to_owned(), adds, is_default, value.trim().to_owned()))
}

fn make_variables(text: &str) -> Variables {
    let mut found: Variables = [
        ("RM", "rm -f"),
        ("MAKE", "make"),
        ("CC", "cc"),
        ("CXX", "c++"),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    for line in text.lines().filter(|line| !line.starts_with('\t')) {
        let line = line.split(" #").next().unwrap_or_default();
        let Some((name, adds, is_default, value)) = assignment(line) else {
            continue;
        };
        if adds {
            let known = found.entry(name).or_default();
            known.push(' ');
            known.push_str(&value);
        } else if !is_default || !found.contains_key(&name) {
            drop(found.insert(name, value));
        }
    }
    found
}

fn balanced(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, close: char) -> String {
    let open = if close == ')' { '(' } else { '{' };
    let mut inner = String::new();
    let mut depth = 0_usize;
    for c in chars.by_ref() {
        if c == close {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else if c == open {
            depth += 1;
        }
        inner.push(c);
    }
    inner
}

const MOST_TEXT: usize = 100_000;

const MOST_EXPANSIONS: usize = 20_000;

fn expand(text: &str, variables: &Variables) -> String {
    let mut left = MOST_EXPANSIONS;
    let filled = expand_within(text, variables, 0, &mut left);
    if left == 0 { "$_".to_owned() } else { filled }
}

fn expand_within(text: &str, variables: &Variables, depth: usize, left: &mut usize) -> String {
    let mut filled = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if filled.len() > MOST_TEXT {
            *left = 0;
        }
        if *left == 0 {
            break;
        }
        if c != '$' {
            filled.push(c);
            continue;
        }
        *left -= 1;
        let name = match chars.next() {
            Some('$') | None => {
                filled.push('$');
                continue;
            }
            Some('(') => balanced(&mut chars, ')'),
            Some('{') => balanced(&mut chars, '}'),
            Some(c) => c.to_string(),
        };
        if depth > 10 {
            filled.push('$');
        } else if let Some(value) = variables.get(&name) {
            filled.push_str(&expand_within(value, variables, depth + 1, left));
        } else if let Some((function, arguments)) = name
            .split_once(char::is_whitespace)
            .filter(|(function, _)| is_variable(function))
        {
            let arguments = expand_within(arguments, variables, depth + 1, left);
            match function {
                "shell" => {
                    filled.push_str("$(");
                    filled.push_str(&arguments);
                    filled.push(')');
                }
                "if" | "foreach" | "call" | "or" | "and" | "eval" => {
                    filled.push_str(&arguments.replace(',', " ; "));
                }
                _ => filled.push_str("$_"),
            }
        } else if chars.peek().is_none_or(|c| !c.is_ascii_alphanumeric()) || !is_variable(&name) {
            filled.push('$');
            filled.push_str(if is_variable(&name) { &name } else { "_" });
        }
    }
    filled
}

fn recipe(line: &str, target: &Target, variables: &Variables) -> String {
    let mut variables = variables.clone();
    let deps = target.deps.join(" ");
    let first = target.deps.first().cloned().unwrap_or_default();
    for (name, value) in [
        ("@", target.name.clone()),
        ("<", first),
        ("^", deps.clone()),
        ("?", deps),
    ] {
        drop(variables.insert(name.to_owned(), value));
    }
    expand(line, &variables)
        .lines()
        .map(|line| line.trim_start_matches(['@', '-', '+', ' ', '\t']))
        .collect::<Vec<_>>()
        .join("\n")
}

fn make_targets(text: &str) -> Vec<Target> {
    let text = text.replace("\\\n", " ");
    let variables = make_variables(&text);
    let mut targets: Vec<Target> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut defines = false;
    for line in text.lines() {
        if let Some(line) = line.strip_prefix('\t') {
            for index in &open {
                if let Some(target) = targets.get_mut(*index) {
                    let line = if line.contains('$') {
                        recipe(line, target, &variables)
                    } else {
                        line.trim_start_matches(['@', '-', '+', ' ']).to_owned()
                    };
                    target.body.push(line);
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
        let is_condition = ["if", "else", "endif"]
            .iter()
            .any(|word| line.starts_with(word));
        if is_condition && !line.contains(':') || assignment(line).is_some() {
            continue;
        }
        let line = &expand(line, &variables);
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
                    .extend(inline.map(|body| body.trim_start_matches([' ', '@', '-']).to_owned()));
            }
            open.push(index);
        }
    }
    targets
}

pub(super) fn just(root: &Path) -> Result<Found> {
    let Some((file, text)) = first_file(root, JUSTFILES)? else {
        return Ok(Found::default());
    };
    let targets = just_targets(&text);
    Ok(jobs(
        &targets,
        &Runner {
            file,
            command: &|name| format!("just {}", quote_word(name)),
            why: &|target| risk(&Project::at(root, None), target, &targets, "just"),
        },
    ))
}

fn in_braces(text: &str, variables: &Variables) -> String {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, left) = after.split_once("}}").unwrap_or((after, ""));
        filled.push_str(before);
        let name = name.trim().trim_start_matches('.');
        if let Some(value) = variables.get(name) {
            filled.push_str(value);
        } else {
            filled.push('$');
            filled.push_str(if is_variable(name) { name } else { "_" });
        }
        rest = left;
    }
    filled + rest
}

fn just_targets(text: &str) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    let mut in_recipe = false;
    let text = text.replace("\\\n", " ");
    let variables: Variables = text
        .lines()
        .filter_map(|line| line.split_once(":="))
        .map(|(name, value)| {
            let name = name.trim().trim_start_matches("export ").trim().to_owned();
            (name, value.trim().trim_matches(['"', '\'']).to_owned())
        })
        .collect();
    for line in text.lines() {
        if line.starts_with([' ', '\t']) {
            if in_recipe && let Some(target) = targets.last_mut() {
                let line = in_braces(line.trim(), &variables);
                target
                    .body
                    .push(line.trim_start_matches(['@', '-']).to_owned());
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
    let Some((file, text)) = first_file(root, TASKFILES)? else {
        return Ok(Found::default());
    };
    let parsed = yaml::parse(&text, &file)?;
    let targets = task_targets(&parsed);
    Ok(jobs(
        &targets,
        &Runner {
            file,
            command: &|name| format!("task {}", quote_word(name)),
            why: &|target| risk(&Project::at(root, None), target, &targets, "task"),
        },
    ))
}

fn task_variables(owner: &serde_yaml_ng::Value) -> Variables {
    yaml::entries(owner.get("vars"))
        .into_iter()
        .filter_map(|(name, value)| Some((name, yaml::scalar(value)?)))
        .collect()
}

fn task_targets(file: &serde_yaml_ng::Value) -> Vec<Target> {
    let shared = task_variables(file);
    yaml::entries(file.get("tasks"))
        .into_iter()
        .map(|(name, task)| {
            let mut variables = shared.clone();
            variables.extend(task_variables(task));
            let mut target = task_target(name, task);
            for line in &mut target.body {
                *line = in_braces(line, &variables);
            }
            target
        })
        .collect()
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
            target.body.push(run);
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
    let mut targets: Vec<Target> = package
        .get("scripts")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, run)| Some((name.clone(), run.as_str()?)))
        .filter(|(_, run)| !run.contains("no test specified"))
        .map(|(name, run)| script_target(name, run))
        .collect();
    let scripts = package.get("scripts");
    let has_hook = |name: &str| {
        let has = |hook: String| scripts.is_some_and(|scripts| scripts.get(hook).is_some());
        has(format!("pre{name}")) || has(format!("post{name}"))
    };
    for target in targets.iter_mut().filter(|target| has_hook(&target.name)) {
        if target.body.is_empty() {
            target.body = std::mem::take(&mut target.deps)
                .iter()
                .map(|name| format!("npm run {name}"))
                .collect();
        }
    }
    let mut found = jobs(
        &targets,
        &Runner {
            file: "package.json".to_owned(),
            command: &|name| format!("{manager} run {}", quote_word(name)),
            why: &|target| risk(&Project::at(root, None), target, &targets, "npm"),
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
        let names: Vec<&str> = chosen(&targets)
            .iter()
            .map(|t| t.target.name.as_str())
            .collect();
        assert_eq!(names, ["lint", "test"], "make");
    }

    #[test]
    fn recipes_that_need_arguments_are_not_checks() {
        let targets = just_targets(
            "set shell := [\"bash\", \"-c\"]\nname := \"shop\"\n\n# run the tests\ntest filter=\"\":\n    cargo test {{filter}}\n\ntest-one name:\n    cargo test {{name}}\n\nfmt-check:\n    cargo fmt --check\nfmt:\n    cargo fmt\n",
        );
        let names: Vec<&str> = chosen(&targets)
            .iter()
            .map(|t| t.target.name.as_str())
            .collect();
        assert_eq!(names, ["test", "fmt-check"], "just");
    }
}
