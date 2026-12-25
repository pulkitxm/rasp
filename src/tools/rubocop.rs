use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::batches::{self, Formatted, Results, Source};
use super::lint_cache::Linted;
use super::ruby::LEFT_OUT;
use super::tool_key::Key;
use super::{Corrected, FileFailure, Fixed, Found, Skipped};
use crate::diagnostic::Severity;
use crate::fmt::discover::ConfigError;

fn rubocop() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            if let Some(path) = std::env::var_os("RASP_RUBOCOP") {
                return Some(anywhere(PathBuf::from(path)));
            }
            let names: &[&str] = if cfg!(windows) {
                &["rubocop.bat", "rubocop.cmd", "rubocop.exe"]
            } else {
                &["rubocop"]
            };
            std::env::split_paths(&std::env::var_os("PATH")?).find_map(|dir| {
                names
                    .iter()
                    .map(|name| dir.join(name))
                    .find(|path| path.is_file())
                    .map(anywhere)
            })
        })
        .as_ref()
}

fn anywhere(program: PathBuf) -> PathBuf {
    if program.components().count() < 2 {
        return program;
    }
    std::path::absolute(&program).unwrap_or(program)
}

const VERSIONS: [&str; 4] = [".ruby-version", ".tool-versions", "mise.toml", ".mise.toml"];

pub(crate) fn format_identity(key: &mut Key, root: &Path, files: &[PathBuf]) -> Option<()> {
    let rubocop = rubocop()?;
    key.binary(rubocop)?;
    let own = tempfile::tempdir().ok()?;
    let script = own.path().join("list.rb");
    std::fs::write(&script, LIST_GEMS).ok()?;
    let mut known = HashMap::new();
    let folders = files
        .iter()
        .filter_map(|file| nearest(file, &mut known, |dir| holds(dir, &VERSIONS)))
        .filter(|dir| dir.starts_with(root));
    let folders: BTreeSet<&Path> = folders.filter(|dir| *dir != root).collect();
    let gems = |dir: &Path| {
        let mut command = Command::new(rubocop);
        _ = command.arg("--require").arg(&script).arg("--version");
        if asks_for_a_server(dir) {
            _ = command.arg("--no-server");
        }
        _ = command.env("RUBOCOP_CACHE_ROOT", own.path());
        super::tool_key::answer(command.current_dir(dir))
    };
    let (here, below): (_, Vec<_>) = rayon::join(
        || gems(root),
        || folders.par_iter().map(|dir| gems(dir)).collect(),
    );
    key.part(here)?;
    for (dir, gems) in folders.iter().zip(below) {
        key.part(Some(format!("{}: {gems:?}", dir.display())))?;
    }
    Some(())
}

const LIST_GEMS: &str = include_str!("rubocop_gems.rb");

pub(crate) fn available() -> bool {
    rubocop().is_some()
}

pub(super) fn is_chosen() -> bool {
    std::env::var_os("RASP_RUBOCOP").is_some()
}

pub(super) fn version() -> Option<&'static str> {
    static VERSION: OnceLock<Option<String>> = OnceLock::new();
    VERSION
        .get_or_init(|| {
            let args = ["--version".to_owned()];
            let limits = crate::child::Limits::per_file(1);
            let output = run(&args, None, Path::new("."), &[], limits).ok()?;
            let text = String::from_utf8(output.stdout).ok()?;
            text.lines().last().map(|line| line.trim().to_owned())
        })
        .as_deref()
}

fn run(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    settings: &[(&str, &Path)],
    limits: crate::child::Limits,
) -> Result<Output> {
    let rubocop = rubocop().context("RuboCop is not installed; run `gem install rubocop`")?;
    let mut command = Command::new(rubocop);
    _ = command
        .args(args)
        .envs(settings.iter().copied())
        .current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, "rubocop", rubocop))
}

fn options(dir: &Path) -> String {
    let set = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
    let written = std::fs::read_to_string(dir.join(".rubocop")).unwrap_or_default();
    format!("{set}\n{written}")
}

fn asks_for_a_server(dir: &Path) -> bool {
    options(dir).contains("--server")
}

const ONLY_REPORT: &str = concat!(
    include_str!("rubocop_options.rb"),
    include_str!("rubocop_report.rb")
);

const OTHER_JOBS: [&str; 15] = [
    "--auto-correct",
    "--auto-correct-all",
    "--auto-gen-config",
    "--autocorrect",
    "--autocorrect-all",
    "--diff",
    "--disable-uncorrectable",
    "--fix-layout",
    "--init",
    "--list-target-files",
    "--out",
    "--regenerate-todo",
    "--safe-auto-correct",
    "--safe-autocorrect",
    "--show-cops",
];

fn asks_for_another_job(dir: &Path) -> bool {
    is_another_job(&options(dir))
}

fn is_another_job(options: &str) -> bool {
    let plain = options.replace(['\'', '"', '\\'], "");
    plain.split_whitespace().any(|option| {
        if option.starts_with("--") {
            let name = option.split('=').next().unwrap_or(option);
            return name.len() > 3
                && name != "--safe"
                && OTHER_JOBS.iter().any(|job| job.starts_with(name));
        }
        option.strip_prefix('-').is_some_and(|short| {
            short
                .chars()
                .take_while(|c| !"cCfrs".contains(*c))
                .any(|c| "aALox".contains(c))
        })
    })
}

const CONFIGS: [&str; 3] = [CONFIG, ".config/.rubocop.yml", ".config/rubocop/config.yml"];

