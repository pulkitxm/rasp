use std::path::Path;

use anyhow::{Context as _, Result};
use regex::Regex;
use serde_json::Value as Json;

use super::config::HookCommand;
use super::git;
use super::migrate::{
    Mapped, Migration, Source, map_tool, note_dropped, package_json, read, strip_runner,
};

const MANIFESTS: &[&str] = &["package.json", "package.yaml", "package.yml"];

const DATA_FILES: &[&str] = &[
    ".lintstagedrc",
    ".lintstagedrc.json",
    ".lintstagedrc.yaml",
    ".lintstagedrc.yml",
];

const SCRIPT_FILES: &[&str] = &[
    ".lintstagedrc.js",
    ".lintstagedrc.mjs",
    ".lintstagedrc.cjs",
    ".lintstagedrc.ts",
    ".lintstagedrc.mts",
    ".lintstagedrc.cts",
    "lint-staged.config.js",
    "lint-staged.config.mjs",
    "lint-staged.config.cjs",
    "lint-staged.config.ts",
    "lint-staged.config.mts",
    "lint-staged.config.cts",
];

const NOT_NEEDED: &[&str] = &[
    "--concurrent",
    "--debug",
    "--hide-all",
    "--hide-partially-staged",
    "--hide-unstaged",
    "--max-arg-length",
    "--quiet",
    "--verbose",
];

const KEY: &str = "lint-staged";

struct Found {
    name: String,
    tasks: Json,
    source: Option<Source>,
}

#[derive(Default)]
struct Call {
    config: Option<String>,
    folder: Option<String>,
}

fn stays(migration: &mut Migration, what: &str, advice: &str) {
    let called = if migration.calls_lint_staged {
        ", so the hook still runs lint-staged"
    } else {
        ""
    };
    migration.note(format!("{what}{called}{advice}"));
}

pub(super) fn import_without_a_call(top: &Path, migration: &mut Migration) -> Result<()> {
    let mut found = Migration::default();
    if find(top, None, &mut found)?.is_some() || !found.notes.is_empty() {
        _ = import(top, migration, "pre-commit", &[])?;
    } else {
        _ = names_nested(top, migration);
    }
    Ok(())
}

pub(super) fn call(top: &Path, migration: &mut Migration, hook: &str, line: &str) -> Result<bool> {
    let Some(mut args) = arguments(line) else {
        return Ok(false);
    };
    if runs_a_script(line) {
        let package = package_json(top)?.unwrap_or_default();
        let script = |name: &str| package.pointer(name).and_then(Json::as_str);
        if let Some(own) = script("/scripts/lint-staged") {
            let around = ["/scripts/prelint-staged", "/scripts/postlint-staged"];
            let has_more = around.iter().any(|name| script(name).is_some());
            let own = arguments(own).filter(|_| !has_more && !runs_a_script(own));
            let Some(own) = own else {
                return Ok(false);
            };
            args.retain(|arg| !OF_NPM.contains(&arg.as_str()));
            args = [own, args].concat();
        }
    }
    migration.calls_lint_staged = true;
    import(top, migration, hook, &args)
}

const OPERATORS: [char; 10] = ['&', '|', ';', '<', '>', '$', '`', '(', '\\', '\n'];
const OF_NPM: [&str; 3] = ["--", "--silent", "-s"];

fn arguments(line: &str) -> Option<Vec<String>> {
    if line.contains(OPERATORS) {
        return None;
    }
    let words = shell_words::split(line).ok()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (tool, args) = strip_runner(&words).split_first()?;
    (tool.rsplit('/').next() == Some(KEY))
        .then(|| args.iter().map(|arg| (*arg).to_owned()).collect())
}

fn runs_a_script(line: &str) -> bool {
    let mut words = line.split_whitespace();
    matches!(words.next(), Some("npm" | "yarn" | "pnpm" | "bun"))
        && !words.any(|word| matches!(word, "exec" | "dlx" | "x"))
}

pub(super) fn still_calls(top: &Path, run: &str) -> Result<bool> {
    let package = package_json(top)?.unwrap_or_default();
    let scripts = package.get("scripts").and_then(Json::as_object);
    let of_a_script = |line: &str| {
        runs_a_script(line)
            && scripts.is_some_and(|scripts| {
                line.split_whitespace().any(|word| {
                    let script = scripts.get(word).and_then(Json::as_str);
                    script.is_some_and(|script| script.contains("lint-staged"))
                })
            })
    };
    Ok(run
        .split(['&', '|', ';', '\n'])
        .map(str::trim)
        .filter(|part| !part.starts_with("echo ") && !part.starts_with("printf "))
        .any(|part| part.contains("lint-staged") || of_a_script(part)))
}

