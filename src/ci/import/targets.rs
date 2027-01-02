use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context as _, Result};

use super::risk::{self, Project, Root};
use super::script::Step;
use super::{Found, Job, commands, slug, yaml};
use crate::hooks::run::quote;

#[derive(Debug, Default)]
struct Target {
    name: String,
    deps: Vec<String>,
    body: Vec<String>,
    needs_arguments: bool,
    passes_arguments: bool,
}

impl Target {
    fn answers(&self, name: &str) -> bool {
        self.name.split_once('%').map_or_else(
            || self.name == name,
            |(before, after)| {
                name.len() >= before.len() + after.len()
                    && name.starts_with(before)
                    && name.ends_with(after)
            },
        )
    }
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
    "fix",
    "write",
    "watch",
    "update",
    "dev",
    "serve",
    "start",
    "publish",
    "deploy",
    "release",
    "clean",
    "install",
    "push",
    "e2e",
    "bench",
    "docker",
    "image",
    "debug",
    "ui",
    "open",
    "regen",
    "regenerate",
    "record",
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
    refused: Option<String>,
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

fn builds(target: &Target) -> bool {
    let words = words(&target.name);
    let first = words.first().map(String::as_str);
    matches!(first, Some("build" | "compile"))
}

fn chosen<'a>(targets: &'a [Target], why: &dyn Fn(&Target) -> Option<String>) -> Vec<Chosen<'a>> {
    let targets: Vec<&Target> = targets
        .iter()
        .filter(|target| !target.name.contains('%'))
        .collect();
    let find = |name: &str| {
        let mut all = targets.iter().copied();
        all.find(|target| target.name == name)
    };
    let start: Vec<&Target> = find("ci").map_or_else(
        || {
            targets
                .iter()
                .copied()
                .filter(|target| is_check(&target.name) && !target.needs_arguments)
                .collect()
        },
        |ci| vec![ci],
    );
    let mut found: Vec<(&Target, Option<&str>)> = Vec::new();
    let mut covered = BTreeSet::new();
    let mut refused = BTreeMap::new();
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
        if let Some(parts) =
            parts.filter(|_| is_aggregate(&target.name) && !target.passes_arguments)
        {
            let within = within.or(Some(&target.name));
            queue.extend(parts.into_iter().rev().map(|part| (part, within)));
        } else if let Some(why) = why(target) {
            drop(refused.insert(target.name.as_str(), why));
            let is_one =
                |part: &&Target| (is_check(&part.name) || builds(part)) && !part.needs_arguments;
            let parts = target.deps.iter().filter_map(|dep| find(dep));
            let within = within.or(Some(&target.name));
            queue.extend(parts.filter(is_one).rev().map(|part| (part, within)));
            found.push((target, within));
        } else {
            covered.extend(target.deps.iter().cloned());
            found.push((target, within));
        }
    }
    found.retain(|(target, _)| !covered.contains(&target.name));
    let after = |at: usize, target: &Target, within: Option<&str>| {
        let is_before = |(place, (other, list)): &(usize, &(&Target, Option<&str>))| {
            if within.is_some() && *list == within {
                *place < at && !only_reads(other)
            } else {
                list.is_none() && builds(other) && !builds(target) && !only_reads(target)
            }
        };
        found
            .iter()
            .enumerate()
            .filter(is_before)
            .map(|(_, (other, _))| other.name.as_str())
            .collect()
    };
    found
        .iter()
        .enumerate()
        .map(|(at, (target, within))| Chosen {
            target,
            after: after(at, target, *within),
            refused: refused.remove(target.name.as_str()),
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

fn missed<'a>(targets: &'a [Target], chosen: &[Chosen<'_>]) -> Vec<&'a str> {
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut open: Vec<&str> = chosen.iter().map(|one| one.target.name.as_str()).collect();
    while let Some(name) = open.pop() {
        if !reached.insert(name) {
            continue;
        }
        for target in targets.iter().filter(|target| target.name == name) {
            let body = target.body.iter().flat_map(|line| line.split_whitespace());
            open.extend(target.deps.iter().map(String::as_str).chain(body));
        }
    }
    let mut missed: Vec<&str> = targets
        .iter()
        .filter(|target| !reached.contains(target.name.as_str()) && !target.name.contains('%'))
        .filter(|target| {
            let mut deps = target.deps.iter().map(String::as_str);
            let is_split = target.body.is_empty() && !target.deps.is_empty();
            let is_covered = is_split && deps.all(|dep| reached.contains(dep));
            !(target.needs_arguments || is_covered)
        })
        .filter(|target| {
            let words = words(&target.name);
            let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
            has(CHECKS) && !has(CHANGES)
        })
        .map(|target| target.name.as_str())
        .collect();
    missed.dedup();
    missed
}

fn jobs(targets: &[Target], runner: &Runner<'_>) -> Found {
    let mut found = Found {
        files: vec![runner.file.clone()],
        ..Found::default()
    };
    let chosen = chosen(targets, runner.why);
    let missed = missed(targets, &chosen);
    if !missed.is_empty() && !chosen.is_empty() {
        found.note(format!(
            "{} has more that may be checks: {}; write a task for each one that you want",
            runner.file,
            missed.join(", ")
        ));
    }
    for Chosen {
        target,
        after,
        refused,
    } in chosen
    {
        if let Some(why) = refused {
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

const UNFOLLOWED: &str = "comes from a file rasp does not read";

struct Listed {
    targets: Vec<Target>,
    at_start: Vec<String>,
    is_partial: bool,
    goal: Option<String>,
}

fn risk_of_target(project: &Project, name: &str, listed: &Listed, tool: &str) -> Option<String> {
    let project = project.deeper();
    for command in &listed.at_start {
        if let Some(why) = risk::risk_in(command, &project) {
            return Some(why);
        }
    }
    let mut queue = vec![name.to_owned()];
    while let Some(next) = queue.pop() {
        if !project.first_visit(&format!("{tool}:{next}")) {
            continue;
        }
        let exact = listed.targets.iter().any(|target| target.name == next);
        let found: Vec<&Target> = listed
            .targets
            .iter()
            .filter(|target| {
                if exact {
                    target.name == next
                } else {
                    target.answers(&next)
                }
            })
            .collect();
        let must_exist = match tool {
            "just" | "task" => true,
            "make" => listed.is_partial && !project.has(&next),
            _ => false,
        };
        if found.is_empty() && must_exist {
            return Some(format!("`{next}` {UNFOLLOWED}"));
        }
        for target in found {
            if let Some(why) = risk_of_body(&project, target, tool) {
                return Some(why);
            }
            queue.extend(target.deps.iter().cloned());
        }
        if tool == "npm" {
            let hooks = [format!("pre{next}"), format!("post{next}")];
            queue.extend(
                hooks
                    .into_iter()
                    .filter(|hook| listed.targets.iter().any(|target| target.name == *hook)),
            );
        }
    }
    None
}

fn risk_of_body(project: &Project, target: &Target, tool: &str) -> Option<String> {
    let body = target.body.join("\n");
    if body.starts_with("#!") && tool == "just" {
        return risk::risk_of_text(&target.name, &body, project);
    }
    let body = if tool == "npm" {
        body
    } else {
        target
            .body
            .iter()
            .map(|line| format!("(\n{line}\n)"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    risk::risk_in(&body, project)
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

const CONFIGURED: [&str; 6] = [
    "configure",
    "../configure",
    "configure.ac",
    "configure.in",
    "Makefile.in",
    "Makefile.am",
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
    if wanted.iter().any(|name| name.contains('$')) {
        return Some("runs a target that is only known while it runs".to_owned());
    }
    let installs = |name: &&str| matches!(*name, "install" | "uninstall");
    if text.is_none() && tool == "make" && wanted.iter().any(installs) {
        return Some("runs what installs into the system".to_owned());
    }
    let Some(text) = text else {
        let is_made = ["CMakeLists.txt", "../CMakeLists.txt"]
            .into_iter()
            .chain(CONFIGURED)
            .any(|name| project.has(name));
        let is_check = wanted
            .iter()
            .all(|name| is_check(name) || matches!(*name, "all" | "clean" | "distcheck"));
        let configure = ["configure", "../configure"]
            .into_iter()
            .find(|name| tool == "make" && project.has(name));
        if let Some(why) = configure.and_then(|file| risk::risk_of_configure(file, &project)) {
            return Some(format!(
                "needs the Makefile of a configure script that {why}"
            ));
        }
        return (project.is_real() && !(tool == "make" && is_made && is_check))
            .then(|| "runs targets of a file rasp cannot follow".to_owned());
    };
    let listed = match tool {
        "make" => made(&project, &text),
        "just" => in_justfile(&text),
        _ => match yaml::parse(&text, "Taskfile") {
            Ok(parsed) => tasks(&parsed),
            Err(_) => return Some("runs targets of a file rasp cannot read".to_owned()),
        },
    };
    let targets = &listed.targets;
    if wanted.is_empty() {
        let first = targets
            .iter()
            .find(|target| target.name == "default")
            .filter(|_| tool != "make")
            .or_else(|| targets.iter().find(|target| !target.name.contains('%')))
            .map(|target| target.name.as_str());
        let goal = listed.goal.as_deref();
        wanted.extend(goal.map_or_else(|| Vec::from_iter(first), |goal| vec![goal]));
    }
    let why = wanted.iter().find_map(|name| {
        let is_known = targets.iter().any(|target| target.name == *name);
        if !is_known && tool == "make" && matches!(*name, "install" | "uninstall") {
            return Some("installs into the system".to_owned());
        }
        risk_of_target(&project, name, &listed, tool).filter(|why| project.counts(why))
    })?;
    Some(risk::runs(&why))
}

fn first_file(root: &Path, names: &[&str]) -> Result<Option<(String, String)>> {
    let listed: BTreeSet<String> = rasp_write::own_folder(root)
        .into_iter()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    for name in names.iter().filter(|name| listed.contains(**name)) {
        if let Some(text) = yaml::read(root, name)? {
            return Ok(Some(((*name).to_owned(), text)));
        }
    }
    Ok(None)
}

pub(super) fn make(root: &Root) -> Result<Found> {
    let Some((file, text)) = first_file(root, MAKEFILES)? else {
        return Ok(Found::default());
    };
    let project = Project::at(root, None);
    let listed = made(&project, &text);
    Ok(jobs(
        &listed.targets,
        &Runner {
            file,
            command: &|name| format!("make {}", quote_word(name)),
            why: &|target| {
                let project = Project::at(root, None);
                risk_of_target(&project, &target.name, &listed, "make")
            },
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

fn made(project: &Project, text: &str) -> Listed {
    let mut is_partial = false;
    let text = with_includes(project, text, 0, &mut is_partial);
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let variables = make_variables(&joined);
    let mut at_start = Vec::new();
    for line in joined.lines().filter(|line| !line.starts_with('\t')) {
        if let Some((name, command)) = line.split_once("!=")
            && is_variable(name.trim())
        {
            at_start.push(expand(command, &variables));
        }
        let mut rest = line;
        while let Some((_, after)) = rest.split_once("$(shell ") {
            let mut chars = after.chars().peekable();
            let command = balanced(&mut chars, ')');
            rest = after.get(command.len()..).unwrap_or_default();
            at_start.push(expand(&command, &variables));
        }
    }
    let mut named = joined.lines().filter_map(|line| {
        let (name, value) = line.split_once('=')?;
        let name = name.trim().trim_end_matches([':', '?']).trim_end();
        let value = expand(value.split(" #").next()?, &variables);
        (name == ".DEFAULT_GOAL").then(|| value.trim().to_owned())
    });
    let goal = named.next_back().filter(|goal| !goal.is_empty());
    Listed {
        targets: make_targets(&text),
        at_start,
        is_partial,
        goal,
    }
}

fn in_justfile(text: &str) -> Listed {
    let at_start = text
        .lines()
        .filter(|line| !line.starts_with([' ', '\t']))
        .filter_map(|line| line.split_once(":="))
        .flat_map(|(_, value)| {
            let quoted = value.split('`').skip(1).step_by(2).map(str::to_owned);
            quoted.chain(value.contains("shell(").then(|| "$_".to_owned()))
        })
        .collect();
    Listed {
        targets: just_targets(text),
        at_start,
        is_partial: false,
        goal: None,
    }
}

fn tasks(file: &serde_yaml_ng::Value) -> Listed {
    Listed {
        targets: task_targets(file),
        at_start: computed(file),
        is_partial: false,
        goal: None,
    }
}

fn computed(owner: &serde_yaml_ng::Value) -> Vec<String> {
    yaml::entries(owner.get("vars"))
        .into_iter()
        .filter_map(|(_, value)| yaml::text(value, "sh"))
        .collect()
}

fn with_includes(project: &Project, text: &str, depth: usize, is_partial: &mut bool) -> String {
    let mut all = text.to_owned();
    for line in text.lines().filter(|_| depth < 5) {
        let mut words = line.split_whitespace();
        if matches!(words.next(), Some("include" | "-include" | "sinclude")) {
            for file in words {
                if let Some(text) = project.script(file) {
                    all.push('\n');
                    all.push_str(&with_includes(project, &text, depth + 1, is_partial));
                } else {
                    *is_partial = true;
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
    let mut block: Option<(String, Vec<&str>)> = None;
    for line in text.lines() {
        if let Some((name, mut lines)) = block.take() {
            if line.trim() == "endef" {
                drop(found.insert(name, lines.join("\n")));
            } else {
                lines.push(line.trim_start());
                block = Some((name, lines));
            }
            continue;
        }
        if let Some(name) = line.strip_prefix("define ") {
            let name = name.trim().trim_end_matches([':', '=', '?', '+']).trim();
            block = Some((name.to_owned(), Vec::new()));
            continue;
        }
        if line.starts_with('\t') {
            continue;
        }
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
                "call" => {
                    let mut given = arguments.split(',').map(str::trim);
                    let called = given.next().and_then(|name| variables.get(name));
                    let mut inner = variables.clone();
                    for (at, value) in given.enumerate() {
                        drop(inner.insert((at + 1).to_string(), value.to_owned()));
                    }
                    let text = called.map_or_else(
                        || "$_".to_owned(),
                        |text| expand_within(text, &inner, depth + 1, left),
                    );
                    filled.push_str(&text);
                }
                "shell" => {
                    filled.push_str("$(");
                    filled.push_str(&arguments);
                    filled.push(')');
                }
                "if" | "foreach" | "or" | "and" | "eval" => {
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
        if rest.starts_with('=') || names.contains(['=', '$', '(']) || rest.contains('=') {
            continue;
        }
        let (deps, inline) = rest
            .split_once(';')
            .map_or((rest, None), |(deps, body)| (deps, Some(body)));
        let deps: Vec<String> = deps
            .replace('|', " ")
            .split_whitespace()
            .filter(|word| !word.contains(['$', '(', ')', '\'', '"', '*']))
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

pub(super) fn just(root: &Root) -> Result<Found> {
    let Some((file, text)) = first_file(root, JUSTFILES)? else {
        return Ok(Found::default());
    };
    let listed = in_justfile(&text);
    Ok(jobs(
        &listed.targets,
        &Runner {
            file,
            command: &|name| format!("just {}", quote_word(name)),
            why: &|target| {
                let project = Project::at(root, None);
                risk_of_target(&project, &target.name, &listed, "just")
            },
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

fn called(deps: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = deps;
    while let Some((before, after)) = rest.split_once('(') {
        names.extend(before.split_whitespace().map(str::to_owned));
        let mut chars = after.chars().peekable();
        let inside = balanced(&mut chars, ')');
        names.extend(inside.split_whitespace().next().map(str::to_owned));
        rest = after.get(inside.len() + 1..).unwrap_or_default();
    }
    names.extend(rest.split_whitespace().map(str::to_owned));
    names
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
        if rest.starts_with('=') && !head.starts_with("alias ") {
            continue;
        }
        let mut words = head.trim_start_matches('@').split_whitespace();
        let Some(name) = words.next() else { continue };
        if name == "alias"
            && let Some(alias) = words.clone().next()
        {
            targets.push(Target {
                name: alias.to_owned(),
                deps: vec![rest.trim_start_matches('=').trim().to_owned()],
                ..Target::default()
            });
            continue;
        }
        if matches!(name, "set" | "import" | "mod" | "export") && words.clone().next().is_some() {
            continue;
        }
        let needs_arguments = words.any(|word| !word.contains('=') && !word.starts_with('*'));
        let deps = rest
            .split(" #")
            .next()
            .unwrap_or_default()
            .replace("&&", " ");
        let passes_arguments = deps
            .split('(')
            .skip(1)
            .any(|call| call.split_whitespace().nth(1).is_some());
        let deps = called(&deps);
        targets.push(Target {
            name: name.to_owned(),
            deps,
            needs_arguments,
            passes_arguments,
            ..Target::default()
        });
        in_recipe = true;
    }
    targets.retain(|target| !target.name.starts_with('_') || !target.body.is_empty());
    targets
}

pub(super) fn taskfile(root: &Root) -> Result<Found> {
    let Some((file, text)) = first_file(root, TASKFILES)? else {
        return Ok(Found::default());
    };
    let parsed = yaml::parse(&text, &file)?;
    let listed = tasks(&parsed);
    Ok(jobs(
        &listed.targets,
        &Runner {
            file,
            command: &|name| format!("task {}", quote_word(name)),
            why: &|target| {
                let project = Project::at(root, None);
                risk_of_target(&project, &target.name, &listed, "task")
            },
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
        target.passes_arguments |= dep.get("vars").is_some() || dep.get("for").is_some();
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
        target.passes_arguments |= command.get("vars").is_some() || command.get("for").is_some();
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
    target.body.extend(yaml::strings(task.get("status")));
    target.body.extend(computed(task));
    for check in task
        .get("preconditions")
        .and_then(serde_yaml_ng::Value::as_sequence)
        .into_iter()
        .flatten()
    {
        target
            .body
            .extend(yaml::scalar(check).or_else(|| yaml::text(check, "sh")));
    }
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

pub(super) fn npm(root: &Root) -> Result<Found> {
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
    let listed = Listed {
        targets,
        at_start: Vec::new(),
        is_partial: false,
        goal: None,
    };
    let mut found = jobs(
        &listed.targets,
        &Runner {
            file: "package.json".to_owned(),
            command: &|name| format!("{manager} run {}", quote_word(name)),
            why: &|target| {
                let project = Project::at(root, None);
                risk_of_target(&project, &target.name, &listed, "npm")
            },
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
        if let Some(why) = risk::risk_in(install, &Project::at(root, None)) {
            found.leave_out("package.json", install, why);
        } else if let Some(install) = commands::install(install) {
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
        passes_arguments: false,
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
        let names: Vec<&str> = chosen(&targets, &|_| None)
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
        let names: Vec<&str> = chosen(&targets, &|_| None)
            .iter()
            .map(|t| t.target.name.as_str())
            .collect();
        assert_eq!(names, ["test", "fmt-check"], "just");
    }

    #[test]
    fn tests_wait_for_the_build_wherever_it_stands() {
        for text in [
            "test:\n\tpytest\nlint:\n\truff check .\nbuild:\n\tcc a.c\n",
            "build:\n\tcc a.c\ntest:\n\tpytest\nlint:\n\truff check .\n",
        ] {
            let targets = make_targets(text);
            for found in chosen(&targets, &|_| None) {
                let expected: &[&str] = if found.target.name == "test" {
                    &["build"]
                } else {
                    &[]
                };
                assert_eq!(found.after, expected, "{}: {text}", found.target.name);
            }
        }
    }
}
