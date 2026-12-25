use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use serde_json::Value as Json;

use super::config::HookCommand;
use super::migrate::{Mapped, Migration, Source, map_tool, package_json, read};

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

const EXTGLOB: [&str; 5] = ["!(", "+(", "@(", "?(", "*("];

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

pub(super) fn import_without_a_call(top: &Path, migration: &mut Migration) -> Result<()> {
    let mut found = Migration::default();
    if find(top, None, &mut found)?.is_some() || !found.notes.is_empty() {
        return import(top, migration, "pre-commit", "", None);
    }
    name_nested(top, migration);
    Ok(())
}

pub(super) fn call(
    top: &Path,
    migration: &mut Migration,
    hook: &str,
    line: &str,
    folder: Option<&str>,
) -> Result<()> {
    let operators = line.match_indices([';', '|', '&']);
    let end = operators
        .map(|(at, _)| at)
        .find(|at| !line.get(..*at).unwrap_or_default().ends_with('>'))
        .unwrap_or(line.len());
    let (line, rest) = line.split_at(end);
    let args = match map_tool(line, "") {
        Mapped::LintStaged(args) => args,
        _ => String::new(),
    };
    let is_elsewhere = folder.is_some_and(|folder| !matches!(folder, "." | "./"));
    let script = script_of(top, line)?.filter(|_| !is_elsewhere);
    if let Some(script) = script {
        let own = match map_tool(&script, "") {
            Mapped::LintStaged(own) if !script.contains(OPERATORS) && !runs_a_script(&script) => {
                Some(own)
            }
            _ => None,
        };
        if let Some(own) = own {
            let args = args.split_whitespace();
            let args: Vec<_> = args.filter(|arg| !OF_NPM.contains(arg)).collect();
            import(
                top,
                migration,
                hook,
                &format!("{own} {}", args.join(" ")),
                folder,
            )?;
        } else {
            migration.command(
                hook,
                HookCommand {
                    run: line.trim().to_owned(),
                    ..HookCommand::default()
                },
            );
        }
    } else {
        import(top, migration, hook, &args, folder)?;
    }
    let mut rest = rest.trim();
    if rest.starts_with("|| exit") && !rest.starts_with("|| exit 0") {
        rest = rest.find(';').map_or("", |at| rest.split_at(at).1);
    }
    if let Some(next) = rest.strip_prefix(';').map(str::trim) {
        if !next.is_empty() {
            super::migrate::shell_line(top, migration, hook, next)?;
        }
    } else if !rest.is_empty() {
        migration.note(format!(
            "`{rest}` after lint-staged in the {hook} hook was not imported; port it by hand"
        ));
        migration.keep_hook(top, hook);
    }
    Ok(())
}

const OPERATORS: [char; 9] = ['&', '|', ';', '"', '\'', '$', '`', '(', '\n'];
const OF_NPM: [&str; 3] = ["--", "--silent", "-s"];

fn runs_a_script(line: &str) -> bool {
    let mut words = line.split_whitespace();
    matches!(words.next(), Some("npm" | "yarn" | "pnpm" | "bun"))
        && !words.any(|word| matches!(word, "exec" | "dlx" | "x"))
}