static HOMES: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let home = std::env::home_dir();
    let resolved = home.as_deref().and_then(|home| home.canonicalize().ok());
    home.into_iter().chain(resolved).collect()
});

fn nearest_folder(path: &Path, wanted: impl Fn(&Path) -> bool) -> Option<&Path> {
    if path.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    for dir in path.ancestors().skip(1) {
        if dir.as_os_str().is_empty() || is_home(dir) {
            break;
        }
        if wanted(dir) {
            return Some(dir);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

fn holds(dir: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| dir.join(name).is_file())
}

fn configs_above(path: &Path) -> impl Iterator<Item = PathBuf> {
    path.ancestors()
        .skip(1)
        .take_while(|dir| !is_home(dir))
        .flat_map(|dir| CONFIGS.iter().chain([&STANDARD]).map(|name| dir.join(name)))
        .filter(|config| config.is_file())
}

pub(super) fn unreadable_config(path: &Path, run_folder: &Path) -> Option<PathBuf> {
    let last_with = |name| {
        let folders = run_folder.ancestors();
        folders.filter(|dir| dir.join(name).is_file()).last()
    };
    let root = last_with("Gemfile")
        .or_else(|| last_with("gems.rb"))
        .filter(|root| path.starts_with(root));
    let is_in_reach = |config: &PathBuf| {
        config.ends_with(STANDARD) || root.is_none_or(|root| config.starts_with(root))
    };
    configs_above(path)
        .find(is_in_reach)
        .filter(|config| config.to_str().is_none())
}

pub(super) fn config_folder(path: &Path) -> Option<&Path> {
    nearest_folder(path, |dir| holds(dir, &CONFIGS) || holds(dir, &[STANDARD]))
        .filter(|dir| holds(dir, &CONFIGS))
}

pub(super) fn has_config_outside_its_repository(path: &Path) -> bool {
    configs_above(path)
        .next()
        .is_some_and(|config| !config.ends_with(STANDARD))
}

pub(super) fn project_folder<'a>(root: &'a Path, path: &'a Path) -> &'a Path {
    nearest_folder(path, is_own_project).unwrap_or(root)
}

fn is_own_project(dir: &Path) -> bool {
    holds(dir, &CONFIGS) && holds(dir, &["Gemfile", "gems.rb"])
}

fn is_home(dir: &Path) -> bool {
    HOMES.iter().any(|home| home == dir)
}

pub(super) fn folders_of_the_project(start: &Path) -> impl Iterator<Item = &Path> {
    let mut is_done = false;
    start.ancestors().take_while(move |dir| {
        if is_done || (*dir != start && is_home(dir)) {
            return false;
        }
        is_done = is_own_project(dir) || dir.join(".git").exists();
        true
    })
}

pub(super) fn run_folder(path: &Path) -> &Path {
    nearest_folder(path, |dir| holds(dir, &CONFIGS))
        .or_else(|| path.parent())
        .unwrap_or_else(|| Path::new("."))
}

fn plain_name_from(dir: &Path, path: &Path) -> String {
    let name = crate::engine::relative(dir, path);
    if path.starts_with(dir) {
        format!("./{name}")
    } else {
        name
    }
}

fn name_from(dir: &Path, path: &Path) -> String {
    escaped(plain_name_from(dir, path))
}

const EXCLUDED: &str = include_str!("rubocop_excluded.rb");

pub(super) fn excluded(dir: &Path, files: &[PathBuf], ignores_parents: bool) -> Result<Vec<bool>> {
    let own = tempfile::tempdir()?;
    let script = own.path().join("excluded.rb");
    std::fs::write(&script, EXCLUDED)?;
    let mut args = Vec::new();
    if asks_for_a_server(dir) {
        args.push("--no-server".to_owned());
    }
    args.extend(["--require".to_owned(), script.display().to_string()]);
    let names: Vec<String> = files
        .iter()
        .map(|file| plain_name_from(dir, file))
        .collect();
    let request = serde_json::json!({ "names": names, "ignore_parents": ignores_parents });
    let cache = std::env::var_os("RUBOCOP_CACHE_ROOT").map(PathBuf::from);
    let mut settings = vec![
        ("RUBOCOP_OPTS", Path::new("")),
        ("RUBOCOP_CACHE_ROOT", own.path()),
    ];
    settings.extend(
        cache
            .as_deref()
            .map(|cache| ("RASP_RUBOCOP_CACHE_ROOT", cache)),
    );
    let limits = crate::child::Limits::per_batch(files.len());
    let output = run(&args, Some(&request.to_string()), dir, &settings, limits)?;
    let Ok(answer) = std::fs::read(own.path().join("excluded")) else {
        bail!("rubocop {}", failure(dir, &output));
    };
    let excluded: Vec<bool> = serde_json::from_slice(&answer)?;
    if excluded.len() != files.len() {
        bail!("RuboCop did not say for every file whether it is excluded");
    }
    Ok(excluded)
}

fn by_project<'a>(root: &'a Path, files: &'a [PathBuf]) -> BTreeMap<&'a Path, Vec<PathBuf>> {
    let mut projects: BTreeMap<&Path, Vec<PathBuf>> = BTreeMap::new();
    for file in files {
        projects
            .entry(project_folder(root, file))
            .or_default()
            .push(file.clone());
    }
    projects
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    format_from(run_folder(path), path, text)
}

pub(super) fn format_from(dir: &Path, path: &Path, text: &str) -> Result<String> {
    if other_encoding(text.as_bytes()).is_some() {
        return Ok(text.to_owned());
    }
    let name = name_from(dir, path);
    if name.contains('*') && !path.exists() {
        bail!(
            "RuboCop takes the * in this name for a pattern, which matches only a file that exists"
        );
    }
    let args = [
        "--fix-layout".to_owned(),
        "--force-exclusion".to_owned(),
        "--stderr".to_owned(),
        "--format=quiet".to_owned(),
        "--stdin".to_owned(),
        name,
    ];
    let output = run_correction(&args, Some(text), dir, crate::child::Limits::per_file(1))?;
    let told = String::from_utf8_lossy(&output.stderr);
    let noted = told
        .lines()
        .find_map(|line| line.strip_prefix(SYNTAX_ERROR));
    if let Some(error) = noted {
        return Err(syntax_error(error));
    }
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("{}", super::reason(&output));
    }
    Ok(undo_text_mode(String::from_utf8(output.stdout)?))
}

const SYNTAX_ERROR: &str = "rasp-syntax-error: ";

fn syntax_error(error: &str) -> anyhow::Error {
    if let Some(version) = error.strip_prefix("needs Ruby ") {
        return crate::fmt::LeftAlone::new(format!(
            "is written for Ruby {version}, which is not the version RuboCop reads it as; set `TargetRubyVersion: {version}` under AllCops in .rubocop.yml"
        ))
        .into();
    }
    if let Some(reason) = error.strip_prefix("unreadable: ") {
        return crate::fmt::LeftAlone::new(format!(
            "holds text that RuboCop cannot read ({reason})"
        ))
        .into();
    }
    if let Some(cop) = error.strip_prefix("crashed: ") {
        return anyhow!("RuboCop itself failed in {cop}, so that cop did not finish");
    }
    if let Some(cops) = error.strip_prefix("looped: ") {
        return anyhow!("RuboCop never finishes correcting it, because of {cops}");
    }
    anyhow!("rubocop cannot parse it: {error}")
}

fn undo_text_mode(piped: String) -> String {
    if cfg!(windows) {
        piped.replace("\r\n", "\n")
    } else {
        piped
    }
}

const BATCH: usize = 128;

const DRIVER: &str = include_str!("rubocop_batch.rb");

const CONFIG: &str = ".rubocop.yml";

const STANDARD: &str = ".standard.yml";

const PROJECT: [&str; 11] = [
    STANDARD,
    ".config/.rubocop.yml",
    ".config/rubocop/config.yml",
    ".ruby-version",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    "Gemfile",
    "Gemfile.lock",
    "gems.rb",
    "gems.locked",
];

pub(super) fn is_project(dir: &Path) -> bool {
    PROJECT.iter().any(|name| dir.join(name).is_file()) || !gemspecs(dir).is_empty()
}

fn gemspecs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "gemspec"))
            .collect()
    })
}