fn import(top: &Path, migration: &mut Migration, hook: &str, args: &[String]) -> Result<bool> {
    let mut lost = Vec::new();
    let call = read_flags(args, &mut lost);
    let folder = call.folder.as_deref();
    if let Some(folder) = folder.filter(|folder| !matches!(*folder, "." | "./")) {
        stays(
            migration,
            &format!("lint-staged runs in {folder}"),
            "; port its tasks by hand",
        );
        return Ok(false);
    }
    let Some(found) = find(top, call.config.as_deref(), migration)? else {
        return Ok(false);
    };
    if call.config.is_none() && names_nested(top, migration) {
        return Ok(false);
    }
    let Some(map) = found.tasks.as_object() else {
        stays(
            migration,
            "the lint-staged config is not an object of glob to commands",
            "",
        );
        return Ok(false);
    };
    let mut commands = Vec::new();
    for (pattern, tasks) in map {
        let tasks: Option<Vec<&str>> = match tasks {
            Json::String(task) => Some(vec![task.as_str()]),
            Json::Array(items) => items.iter().map(Json::as_str).collect(),
            _ => None,
        };
        let (Some(tasks), Some(glob)) = (tasks, plain_globs(pattern)) else {
            stays(
                migration,
                &format!(
                    "lint-staged entry `{pattern}` has a glob or a task that rasp cannot express"
                ),
                "; port it by hand",
            );
            return Ok(false);
        };
        commands.extend(tasks.into_iter().map(|task| (glob.clone(), task)));
    }
    for name in lost {
        migration.note(format!(
            "lint-staged runs with `{name}`, which rasp does not carry over"
        ));
    }
    let before = migration.lost;
    for (glob, task) in commands {
        let run = if let Mapped::Command(run) = map_tool(task, "{staged_files}") {
            note_dropped(migration, task);
            run
        } else {
            format!("{task} {{staged_files}}")
        };
        migration.command(
            hook,
            HookCommand {
                run,
                glob,
                ..HookCommand::default()
            },
        );
    }
    migration.hook(hook).stage_fixed = Some(true);
    if !migration.imported.iter().any(|name| name == KEY) {
        migration.imported.push(KEY.to_owned());
    }
    let is_whole = !migration.keeps(&format!("the lint-staged tasks in {}", found.name), before);
    match found.source {
        Some(_) if !is_whole => {}
        Some(source) => migration.lint_staged.push(source),
        None => migration.note(format!(
            "the lint-staged tasks in {} are kept; remove them by hand after the migration",
            found.name
        )),
    }
    Ok(true)
}

fn plain_globs(glob: &str) -> Option<Vec<String>> {
    static GROUP: std::sync::LazyLock<Option<Regex>> =
        std::sync::LazyLock::new(|| Regex::new(r"([?@])\(([^()]*)\)").ok());
    let lone_star = glob
        .split('/')
        .rev()
        .skip(1)
        .any(|step| step != "**" && step.contains('*'))
        || (glob.contains('/')
            && !glob.contains("**/")
            && glob
                .rsplit('/')
                .next()
                .is_some_and(|name| name.contains('*')));
    if lone_star || glob.starts_with('!') {
        return None;
    }
    let mut globs = vec![glob.to_owned()];
    while let Some(one) = globs.iter().find(|glob| glob.contains('(')).cloned() {
        let found = GROUP.as_ref()?.captures(&one)?;
        let (all, kind, inner) = (found.get(0)?, found.get(1)?, found.get(2)?);
        let names = inner.as_str().split('|');
        let empty = (kind.as_str() == "?").then_some("");
        let (before, after) = (one.get(..all.start())?, one.get(all.end()..)?);
        let more: Vec<String> = names
            .chain(empty)
            .map(|name| format!("{before}{name}{after}"))
            .collect();
        globs.retain(|glob| *glob != one);
        globs.extend(more);
    }
    Some(globs)
}

fn read_flags(args: &[String], lost: &mut Vec<String>) -> Call {
    let mut call = Call::default();
    let mut words = args.iter().cloned();
    while let Some(word) = words.next() {
        let (name, inline) = word
            .split_once('=')
            .map_or((word.as_str(), None), |(name, value)| {
                (name, Some(value.to_owned()))
            });
        if name == "--config" || name == "-c" {
            call.config = inline.or_else(|| words.next());
        } else if let Some(config) = name.strip_prefix("-c") {
            call.config = Some(config.to_owned());
        } else if name == "--cwd" {
            call.folder = inline.or_else(|| words.next());
        } else if name.starts_with("--") {
            if !NOT_NEEDED.contains(&name) {
                lost.push(name.to_owned());
            }
        } else if let Some(letters) = name.strip_prefix('-')
            && !letters
                .chars()
                .all(|c| "dpqv".contains(c) || c.is_ascii_digit())
        {
            lost.push(name.to_owned());
        }
    }
    call
}