fn script_of(top: &Path, line: &str) -> Result<Option<String>> {
    if !runs_a_script(line) {
        return Ok(None);
    }
    let package = package_json(top)?.unwrap_or_default();
    let script = |name: &str| package.pointer(name).and_then(Json::as_str);
    let around = ["/scripts/prelint-staged", "/scripts/postlint-staged"];
    let has_more = around.iter().any(|name| script(name).is_some());
    Ok(script("/scripts/lint-staged").map(|own| {
        if has_more {
            line.trim().to_owned()
        } else {
            own.to_owned()
        }
    }))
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

fn import(
    top: &Path,
    migration: &mut Migration,
    hook: &str,
    args: &str,
    folder: Option<&str>,
) -> Result<()> {
    migration.calls_lint_staged = true;
    let call = read_flags(args, migration);
    let folder = folder.or(call.folder.as_deref());
    if let Some(folder) = folder.filter(|folder| !matches!(*folder, "." | "./")) {
        migration.note(format!(
            "lint-staged runs in {folder}, whose tasks rasp did not import; port them by hand"
        ));
        migration.keep_hook(top, hook);
        return Ok(());
    }
    let found = find(top, call.config.as_deref(), migration)?;
    if call.config.is_none() {
        name_nested(top, migration);
    }
    let Some(found) = found else {
        return Ok(());
    };
    let Some(map) = found.tasks.as_object() else {
        migration.note("the lint-staged config is not an object of glob to commands".to_owned());
        return Ok(());
    };
    let mut is_complete = true;
    for (glob, tasks) in map {
        let tasks = match tasks {
            Json::Array(items) => items.iter().collect(),
            task => vec![task],
        };
        if EXTGLOB.iter().any(|open| glob.contains(open)) {
            migration.note(format!(
                "lint-staged glob `{glob}` uses extglob syntax, which rasp globs do not support"
            ));
        }
        for task in tasks {
            let Some(task) = task.as_str() else {
                is_complete = false;
                migration.note(format!(
                    "a lint-staged task for `{glob}` is not a command string; port it by hand"
                ));
                continue;
            };
            let run = match map_tool(task, "{staged_files}") {
                Mapped::Command(run) => run,
                _ => format!("{task} {{staged_files}}"),
            };
            migration.command(
                hook,
                HookCommand {
                    run,
                    glob: vec![glob.clone()],
                    ..HookCommand::default()
                },
            );
        }
    }
    migration.hook(hook).stage_fixed = Some(true);
    if !migration.imported.iter().any(|name| name == KEY) {
        migration.imported.push(KEY.to_owned());
    }
    match found.source.filter(|_| is_complete) {
        Some(source) => migration.lint_staged.push(source),
        None => migration.note(format!(
            "the lint-staged tasks in {} are kept; remove them by hand after the migration",
            found.name
        )),
    }
    Ok(())
}

fn read_flags(args: &str, migration: &mut Migration) -> Call {
    let words = shell_words::split(args)
        .unwrap_or_else(|_| args.split_whitespace().map(str::to_owned).collect());
    let mut call = Call::default();
    let mut words = words.into_iter();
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
                migration.note(format!(
                    "lint-staged runs with `{name}`, which rasp does not carry over"
                ));
            }
        } else if let Some(letters) = name.strip_prefix('-')
            && !letters
                .chars()
                .all(|c| "dpqv".contains(c) || c.is_ascii_digit())
        {
            migration.note(format!(
                "lint-staged runs with `{name}`, which rasp does not carry over"
            ));
        }
    }
    call
}

fn is_script(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| ["js", "mjs", "cjs", "ts", "mts", "cts"].contains(&ending))
}

fn cannot_be_read(name: &str) -> String {
    format!("{name} is a script, which cannot be read statically; port its tasks by hand")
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
            migration.note(format!(
                "lint-staged is called with the config {name}, which was not found"
            ));
            return Ok(None);
        }
        if is_script(&path) {
            migration.note(cannot_be_read(name));
            migration.kept.push(path);
            return Ok(None);
        }
        if is_manifest(&path) {
            let found = in_a_manifest(top, name)?;
            if found.is_none() {
                migration.note(format!("{name} has no `lint-staged` key"));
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
        migration.note("lint-staged is called but no lint-staged config was found".to_owned());
    }
    for name in scripts {
        migration.note(cannot_be_read(name));
    }
    Ok(None)
}

fn name_nested(top: &Path, migration: &mut Migration) {
    let is_config = |path: &PathBuf| {
        let name = path.file_name().and_then(|name| name.to_str());
        let Some(name) = name.filter(|_| path.parent() != Some(top)) else {
            return false;
        };
        DATA_FILES.contains(&name)
            || SCRIPT_FILES.contains(&name)
            || (MANIFESTS.contains(&name)
                && std::fs::read_to_string(path)
                    .is_ok_and(|text| parsed(name, &text).is_ok_and(|all| all.get(KEY).is_some())))
    };
    let mut nested: Vec<String> = crate::tools::walk(&[top.to_path_buf()])
        .filter(|path| !path.iter().any(|part| part == "node_modules"))
        .filter(is_config)
        .map(|path| crate::engine::relative(top, &path))
        .collect();
    nested.sort_unstable();
    for name in nested {
        migration.note(format!(
            "{name} sets lint-staged tasks for one folder, which rasp did not import; port them by hand"
        ));
    }
}