pub(crate) fn gemspecs_above(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    let folders: BTreeSet<PathBuf> = files
        .iter()
        .filter_map(|file| std::path::absolute(file).ok())
        .flat_map(|file| {
            file.ancestors()
                .skip(1)
                .map(Path::to_path_buf)
                .collect::<Vec<_>>()
        })
        .collect();
    folders.iter().flat_map(|dir| gemspecs(dir)).collect()
}

pub(super) fn nearest<'a>(
    path: &'a Path,
    known: &mut HashMap<&'a Path, bool>,
    wanted: impl Fn(&Path) -> bool,
) -> Option<&'a Path> {
    path.ancestors()
        .skip(1)
        .find(|dir| *known.entry(*dir).or_insert_with(|| wanted(dir)))
}

fn code_loaders(config: PathBuf, seen: &mut BTreeSet<PathBuf>, loaders: &mut BTreeSet<PathBuf>) {
    if !seen.insert(config.clone()) {
        return;
    }
    let settings = std::fs::read_to_string(&config)
        .ok()
        .filter(|text| !text.contains("<%"))
        .and_then(|text| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text).ok());
    let inherited: Option<Vec<&str>> = match settings.as_ref().map(|all| all.get("inherit_from")) {
        Some(None) => Some(Vec::new()),
        Some(Some(serde_yaml_ng::Value::String(path))) => Some(vec![path]),
        Some(Some(serde_yaml_ng::Value::Sequence(paths))) => {
            paths.iter().map(serde_yaml_ng::Value::as_str).collect()
        }
        _ => None,
    };
    let loads_code = settings.as_ref().is_none_or(|all| {
        ["inherit_gem", "plugins", "require"]
            .iter()
            .any(|key| all.get(key).is_some())
    });
    let Some(inherited) = inherited.filter(|paths| {
        !loads_code
            && !paths
                .iter()
                .any(|path| path.contains(['*', '?', '[', '{', ':']))
    }) else {
        _ = loaders.insert(config);
        return;
    };
    let dir = config.parent().unwrap_or_else(|| Path::new("."));
    for path in inherited {
        let inherited = dir.join(path);
        code_loaders(inherited.canonicalize().unwrap_or(inherited), seen, loaders);
    }
}