fn is_script(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| ["js", "mjs", "cjs", "ts", "mts", "cts"].contains(&ending))
}

fn cannot_be_read(migration: &mut Migration, name: &str) {
    stays(
        migration,
        &format!("{name} is a script, which cannot be read statically"),
        "; port its tasks by hand",
    );
}

fn parsed(name: &str, text: &str) -> Result<Json> {
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text)
        .or_else(|_| serde_yaml_ng::from_str(text).with_context(|| format!("invalid {name}")))
}

fn is_manifest(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| MANIFESTS.contains(&name))
}

fn in_a_manifest(top: &Path, name: &str) -> Result<Option<Found>> {
    let Some(text) = read(&top.join(name))? else {
        return Ok(None);
    };
    let tasks = parsed(name, &text)?.get(KEY).cloned();
    Ok(tasks.map(|tasks| Found {
        name: name.to_owned(),
        tasks,
        source: (name == "package.json").then_some(Source::PackageKey(KEY)),
    }))
}

fn is_ours(top: &Path, path: &Path) -> bool {
    let real = |path: &Path| dunce::canonicalize(path).ok();
    let (Some(top), Some(path)) = (real(top), real(path)) else {
        return false;
    };
    path.strip_prefix(top)
        .is_ok_and(|path| path.iter().all(|part| part != "node_modules"))
}

fn find(top: &Path, config: Option<&str>, migration: &mut Migration) -> Result<Option<Found>> {
    if let Some(name) = config {
        let name = name.strip_prefix("./").unwrap_or(name);
        let path = top.join(name);
        if !path.is_file() {
            let what = format!("lint-staged is called with the config {name}, which was not found");
            stays(migration, &what, "");
            return Ok(None);
        }
        if is_script(&path) {
            cannot_be_read(migration, name);
            return Ok(None);
        }
        if is_manifest(&path) {
            let found = in_a_manifest(top, name)?;
            if found.is_none() {
                stays(migration, &format!("{name} has no `lint-staged` key"), "");
            }
            return Ok(found);
        }
        let tasks = parsed(name, &read(&path)?.unwrap_or_default())?;
        return Ok(Some(Found {
            name: name.to_owned(),
            tasks,
            source: is_ours(top, &path).then_some(Source::Path(path)),
        }));
    }
    for name in MANIFESTS {
        if let Some(found) = in_a_manifest(top, name)? {
            return Ok(Some(found));
        }
    }
    for name in DATA_FILES {
        let path = top.join(name);
        if let Some(text) = read(&path)? {
            return Ok(Some(Found {
                name: (*name).to_owned(),
                tasks: parsed(name, &text)?,
                source: Some(Source::Path(path)),
            }));
        }
    }
    let scripts: Vec<_> = SCRIPT_FILES
        .iter()
        .filter(|name| top.join(name).exists())
        .collect();
    if scripts.is_empty() && migration.calls_lint_staged {
        stays(migration, "lint-staged has no config in the top folder", "");
    }
    for name in scripts {
        cannot_be_read(migration, name);
    }
    Ok(None)
}

fn names_nested(top: &Path, migration: &mut Migration) -> bool {
    let listed = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let is_config = |file: &String| {
        let Some((folder, name)) = file.rsplit_once('/') else {
            return false;
        };
        let has_key = || {
            crate::engine::read_text(top.join(file)).is_ok_and(|text| {
                text.contains(KEY) && parsed(name, &text).is_ok_and(|all| all.get(KEY).is_some())
            })
        };
        folder.split('/').all(|part| part != "node_modules")
            && (name.starts_with(".lintstagedrc")
                || name.starts_with("lint-staged.config.")
                || (MANIFESTS.contains(&name) && has_key()))
    };
    let files = git::paths(top, &listed).unwrap_or_default();
    let mut nested: Vec<_> = files.into_iter().filter(is_config).collect();
    nested.sort_unstable();
    nested.dedup();
    for name in &nested {
        stays(
            migration,
            &format!("{name} has lint-staged rules of its own for its folder"),
            "; port them by hand",
        );
    }
    !nested.is_empty()
}