pub(crate) fn format_all(files: &[Source<'_>]) -> Results<Formatted> {
    let mut known = HashMap::new();
    let mut configs: HashMap<&Path, bool> = HashMap::new();
    let mut loaded: HashMap<&Path, BTreeSet<PathBuf>> = HashMap::new();
    let mut groups: BTreeMap<(Option<&Path>, BTreeSet<PathBuf>), Vec<usize>> = BTreeMap::new();
    for (index, (path, _)) in files.iter().enumerate() {
        let configured = nearest(path, &mut configs, |dir| dir.join(CONFIG).is_file());
        let loaders = configured.map_or_default(|dir| {
            loaded
                .entry(dir)
                .or_insert_with(|| {
                    let mut loaders = BTreeSet::new();
                    code_loaders(dir.join(CONFIG), &mut BTreeSet::new(), &mut loaders);
                    loaders
                })
                .clone()
        });
        groups
            .entry((nearest(path, &mut known, is_project), loaders))
            .or_default()
            .push(index);
    }
    let groups: Vec<(Vec<usize>, OnceLock<ConfigError>)> = groups
        .into_values()
        .map(|group| (group, OnceLock::new()))
        .collect();
    let chunks: Vec<(&[usize], &OnceLock<ConfigError>)> = groups
        .iter()
        .flat_map(|(group, refused)| {
            let share = group.len().div_ceil(rayon::current_num_threads());
            group
                .chunks(share.clamp(1, BATCH))
                .map(move |chunk| (chunk, refused))
        })
        .collect();
    let formatted: Vec<_> = chunks
        .into_par_iter()
        .flat_map_iter(|(chunk, refused)| {
            let sources: Vec<Source<'_>> = chunk
                .iter()
                .filter_map(|index| files.get(*index).copied())
                .collect();
            let known = refused
                .get()
                .filter(|error| sources.iter().all(|(path, _)| governs(&error.path, path)));
            let results = known.map_or_else(
                || format_chunk(&sources),
                |error| sources.iter().map(|_| Err(error.clone().into())).collect(),
            );
            if let Some(Err(error)) = results.first()
                && let Some(error) = error.downcast_ref::<ConfigError>()
            {
                drop(refused.set(error.clone()));
            }
            chunk.iter().copied().zip(results)
        })
        .collect();
    let mut results: Vec<_> = files
        .iter()
        .map(|_| Err(anyhow!("the formatter returned no result")))
        .collect();
    for (index, result) in formatted {
        if let Some(slot) = results.get_mut(index) {
            *slot = result;
        }
    }
    results
}

fn governs(config: &Path, path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join(".rubocop.yml"))
        .find(|found| found.is_file())
        .is_some_and(|found| found == config)
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Text(Option<String>),
    Settled(String),
    TimedOut(bool),
    Broken(String),
    Refused { config: PathBuf, reason: String },
}

fn format_chunk(files: &[Source<'_>]) -> Results<Formatted> {
    let format = |path: &Path, text: &str| format(path, text).map(Formatted::from);
    let mut results = Vec::with_capacity(files.len());
    while let Some(rest) = files.get(results.len()..).filter(|rest| !rest.is_empty()) {
        let answers = together(rest);
        if answers.is_empty() {
            results.par_extend(rest.par_iter().map(|(path, text)| format(path, text)));
            break;
        }
        let died =
            answers.len() < rest.len() && !matches!(answers.last(), Some(Answer::TimedOut(_)));
        results.par_extend(
            answers
                .into_par_iter()
                .zip(rest)
                .map(|(answer, (path, text))| match answer {
                    Answer::Text(Some(printed)) => Ok(undo_text_mode(printed).into()),
                    Answer::Settled(printed) => Ok(Formatted {
                        text: undo_text_mode(printed),
                        settled: true,
                        passes: 1,
                    }),
                    Answer::Text(None) => format(path, text),
                    Answer::TimedOut(_) => Err(timed_out()),
                    Answer::Broken(error) => Err(syntax_error(&error)),
                    Answer::Refused { config, reason } => Err(refusal(config, reason).into()),
                }),
        );
        if died && let Some((path, text)) = files.get(results.len()) {
            results.push(format(path, text));
        }
    }
    results
}

fn timed_out() -> anyhow::Error {
    let program = rubocop().map_or_else(|| Path::new("rubocop"), PathBuf::as_path);
    crate::child::Limits::per_file(1).timed_out(program)
}

fn refusal(config: PathBuf, reason: String) -> ConfigError {
    let config = if cfg!(windows) {
        PathBuf::from(config.to_string_lossy().replace('/', "\\"))
    } else {
        config
    };
    let reason = match config.parent().and_then(bundle_hint) {
        Some(hint) => format!("{hint}\n{reason}"),
        None => reason,
    };
    ConfigError::new(config, reason)
}

fn locked_version(dir: &Path) -> Option<String> {
    let lock = dir.ancestors().find_map(lockfile)?;
    version_in(&lock)
}

pub(super) fn lockfile(dir: &Path) -> Option<String> {
    ["Gemfile.lock", "gems.locked"]
        .iter()
        .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())
}

pub(super) fn version_in(lock: &str) -> Option<String> {
    lock.lines().find_map(|line| {
        let version = line.strip_prefix("    rubocop (")?.strip_suffix(')')?;
        Some(version.to_owned())
    })
}

pub(super) fn bundle_hint(dir: &Path) -> Option<String> {
    if std::env::var_os("BUNDLE_GEMFILE").is_some() {
        return None;
    }
    let version = locked_version(dir)?;
    Some(format!(
        "this project is locked to RuboCop {version}, which `bundle exec rasp` runs"
    ))
}

fn after_new_cops(stderr: &str) -> &str {
    let after = stderr.split_once("rubocop/versioning.html");
    let told = after.map_or(stderr, |(_, after)| after);
    let raised = told.split_once("(report_on_exception is true):");
    raised.map_or(told, |(_, raised)| raised).trim()
}

fn failure(root: &Path, output: &Output) -> String {
    let hint = bundle_hint(root).map_or_default(|hint| format!(" ({hint})"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let reason = match after_new_cops(&stderr) {
        told if !told.is_empty() && told.len() < stderr.trim().len() => {
            super::message::message(told)
        }
        _ => super::reason(output),
    };
    format!("failed{hint}: {reason}")
}

fn together(files: &[Source<'_>]) -> Vec<Answer> {
    let answers = || {
        let dir = tempfile::tempdir().ok()?;
        ask(files, dir.path())?;
        std::fs::read_to_string(dir.path().join("answers")).ok()
    };
    answers()
        .unwrap_or_default()
        .lines()
        .map_while(|answer| serde_json::from_str(answer).ok())
        .collect()
}

fn ask(files: &[Source<'_>], dir: &Path) -> Option<()> {
    let (first, _) = files.first()?;
    let sources: Vec<(&str, &str, &str, String)> = files
        .iter()
        .map(|(path, text)| {
            let dir = run_folder(path);
            Some((path.to_str()?, *text, dir.to_str()?, name_from(dir, path)))
        })
        .collect::<Option<_>>()?;
    let seconds = crate::child::Limits::per_file(1).seconds();
    let request = serde_json::json!({ "seconds": seconds, "files": sources }).to_string();
    let driver = dir.join("batch.rb");
    std::fs::write(&driver, DRIVER).ok()?;
    let args = [
        "--require".to_owned(),
        driver.to_str()?.to_owned(),
        "--version".to_owned(),
    ];
    let limits = crate::child::Limits::per_file(2);
    drop(run_correction(
        &args,
        Some(&request),
        run_folder(first),
        limits,
    ));
    Some(())
}

const KEEP_LITERALS: &str = concat!(
    include_str!("rubocop_options.rb"),
    include_str!("rubocop_literals.rb")
);

fn run_correction(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let own = tempfile::tempdir()?;
    let script = own.path().join("literals.rb");
    std::fs::write(&script, KEEP_LITERALS)?;
    let mut guarded = vec!["--require".to_owned(), script.display().to_string()];
    if asks_for_a_server(dir) {
        guarded.push("--no-server".to_owned());
    }
    guarded.extend_from_slice(args);
    let no_server = [("RUBOCOP_CACHE_ROOT", own.path())];
    run(&guarded, stdin, dir, &no_server, limits)
}

#[derive(Deserialize)]
struct Report {
    files: Vec<FileReport>,
    #[serde(default)]
    summary: Option<Summary>,
}

#[derive(Deserialize)]
struct Summary {
    #[serde(rename = "target_file_count")]
    target: usize,
    #[serde(rename = "inspected_file_count")]
    inspected: usize,
}

const COP_ERROR: &str = "An error occurred while ";

type Crashes = BTreeMap<String, BTreeSet<String>>;

fn crashes(stderr: &str, root: &Path, dir: &Path) -> Crashes {
    let mut crashes = Crashes::new();
    for line in stderr.lines() {
        let told = line
            .split_once(COP_ERROR)
            .and_then(|(_, crash)| crash.split_once(" cop was inspecting "));
        if let Some((cop, place)) = told {
            let file = crate::engine::relative(root, &dir.join(crashed_file(place)));
            _ = crashes.entry(cop.to_owned()).or_default().insert(file);
        }
    }
    crashes
}

fn endless(stderr: &str) -> Vec<(&str, String)> {
    let told = stderr.lines().filter_map(|line| {
        let (_, loop_) = line.split_once("Infinite loop detected in ")?;
        let (path, cops) = loop_.rsplit_once(" and caused by ")?;
        let cops = cops.split('\u{1b}').next()?;
        let cops: BTreeSet<&str> = cops
            .split(" -> ")
            .flat_map(|cops| cops.split(", "))
            .collect();
        Some((path, cops.into_iter().collect::<Vec<_>>().join(" and ")))
    });
    told.collect()
}

fn crashed_file(place: &str) -> &str {
    let place = place.split('\u{1b}').next().unwrap_or(place);
    let mut file = place.strip_suffix('.').unwrap_or(place);
    for _ in 0..2 {
        match file.rsplit_once(':') {
            Some((before, number)) if number.parse::<usize>().is_ok() => file = before,
            _ => break,
        }
    }
    file
}

const SHOWN: usize = 20;

fn first_of(files: &BTreeSet<String>) -> String {
    let shown: Vec<&str> = files.iter().take(SHOWN).map(String::as_str).collect();
    match files.len() - shown.len() {
        0 => shown.join(", "),
        1 => format!("{} and 1 more file", shown.join(", ")),
        more => format!("{} and {more} more files", shown.join(", ")),
    }
}

#[derive(Deserialize)]
struct FileReport {
    path: String,
    offenses: Vec<Offense>,
}

#[derive(Deserialize)]
struct Offense {
    severity: String,
    message: String,
    cop_name: String,
    location: Location,
}

#[derive(Deserialize)]
struct Location {
    start_line: usize,
    start_column: usize,
    last_line: usize,
    last_column: usize,
}

fn argument(root: &Path, file: &Path) -> String {
    let path = crate::engine::relative(root, file);
    escaped(if path.starts_with('-') {
        format!("./{path}")
    } else {
        path
    })
}

fn escaped(path: String) -> String {
    if !path.contains('*') {
        return path;
    }
    let special = |c: &char| r"*?[]{}\".contains(*c);
    path.chars()
        .flat_map(|c| special(&c).then_some('\\').into_iter().chain([c]))
        .collect()
}

pub(crate) fn other_encoding(text: &[u8]) -> Option<String> {
    if text.is_ascii() {
        return None;
    }
    text.split(|byte| *byte == b'\n').take(2).find_map(|line| {
        let line = String::from_utf8_lossy(line).to_ascii_lowercase();
        let comment = line.trim_start_matches('\u{feff}').trim_start();
        let named = comment.strip_prefix('#')?.split("coding").skip(1);
        named
            .filter_map(|named| named.trim_start().strip_prefix([':', '=']))
            .map(|named| {
                let end = |c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c));
                named.trim_start().split(end).next().unwrap_or_default()
            })
            .find(|name| {
                !(name.is_empty() || name.starts_with("utf-8") || name.starts_with("utf8"))
            })
            .map(str::to_owned)
    })
}

fn like_before(before: &[u8], after: &[u8]) -> Vec<u8> {
    let crlf = |bytes: &[u8]| bytes.windows(2).any(|pair| pair == b"\r\n");
    let Ok(text) = std::str::from_utf8(after) else {
        return after.to_vec();
    };
    let mut text = text.to_owned();
    if cfg!(windows) && !crlf(before) {
        text = undo_text_mode(text);
    }
    if let Ok(before) = std::str::from_utf8(before) {
        text = super::ruby::with_data(before, text);
    }
    text.into_bytes()
}

type Texts = HashMap<PathBuf, (PathBuf, Vec<u8>)>;

fn corrected(report: &Path, texts: &mut Texts) -> Result<Corrected> {
    let report = std::fs::read(report)?;
    let (path, text) = memchr::memchr(b'\n', &report)
        .and_then(|end| report.split_at_checked(end))
        .context("RuboCop kept a correction without its path")?;
    let path: PathBuf = serde_json::from_slice(path)?;
    let (path, before) = std::fs::canonicalize(&path)
        .ok()
        .and_then(|found| texts.remove(&found))
        .with_context(|| format!("RuboCop corrected another file: {}", path.display()))?;
    let after = like_before(&before, text.get(1..).unwrap_or_default());
    let read = |text| std::str::from_utf8(text).ok();
    if let (Some(before), Some(after)) = (read(&before), read(&after))
        && super::ruby::loses_data(before, after)
    {
        bail!(
            "{} was not fixed, because RuboCop would change the data below __END__",
            path.display()
        );
    }
    Ok(Corrected {
        path,
        before,
        after,
    })
}

const CORRECTIONS: &str = include_str!("rubocop_corrections.rb");

fn autocorrect(root: &Path, folder: &Path, files: &[PathBuf], fixed: &mut Fixed) -> Result<()> {
    let dir = crate::child::private_temp_folder()?;
    let script = dir.path().join("corrections.rb");
    let reports = dir.path().join("corrected");
    std::fs::write(&script, CORRECTIONS)?;
    std::fs::create_dir_all(&reports)?;
    let mut args = vec![
        "--require".to_owned(),
        script.display().to_string(),
        "--autocorrect".to_owned(),
        "--force-exclusion".to_owned(),
        "--format=quiet".to_owned(),
    ];
    args.extend(files.iter().map(|p| argument(folder, p)));
    let limits = crate::child::Limits::per_file(files.len());
    let mut texts: Texts = files
        .iter()
        .filter_map(|file| {
            let text = std::fs::read(file).ok()?;
            Some((std::fs::canonicalize(file).ok()?, (file.clone(), text)))
        })
        .collect();
    let output = run_correction(&args, None, folder, limits)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let endless: HashMap<PathBuf, String> = endless(&stderr)
        .into_iter()
        .filter_map(|(path, cops)| Some((std::fs::canonicalize(folder.join(path)).ok()?, cops)))
        .collect();
    for (path, cops) in &endless {
        let path = texts.get(path).map_or(path, |(path, _)| path);
        fixed.note(format!(
            "{}: left unchanged, because the corrections of {cops} undo each other",
            crate::engine::relative(root, path)
        ));
    }
    let is_endless =
        |path: &Path| std::fs::canonicalize(path).is_ok_and(|path| endless.contains_key(&path));
    let mut corrections = Vec::new();
    for report in std::fs::read_dir(&reports)? {
        let report = report?.path();
        if report.extension().is_none() {
            match corrected(&report, &mut texts) {
                Ok(correction) => match other_encoding(&correction.before) {
                    Some(encoding) => fixed.note(format!(
                        "{} was not fixed, because it is written in {encoding} and RuboCop would save it as UTF-8",
                        crate::engine::relative(root, &correction.path)
                    )),
                    None if is_endless(&correction.path) => {}
                    None => corrections.push(correction),
                },
                Err(error) => fixed.fail(error),
            }
        }
    }
    fixed.save(corrections);
    for (path, before) in texts.into_values() {
        if std::fs::read(&path).is_ok_and(|now| now != before) {
            fixed.fail(anyhow::Error::new(
                FileFailure {
                    tool: "rubocop",
                    path: crate::engine::relative(root, &path),
                    reason: "RuboCop wrote this file itself instead of handing its fix to rasp, so it was not saved in one step; update RuboCop".to_owned(),
                },
            ));
        }
    }
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("rubocop --autocorrect {}", failure(folder, &output));
    }
    Ok(())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<Fixed> {
    let mut fixed = Fixed::default();
    let mut errors = Vec::new();
    for (dir, files) in by_project(root, files) {
        for chunk in files.chunks(256) {
            errors.extend(autocorrect(root, dir, chunk, &mut fixed).err());
        }
    }
    if fixed.files == 0 && fixed.failures.is_empty() && !errors.is_empty() {
        return Err(errors.swap_remove(0));
    }
    fixed.failures.extend(errors);
    Ok(fixed)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let projects = by_project(root, files);
    let chunks: Vec<(&Path, Vec<String>)> = projects
        .iter()
        .flat_map(|(dir, files)| {
            let names = files.iter().map(|file| argument(dir, file)).collect();
            batches::within_args(names, MOST_LINTED)
                .into_iter()
                .map(|chunk| (*dir, chunk))
        })
        .collect();
    let checked: Vec<Checked> = chunks
        .par_iter()
        .map(|(dir, chunk)| lint_chunk(root, dir, chunk))
        .collect::<Result<_>>()?;
    let mut linted = Linted::default();
    let mut crashes = Crashes::new();
    for chunk in checked {
        linted.found.extend(chunk.found);
        linted.skipped.extend(chunk.excluded);
        for (cop, files) in chunk.crashes {
            crashes.entry(cop).or_default().extend(files);
        }
    }
    let failures = crashes.into_iter().map(|(cop, files)| {
        let hint = if files.len() > SHOWN {
            format!("; `rubocop --only {cop}` shows them all")
        } else {
            String::new()
        };
        FileFailure {
            tool: "rubocop",
            path: first_of(&files),
            reason: format!("RuboCop itself failed in {cop}, so that cop did not finish{hint}"),
        }
    });
    linted.failed.extend(failures);
    Ok(linted)
}

const MOST_LINTED: usize = if cfg!(windows) { 256 } else { 8192 };

struct Checked {
    found: Vec<Found>,
    crashes: Crashes,
    excluded: Vec<Skipped>,
}

fn lint_chunk(root: &Path, dir: &Path, chunk: &[String]) -> Result<Checked> {
    let mut found = Vec::new();
    let mut excluded = Vec::new();
    let report = tempfile::NamedTempFile::new()?.into_temp_path();
    let mut args = vec![
        "--format=json".to_owned(),
        format!("--out={}", report.display()),
        "--force-exclusion".to_owned(),
    ];
    let own = asks_for_another_job(dir)
        .then(crate::child::private_temp_folder)
        .transpose()?;
    if let Some(own) = &own {
        let script = own.path().join("report.rb");
        std::fs::write(&script, ONLY_REPORT)?;
        args.extend(["--require".to_owned(), script.display().to_string()]);
        if asks_for_a_server(dir) {
            args.push("--no-server".to_owned());
        }
    }
    args.extend_from_slice(chunk);
    let cache = own.as_ref().map(|own| ("RUBOCOP_CACHE_ROOT", own.path()));
    let limits = crate::child::Limits::per_file(chunk.len());
    let output = run(&args, None, dir, cache.as_slice(), limits)?;
    let Ok(report) = serde_json::from_slice::<Report>(&std::fs::read(&report)?) else {
        bail!("rubocop {}", failure(dir, &output));
    };
    let failed = output.status.code().is_none_or(|code| code > 1);
    if let Some(Summary { target, inspected }) = report.summary {
        if failed && inspected == 0 {
            bail!("rubocop {}", failure(dir, &output));
        }
        if inspected < target {
            bail!(
                "rubocop stopped after {inspected} of {target} files, {}",
                failure(dir, &output)
            );
        }
        if target < chunk.len() {
            let name = |path: &str| crate::engine::relative(root, &dir.join(path));
            let read: HashSet<String> = report.files.iter().map(|file| name(&file.path)).collect();
            let left = chunk.iter().map(|path| name(path));
            excluded.extend(
                left.filter(|path| !read.contains(path))
                    .map(|path| Skipped::by_design(&path, LEFT_OUT)),
            );
        }
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let crashes = crashes(&stderr, root, dir);
    for file in report.files {
        let path = crate::engine::relative(root, &dir.join(&file.path));
        for offense in file.offenses {
            found.push(Found {
                rule: format!("rubocop/{}", offense.cop_name),
                severity: if matches!(offense.severity.as_str(), "fatal" | "error" | "warning") {
                    Severity::Error
                } else {
                    Severity::Warn
                },
                path: path.clone(),
                line: offense.location.start_line,
                column: offense.location.start_column,
                end_line: offense.location.last_line,
                end_column: offense.location.last_column,
                message: offense.message,
                fixes: Vec::new(),
            });
        }
    }
    Ok(Checked {
        found,
        crashes,
        excluded,
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rayon::prelude::*;

    use super::{
        Answer, argument, available, first_of, format, format_all, is_another_job, other_encoding,
        together,
    };

    const GOOD: &str = "def  f\nx   = 1\n  x\nend\n";

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn only_options_that_make_rubocop_do_something_else_are_found() {
        for option in [
            "-a",
            "-A",
            "-x",
            "-Da",
            "\\-A",
            "'-a'",
            "--auto",
            "--autocorrect",
            "--safe-a",
            "--diff",
            "--init",
            "-o x",
            "--out=x",
            "--regenerate-todo",
            "--format json\n--fix-layout",
        ] {
            assert!(is_another_job(option), "{option}");
        }
        for option in [
            "",
            "--display-cop-names",
            "--display-style-guide",
            "--disable-pending-cops",
            "--safe",
            "-D",
            "-rfoo/ax",
            "-c a.yml",
            "-ca.yml",
            "--color",
            "--config a.yml",
            "--parallel",
            "--format progress",
            "--only Style/AndOr",
            "--no-server",
        ] {
            assert!(!is_another_job(option), "{option}");
        }
    }

    #[test]
    fn a_long_list_of_files_is_cut_with_a_count() {
        let files = |count: usize| (0..count).map(|name| format!("{name:04}")).collect();
        assert_eq!(first_of(&files(3)), "0000, 0001, 0002");
        assert!(first_of(&files(20)).ends_with(", 0019"));
        assert!(first_of(&files(21)).ends_with(", 0019 and 1 more file"));
        assert!(first_of(&files(2031)).ends_with(", 0019 and 2011 more files"));
    }

    #[test]
    fn a_comment_can_name_another_encoding() {
        for (text, wanted) in [
            (
                &b"# encoding: iso-8859-1\nputs '\xe9'\n"[..],
                Some("iso-8859-1"),
            ),
            (
                b"#!/usr/bin/ruby\n# -*- coding: EUC-JP -*-\n'\xe9'",
                Some("euc-jp"),
            ),
            (b"\xef\xbb\xbf# coding=sjis\r\n'\xe9'", Some("sjis")),
            (b"# encoding: iso-8859-1\nputs 'e'\n", None),
            (b"# -*- coding: utf-8 -*-\n'\xc3\xa9'", None),
            (b"# Encoding: UTF-8-MAC\n'\xc3\xa9'", None),
            (
                b"# encoding: iso-8859-1 (M\xfcller)\n'\xe9'",
                Some("iso-8859-1"),
            ),
            (
                b"# file coding here, coding: iso-8859-1\n'\xe9'",
                Some("iso-8859-1"),
            ),
            (b"a\nb\n# coding: sjis\n'\xe9'", None),
            (b"'\xe9'", None),
        ] {
            assert_eq!(other_encoding(text).as_deref(), wanted, "{text:?}");
        }
    }

    #[test]
    fn a_name_is_passed_so_that_rubocop_does_not_read_it_as_an_option_or_a_pattern() {
        let root = Path::new("/project");
        for (name, wanted) in [
            ("lib/a.rb", "lib/a.rb"),
            ("-dash.rb", "./-dash.rb"),
            ("lib/-dash.rb", "lib/-dash.rb"),
            ("[id].rb", "[id].rb"),
            ("[g]lob*.rb", r"\[g\]lob\*.rb"),
        ] {
            assert_eq!(argument(root, &root.join(name)), wanted);
        }
    }

    #[test]
    fn a_batch_prints_what_each_file_prints_alone() {
        if !available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            ".rubocop.yml",
            "AllCops:\n  SuggestExtensions: false\n",
        );
        write(
            root,
            "wide/.rubocop.yml",
            "inherit_from: ../shared.yml\nrequire: ./cop.rb\n",
        );
        write(root, "shared.yml", "Layout/IndentationWidth:\n  Width: 6\n");
        write(root, "wide/cop.rb", "WIDE = true\n");
        write(root, "bad/.rubocop.yml", "Layout: [\n");
        let sources = [
            ("a.rb", GOOD),
            ("broken.rb", "def {{{\n"),
            ("empty.rb", ""),
            ("wide/b c.rb", GOOD),
            ("wide/deep/c.rb", GOOD),
            ("bad/d.rb", GOOD),
            ("bad/e.rb", GOOD),
            ("unicode.rb", "x  = \"\u{e9}\u{1f600}\"\n"),
            ("crlf.rb", "x  = 1\r\ny =  2\r\n"),
            ("Rakefile", GOOD),
        ];
        let paths: Vec<PathBuf> = sources.iter().map(|(name, _)| root.join(name)).collect();
        for path in &paths {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(sources)
            .map(|(path, (_, text))| (path.as_path(), text))
            .collect();
        let batched: Vec<Result<String, String>> = format_all(&files)
            .into_iter()
            .map(|result| {
                result
                    .map(|formatted| formatted.text)
                    .map_err(|error| error.to_string())
            })
            .collect();
        let alone: Vec<Result<String, String>> = files
            .par_iter()
            .map(|(path, text)| format(path, text).map_err(|error| error.to_string()))
            .collect();
        for (index, (batched, alone)) in batched.iter().zip(&alone).enumerate() {
            if (5..7).contains(&index) {
                assert!(batched.is_err() && alone.is_err());
            } else {
                assert_eq!(batched, alone);
            }
        }
        let lines = |index: usize| batched[index].as_ref().unwrap().replace("\r\n", "\n");
        assert_eq!(lines(0), "def f\n  x = 1\n  x\nend\n");
        assert_eq!(lines(3), "def f\n      x = 1\n      x\nend\n");
        assert_eq!(together(&files[..3]).len(), 3);
        let broken = together(&files[5..7]);
        assert_eq!(broken.len(), 2);
        let expected = root.join("bad/.rubocop.yml").canonicalize().unwrap();
        for answer in broken {
            assert!(
                matches!(answer, Answer::Refused { config, .. } if config.canonicalize().unwrap() == expected)
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_stream_is_not_read_to_look_for_a_script() {
        use std::os::fd::AsRawFd as _;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("task");
        std::fs::write(&script, "#!/usr/bin/env ruby\n").unwrap();
        let file = std::fs::File::open(&script).unwrap();
        let stream = PathBuf::from(format!("/dev/fd/{}", file.as_raw_fd()));
        assert!(crate::tools::ruby::is_script(&script));
        assert!(!crate::tools::ruby::is_script(&stream));
    }
}
