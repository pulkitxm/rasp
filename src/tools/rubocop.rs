use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use serde::Deserialize;

use self::partial::{Missing, Partial, Plugins, Why, lacks_a_gem};
use super::batches::{self, Formatted, Results, Source};
use super::lint_cache::Linted;
use super::tool_key::{Above, Key};
use super::{Corrected, FileFailure, Fixed, Found, Linter, Patience, Skipped};
use crate::cache::Later;
use crate::diagnostic::Severity;
use crate::fmt::discover::ConfigError;
use crate::style::plural;

pub(super) mod code;
mod partial;

fn rubocop() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            if let Some(path) = crate::variables::path("RASP_RUBOCOP") {
                return Some(anywhere(path));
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
    if std::env::var("RUBOCOP_OPTS").is_ok_and(|options| loads_more(&options)) {
        return None;
    }
    let rubocop = rubocop()?;
    key.binary(rubocop)?;
    let mut later = Later::from_now();
    let own = crate::crash::folder().ok()?;
    let script = own.path().join("list.rb");
    keep_script(&script, LIST_GEMS).ok()?;
    let mut known = HashMap::new();
    let folders = files
        .iter()
        .filter_map(|file| nearest(file, &mut known, |dir| holds(dir, &VERSIONS)))
        .filter(|dir| dir.starts_with(root));
    let folders: BTreeSet<&Path> = folders.filter(|dir| *dir != root).collect();
    if crate::project_code::is_refused()
        && folders
            .iter()
            .chain([&root])
            .any(|dir| loads_more(&options(dir)))
    {
        return None;
    }
    let gems = |dir: &Path| {
        let mut command = Command::new(rubocop);
        _ = command.arg("--require").arg(&script).arg("--version");
        if asks_for_a_server(dir) {
            _ = command.arg("--no-server");
        }
        _ = command.env("RUBOCOP_CACHE_ROOT", own.path());
        super::tool_key::answer(command.current_dir(dunce::simplified(dir)))
    };
    let (here, below): (_, Vec<_>) = rayon::join(
        || gems(root),
        || folders.par_iter().map(|dir| gems(dir)).collect(),
    );
    let told = below.iter().chain(std::iter::once(&here)).flatten();
    let places: BTreeSet<PathBuf> = told
        .flat_map(|told| told.lines())
        .filter_map(|line| Some(PathBuf::from(line.strip_prefix("in ")?)))
        .filter(|path| path.is_absolute())
        .collect();
    for path in places {
        if !later.held(&path) {
            return None;
        }
        key.watch(if path.ends_with("*") {
            path.with_file_name("")
        } else {
            path
        });
    }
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
    crate::variables::given("RASP_RUBOCOP").is_some()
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

fn keep_script(place: &Path, text: &str) -> std::io::Result<()> {
    rasp_write::once_a_file_is_free(|| std::fs::write(place, text))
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
        .current_dir(dunce::simplified(dir));
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, "rubocop", rubocop))
}

fn options(dir: &Path) -> String {
    let set = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
    let file = Some(dir.join(".rubocop")).filter(|file| rasp_write::is_there(file));
    let written = file.and_then(|file| rasp_write::own_text(&file));
    let written = written.unwrap_or_default();
    format!("{set}\n{written}")
}

fn asks_for_a_server(dir: &Path) -> bool {
    options(dir).contains("--server")
}

const ONLY_REPORT: &str = concat!(
    include_str!("rubocop_options.rb"),
    include_str!("rubocop_report.rb"),
    include_str!("rubocop_reads_only.rb")
);

const OTHER_JOBS: [&str; 20] = [
    "--auto-correct",
    "--auto-correct-all",
    "--auto-gen-config",
    "--autocorrect",
    "--autocorrect-all",
    "--diff",
    "--disable-uncorrectable",
    "--display-only-correctable",
    "--display-only-fail-level-offenses",
    "--display-only-failed",
    "--display-only-safe-correctable",
    "--fail-fast",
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
                .any(|c| "aAFLox".contains(c))
        })
    })
}

pub(crate) fn options_load_more(path: &Path, text: &[u8]) -> bool {
    path.file_name().is_some_and(|name| name == ".rubocop")
        && loads_more(&String::from_utf8_lossy(text))
}

fn loads_more(options: &str) -> bool {
    let plain = options.replace(['\'', '"', '\\'], "");
    plain.split_whitespace().any(|option| {
        if option.starts_with("--") {
            let name = option.split('=').next().unwrap_or(option);
            return name.len() > 2
                && ["--require", "--config", "--plugin"]
                    .iter()
                    .any(|loads| loads.starts_with(name));
        }
        option.strip_prefix('-').is_some_and(|short| {
            let mut letters = short.chars().take_while(|c| !"Cfos".contains(*c));
            letters.any(|c| "rc".contains(c))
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
    names
        .iter()
        .any(|name| rasp_write::is_there(&dir.join(name)))
}

fn configs_above(path: &Path) -> impl Iterator<Item = PathBuf> {
    path.ancestors()
        .skip(1)
        .take_while(|dir| !is_home(dir))
        .flat_map(|dir| CONFIGS.iter().chain([&STANDARD]).map(|name| dir.join(name)))
        .filter(|config| rasp_write::is_there(config))
}

pub(super) fn unreadable_config(path: &Path, run_folder: &Path) -> Option<PathBuf> {
    let last_with = |name| {
        let folders = run_folder.ancestors();
        folders
            .filter(|dir| rasp_write::is_there(&dir.join(name)))
            .last()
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

const ASK_FOR_EXCLUDES: &str = include_str!("rubocop_excluded.rb");

pub(super) fn excluded(dir: &Path, files: &[PathBuf], ignores_parents: bool) -> Result<Vec<bool>> {
    let own = crate::crash::folder()?;
    let script = own.path().join("excluded.rb");
    keep_script(&script, ASK_FOR_EXCLUDES)?;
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
    let cache = crate::variables::path("RUBOCOP_CACHE_ROOT");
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
    let Ok(answer) = rasp_write::read(&own.path().join("excluded")) else {
        bail!("rubocop {}", failure(dir, &output));
    };
    let excluded: Vec<bool> = serde_json::from_slice(&answer)?;
    if excluded.len() != files.len() {
        bail!("RuboCop did not say for every file whether it is excluded");
    }
    Ok(excluded)
}

type Chunk<'a> = (&'a Path, Vec<&'a PathBuf>);

fn chunks<'a>(root: &'a Path, files: &'a [PathBuf], most: usize) -> Vec<Chunk<'a>> {
    let mut projects: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    for file in files {
        projects
            .entry(project_folder(root, file))
            .or_default()
            .push(file);
    }
    projects
        .into_iter()
        .flat_map(|(dir, files)| {
            let (huge, others): (Vec<_>, Vec<_>) =
                files.into_iter().partition(|file| is_huge(file));
            let alone = huge.into_iter().map(|file| vec![file]);
            let together = (!others.is_empty()).then_some(others);
            alone.chain(together).map(move |files| (dir, files))
        })
        .flat_map(|(dir, files)| {
            let names = files.iter().map(|file| argument(dir, file)).collect();
            let mut left = files.into_iter();
            batches::within_args(names, most)
                .into_iter()
                .map(|names| (dir, left.by_ref().take(names.len()).collect()))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    format_from(run_folder(path), path, text)
}

pub(super) fn format_from(dir: &Path, path: &Path, text: &str) -> Result<String> {
    if other_encoding(text.as_bytes()).is_some() {
        return Ok(text.to_owned());
    }
    let mut result = [format_alone(dir, path, text, Plugins::All).map(Formatted::from)];
    retry_without_gems(&[(path, text)], &mut result);
    let [result] = result;
    result.map(|formatted| formatted.text)
}

fn format_alone(dir: &Path, path: &Path, text: &str, plugins: Plugins) -> Result<String> {
    let name = name_from(dir, path);
    if name.contains('*') && !rasp_write::exists(path) {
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
    let limits = crate::child::Limits::per_file(1);
    let partial = plugins.partial()?;
    let own = crate::crash::folder()?;
    let output = run_correction(&args, Some(text), dir, partial.as_ref(), limits, own.path())?;
    let told = String::from_utf8_lossy(&output.stderr);
    let noted = told
        .lines()
        .find_map(|line| line.strip_prefix(SYNTAX_ERROR));
    let lacks = lacks_a_gem(&told);
    if output.status.code().is_none_or(|code| code > 1) && (noted.is_none() || lacks.is_some()) {
        let reason = lacks.map_or_else(
            || super::reason(&output),
            |marker| super::reason_from(&output, marker),
        );
        bail!("{reason}");
    }
    let missing = partial.as_ref().and_then(Partial::missing);
    if let Some(reason) = missing.and_then(|missing| missing.unformatted()) {
        bail!("{reason}");
    }
    if let Some(error) = noted {
        return Err(syntax_error(error));
    }
    if !told.lines().any(|line| line == BEFORE_THE_SOURCE) {
        bail!("{}", super::reason(&output));
    }
    Ok(undo_text_mode(String::from_utf8(output.stdout)?))
}

pub(super) fn leaves_out(path: &Path) -> bool {
    matches!(
        answers(&[(path, "")], Plugins::All, true).as_slice(),
        [Answer::LeftOut(true)]
    )
}

const BEFORE_THE_SOURCE: &str = "====================";
fn retry_without_gems(files: &[Source<'_>], results: &mut [Result<Formatted>]) {
    let mut refused: BTreeMap<&Path, Vec<usize>> = BTreeMap::new();
    for (index, (result, (path, _))) in results.iter().zip(files).enumerate() {
        if let Err(error) = result
            && lacks_a_gem(&error.to_string()).is_some()
        {
            refused.entry(run_folder(path)).or_default().push(index);
        }
    }
    let chunks: Vec<&[usize]> = refused
        .values()
        .flat_map(|indexes| {
            let share = indexes.len().div_ceil(rayon::current_num_threads());
            indexes.chunks(share.clamp(1, BATCH))
        })
        .collect();
    let formatted: Vec<_> = chunks
        .into_par_iter()
        .map(|chunk| {
            let sources: Vec<Source<'_>> = chunk
                .iter()
                .filter_map(|index| files.get(*index).copied())
                .collect();
            (chunk, format_chunk(&sources, Plugins::Installed))
        })
        .collect();
    for (chunk, retried) in formatted {
        for (index, retried) in chunk.iter().zip(retried) {
            if let Some(slot) = results.get_mut(*index) {
                *slot = retried;
            }
        }
    }
}

const SYNTAX_ERROR: &str = "rasp-syntax-error: ";

#[derive(Debug)]
pub(crate) struct Unparsable(String);

impl std::fmt::Display for Unparsable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "rubocop cannot parse it: {}", self.0)
    }
}

impl std::error::Error for Unparsable {}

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
        return anyhow!("{CRASHED}{cop}, so that cop did not finish");
    }
    if let Some(cops) = error.strip_prefix("looped: ") {
        return anyhow!("RuboCop never finishes correcting it, because of {cops}");
    }
    Unparsable(error.to_owned()).into()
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
    PROJECT
        .iter()
        .any(|name| rasp_write::is_there(&dir.join(name)))
        || !gemspecs(dir).is_empty()
}

fn gemspecs(dir: &Path) -> Vec<PathBuf> {
    rasp_write::folder_if_allowed(dir)
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|path| path.extension().is_some_and(|ext| ext == "gemspec"))
        .collect()
}

pub(crate) fn gemspecs_above(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    Above::the(files)
        .dirs
        .iter()
        .flat_map(|dir| gemspecs(dir))
        .collect()
}

pub(crate) fn gemspec_places(files: &[PathBuf]) -> Vec<PathBuf> {
    Above::the(files)
        .dirs
        .iter()
        .map(|dir| dir.join("*.gemspec"))
        .collect()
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
    let settings = rasp_write::own_text(&config)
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
        code_loaders(
            rasp_write::canonicalize(&inherited).unwrap_or(inherited),
            seen,
            loaders,
        );
    }
}

pub(crate) fn format_all(files: &[Source<'_>]) -> Results<Formatted> {
    let mut known = HashMap::new();
    let mut configs: HashMap<&Path, bool> = HashMap::new();
    let mut loaded: HashMap<&Path, BTreeSet<PathBuf>> = HashMap::new();
    let mut groups: BTreeMap<(Option<&Path>, BTreeSet<PathBuf>), Vec<usize>> = BTreeMap::new();
    for (index, (path, _)) in files.iter().enumerate() {
        let configured = nearest(path, &mut configs, |dir| {
            rasp_write::is_there(&dir.join(CONFIG))
        });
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
    let size = |index: usize| files.get(index).map_or(0, |(_, text)| text.len());
    let chunks: Vec<(Vec<usize>, &OnceLock<ConfigError>)> = groups
        .iter()
        .flat_map(|(group, refused)| {
            let share = group.len().div_ceil(rayon::current_num_threads());
            dealt(group, share.clamp(1, BATCH), size)
                .into_iter()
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
                || format_chunk(&sources, Plugins::All),
                |error| sources.iter().map(|_| Err(error.clone().into())).collect(),
            );
            if let Some(Err(error)) = results.first()
                && let Some(error) = error.downcast_ref::<ConfigError>()
            {
                drop(refused.set(error.clone()));
            }
            chunk.into_iter().zip(results)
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
    retry_without_gems(files, &mut results);
    results
}

fn dealt(group: &[usize], most: usize, size: impl Fn(usize) -> usize) -> Vec<Vec<usize>> {
    let mut largest_first = group.to_vec();
    largest_first.sort_by_cached_key(|index| Reverse(size(*index)));
    let count = group.len().div_ceil(most);
    (0..count)
        .map(|first| {
            largest_first
                .iter()
                .skip(first)
                .step_by(count)
                .copied()
                .collect()
        })
        .collect()
}

fn governs(config: &Path, path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join(CONFIG))
        .find(|found| rasp_write::is_file(found))
        .is_some_and(|found| found == config)
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
struct Refusal {
    config: PathBuf,
    #[serde(default)]
    reason: String,
    missing: Option<Missing>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Text(Option<String>),
    Settled(String),
    TimedOut(bool),
    Broken(String),
    Overspent(bool),
    LeftOut(bool),
    Refused(Refusal),
}

fn format_chunk(files: &[Source<'_>], plugins: Plugins) -> Results<Formatted> {
    let alone = |path: &Path, text: &str| {
        format_alone(run_folder(path), path, text, plugins).map(Formatted::from)
    };
    let mut results = Vec::with_capacity(files.len());
    while let Some(rest) = files.get(results.len()..).filter(|rest| !rest.is_empty()) {
        let answers = together(rest, plugins);
        if answers.is_empty() {
            results.par_extend(rest.par_iter().map(|(path, text)| alone(path, text)));
            break;
        }
        let died = answers.len() < rest.len()
            && !matches!(
                answers.last(),
                Some(Answer::TimedOut(_) | Answer::Overspent(_))
            );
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
                    Answer::Text(None) | Answer::LeftOut(_) => alone(path, text),
                    Answer::TimedOut(_) => Err(stopped(crate::child::Limits::timed_out)),
                    Answer::Overspent(_) => Err(stopped(crate::child::Limits::overspent)),
                    Answer::Broken(error) => Err(syntax_error(&error)),
                    Answer::Refused(refused) => Err(refused.error().into()),
                }),
        );
        if died && let Some((path, text)) = files.get(results.len()) {
            results.push(alone(path, text));
        }
    }
    results
}

fn stopped(reason: fn(crate::child::Limits, &Path) -> anyhow::Error) -> anyhow::Error {
    let program = rubocop().map_or_else(|| Path::new("rubocop"), PathBuf::as_path);
    reason(crate::child::Limits::per_file(1), program)
}

impl Refusal {
    fn error(self) -> ConfigError {
        let config = if cfg!(windows) {
            PathBuf::from(self.config.to_string_lossy().replace('/', "\\"))
        } else {
            self.config
        };
        let missing = self.missing.and_then(|missing| missing.unformatted());
        let reason = missing.unwrap_or(self.reason);
        let reason = match config.parent().and_then(bundle_hint) {
            Some(hint) => format!("{hint}\n{reason}"),
            None => reason,
        };
        ConfigError::new(config, reason)
    }
}

fn locked_version(dir: &Path) -> Option<String> {
    let lock = dir.ancestors().find_map(lockfile)?;
    version_in(&lock)
}

pub(super) fn lockfile(dir: &Path) -> Option<String> {
    ["Gemfile.lock", "gems.locked"]
        .iter()
        .find_map(|name| rasp_write::own_text(&dir.join(name)))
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

fn together(files: &[Source<'_>], plugins: Plugins) -> Vec<Answer> {
    answers(files, plugins, false)
}

fn answers(files: &[Source<'_>], plugins: Plugins, only_asks: bool) -> Vec<Answer> {
    let answers = || {
        let dir = crate::crash::folder().ok()?;
        ask(files, only_asks, dir.path(), plugins)?;
        rasp_write::read_to_string(&dir.path().join("answers")).ok()
    };
    answers()
        .unwrap_or_default()
        .lines()
        .map_while(|answer| serde_json::from_str(answer).ok())
        .collect()
}

fn ask(files: &[Source<'_>], only_asks: bool, dir: &Path, plugins: Plugins) -> Option<()> {
    let partial = plugins.partial().ok()?;
    let (first, _) = files.first()?;
    let sources: Vec<(&str, &str, &str, String)> = files
        .iter()
        .map(|(path, text)| {
            let path = dunce::simplified(path);
            let dir = run_folder(path);
            Some((path.to_str()?, *text, dir.to_str()?, name_from(dir, path)))
        })
        .collect::<Option<_>>()?;
    let seconds = crate::child::Limits::per_file(1).seconds();
    let request =
        serde_json::json!({ "seconds": seconds, "files": sources, "asks": only_asks }).to_string();
    let driver = dir.join("batch.rb");
    keep_script(&driver, DRIVER).ok()?;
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
        partial.as_ref(),
        limits,
        dir,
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
    partial: Option<&Partial>,
    limits: crate::child::Limits,
    own: &Path,
) -> Result<Output> {
    let script = own.join("literals.rb");
    keep_script(&script, KEEP_LITERALS)?;
    let mut guarded = vec!["--require".to_owned(), script.display().to_string()];
    guarded.extend(partial.into_iter().flat_map(Partial::arguments));
    if asks_for_a_server(dir) {
        guarded.push("--no-server".to_owned());
    }
    guarded.extend_from_slice(args);
    run(&guarded, stdin, dir, &[("RUBOCOP_CACHE_ROOT", own)], limits)
}

#[derive(Deserialize)]
struct Report {
    files: Vec<FileReport>,
    summary: Option<Summary>,
}

#[derive(Clone, Copy, Deserialize)]
struct Summary {
    #[serde(rename = "target_file_count")]
    target: usize,
    #[serde(rename = "inspected_file_count")]
    inspected: usize,
}

impl Report {
    fn summary(&self) -> Summary {
        self.summary.unwrap_or(Summary {
            target: self.files.len(),
            inspected: self.files.len(),
        })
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
    #[serde(default)]
    correctable: bool,
    #[serde(default)]
    corrected: bool,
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
    escaped(super::argument(&crate::engine::relative(root, file)))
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

fn corrected(
    report: &Path,
    texts: &mut Texts,
    solved: &HashMap<PathBuf, usize>,
) -> Result<Corrected> {
    let report = rasp_write::read(report)?;
    let (path, text) = memchr::memchr(b'\n', &report)
        .and_then(|end| report.split_at_checked(end))
        .context("RuboCop kept a correction without its path")?;
    let path: PathBuf = serde_json::from_slice(path)?;
    let (problems, (path, before)) = rasp_write::canonicalize(&path)
        .ok()
        .and_then(|found| Some((solved.get(&found).copied(), texts.remove(&found)?)))
        .with_context(|| format!("RuboCop corrected another file: {}", path.display()))?;
    let _working = rasp_crash::working("rubocop", &path);
    let after = like_before(&before, text.get(1..).unwrap_or_default());
    Ok(Corrected {
        problems: problems.unwrap_or_default(),
        path,
        before,
        after,
    })
}

#[derive(Debug)]
struct WroteItself {
    path: String,
}

impl std::fmt::Display for WroteItself {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "RuboCop wrote {} itself instead of handing its fix to rasp, so it was not saved in one step; update RuboCop",
            self.path
        )
    }
}

impl std::error::Error for WroteItself {}

const CRASHED: &str = "RuboCop itself failed in ";
const AUTOCORRECT: &str = "rubocop --autocorrect ";
const COP_ERROR: &str = "An error occurred while ";

pub(super) fn tells(lint_failure: &str, fix_failure: &anyhow::Error) -> bool {
    let fix_failure = format!("{fix_failure:#}");
    let reason = fix_failure
        .strip_prefix(AUTOCORRECT)
        .unwrap_or(&fix_failure);
    let crashed = reason
        .split_once(COP_ERROR)
        .and_then(|(_, crash)| crash.split_once(" cop was inspecting "))
        .is_some_and(|(cop, _)| lint_failure.contains(&format!("{CRASHED}{cop},")));
    lint_failure.contains(reason) || crashed
}

fn endless(stderr: &str) -> Vec<(&str, String)> {
    let told = stderr.lines().filter_map(|line| {
        let (_, told) = line.split_once("Infinite loop detected in ")?;
        let (path, cops) = told.rsplit_once(" and caused by ")?;
        let cops = cops.split('\u{1b}').next()?.split(" -> ");
        let cops: BTreeSet<&str> = cops.flat_map(|cops| cops.split(", ")).collect();
        Some((path, cops.into_iter().collect::<Vec<_>>().join(" and ")))
    });
    told.collect()
}

const CORRECTIONS: &str = include_str!("rubocop_corrections.rb");
const ONLY_ASKED: &str = include_str!("rubocop_only_asked.rb");

pub(crate) fn would_correct(root: &Path, files: &[PathBuf]) -> Result<BTreeSet<(String, String)>> {
    let mut found = BTreeSet::new();
    for (folder, chunk) in chunks(root, files, 256) {
        let dir = crate::child::private_temp_folder()?;
        let script = dir.path().join("corrections.rb");
        let report = dir.path().join("report.json");
        keep_script(&script, &[CORRECTIONS, ONLY_ASKED].concat())?;
        std::fs::create_dir_all(dir.path().join("corrected"))?;
        let mut args = vec![
            "--require".to_owned(),
            script.display().to_string(),
            "--autocorrect".to_owned(),
            "--force-exclusion".to_owned(),
            "--format=json".to_owned(),
            format!("--out={}", report.display()),
        ];
        args.extend(chunk.iter().map(|path| argument(folder, path)));
        let limits = crate::child::Limits::per_file(chunk.len());
        let before: Vec<_> = chunk
            .iter()
            .map(|path| if_there(path))
            .collect::<Result<_>>()?;
        let output = run_correction(&args, None, folder, None, limits, dir.path());
        let hands_over = dir.path().join("asked").exists();
        for (path, before) in chunk.iter().zip(before) {
            if !hands_over
                && let Some(before) = before
                && !rasp_write::read(path).is_ok_and(|now| now == before)
            {
                std::fs::write(path, before)?;
            }
        }
        if output?.status.code().is_none_or(|code| code > 1) {
            bail!("rubocop --autocorrect did not finish");
        }
        let report: Report = serde_json::from_slice(&rasp_write::read(&report)?)?;
        for file in report.files {
            let path = crate::engine::relative(root, &folder.join(&file.path));
            let made = file.offenses.into_iter().filter(|made| made.corrected);
            found.extend(made.map(|made| (path.clone(), format!("rubocop/{}", made.cop_name))));
        }
    }
    Ok(found)
}

fn if_there(path: &Path) -> Result<Option<Vec<u8>>> {
    match rasp_write::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => {
            Err(error).with_context(|| format!("cannot read {}", crate::skipped::shown(path)))
        }
    }
}

fn solved(folder: &Path, report: &Path) -> HashMap<PathBuf, usize> {
    let report = rasp_write::read(report).unwrap_or_default();
    let files =
        serde_json::from_slice(&report).map_or_else(|_| Vec::new(), |report: Report| report.files);
    let count = |file: FileReport| {
        let path = rasp_write::canonicalize(&folder.join(&file.path)).ok()?;
        let made = file.offenses.iter().filter(|made| made.corrected);
        Some((path, made.count()))
    };
    files.into_iter().filter_map(count).collect()
}

fn autocorrect(
    root: &Path,
    folder: &Path,
    files: &[&PathBuf],
    partial: Option<&Partial>,
    fixed: &mut Fixed,
) -> Result<bool> {
    let dir = crate::crash::folder()?;
    let script = dir.path().join("corrections.rb");
    let reports = dir.path().join("corrected");
    let offenses = dir.path().join("report.json");
    keep_script(&script, CORRECTIONS)?;
    std::fs::create_dir_all(&reports)?;
    let mut args = vec![
        "--require".to_owned(),
        script.display().to_string(),
        "--autocorrect".to_owned(),
        "--force-exclusion".to_owned(),
        "--format=quiet".to_owned(),
        "--format=json".to_owned(),
        format!("--out={}", offenses.display()),
    ];
    args.extend(files.iter().map(|p| argument(folder, p)));
    let limits = crate::child::Limits::per_file(files.len());
    let mut texts: Texts = files
        .iter()
        .filter_map(|file| {
            let text = rasp_write::own_file(file)?;
            Some((
                rasp_write::canonicalize(file).ok()?,
                ((*file).clone(), text),
            ))
        })
        .collect();
    let output = run_correction(&args, None, folder, partial, limits, dir.path())?;
    let failed = output.status.code().is_none_or(|code| code > 1);
    let lacks_a_gem = failed && partial.is_none() && wants_a_gem(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let endless: BTreeMap<PathBuf, String> = endless(&stderr)
        .into_iter()
        .filter_map(|(path, cops)| Some((rasp_write::canonicalize(&folder.join(path)).ok()?, cops)))
        .collect();
    for (path, cops) in endless.iter().filter(|_| !lacks_a_gem) {
        let path = texts.get(path).map_or(path, |(path, _)| path);
        fixed.note(format!(
            "{}: left unchanged, because the corrections of {cops} undo each other",
            crate::engine::relative(root, path)
        ));
    }
    let is_endless =
        |path: &Path| rasp_write::canonicalize(path).is_ok_and(|path| endless.contains_key(&path));
    let mut corrections = Vec::new();
    let solved = solved(folder, &offenses);
    let reports = rasp_write::list(&reports)?;
    for report in reports.iter().filter(|_| !lacks_a_gem) {
        let report = report.path();
        if report.extension().is_none() {
            match corrected(&report, &mut texts, &solved) {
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
        if rasp_write::read(&path).is_ok_and(|now| now != before) {
            let path = crate::engine::relative(root, &path);
            fixed.fail(anyhow::Error::new(WroteItself { path }));
        }
    }
    if failed && !lacks_a_gem {
        bail!("{AUTOCORRECT}{}", failure(folder, &output));
    }
    Ok(lacks_a_gem)
}

fn fix_chunk(root: &Path, dir: &Path, chunk: &[&PathBuf], fixed: &mut Fixed) -> Result<()> {
    let lacks_a_gem = autocorrect(root, dir, chunk, None, fixed)?;
    if !lacks_a_gem {
        return Ok(());
    }
    let groups: Vec<_> = configured(root, dir, chunk).into_values().collect();
    let without_gems = |group: Vec<&PathBuf>| {
        let mut fixed = Fixed::default();
        let run = Partial::new()
            .and_then(|partial| autocorrect(root, dir, &group, Some(&partial), &mut fixed));
        if let Err(error) = run {
            fixed.fail(error);
        }
        fixed
    };
    let groups: Vec<Fixed> = groups.into_par_iter().map(without_gems).collect();
    for group in groups {
        fixed.absorb(group);
    }
    Ok(())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<Fixed> {
    let mut fixed = Fixed::default();
    let mut errors = Vec::new();
    for (dir, chunk) in chunks(root, files, 256) {
        let run = |files: &[&PathBuf], fixed: &mut Fixed| fix_chunk(root, dir, files, fixed);
        if is_chosen() {
            let name = |file: &&PathBuf| crate::engine::relative(root, file);
            super::fix_or_split(&chunk, &name, &run, &mut fixed);
        } else {
            errors.extend(run(&chunk, &mut fixed).err());
        }
    }
    if fixed.saves.is_empty() && fixed.failures.is_empty() && !errors.is_empty() {
        return Err(errors.swap_remove(0));
    }
    fixed.failures.extend(errors);
    Ok(fixed)
}

fn config_of(file: &Path, project: Option<&Path>) -> Option<PathBuf> {
    let above = file.ancestors().skip(1);
    let last = project.map_or(usize::MAX, |project| {
        above
            .clone()
            .position(|dir| dir == project)
            .map_or(usize::MAX, |index| index + 1)
    });
    let shared = CONFIGS.iter().skip(1);
    above
        .take(last)
        .map(|dir| dir.join(CONFIG))
        .chain(shared.filter_map(|name| Some(project?.join(name))))
        .find(|config| rasp_write::is_there(config))
}

fn configured<'a>(
    root: &Path,
    dir: &Path,
    files: &[&'a PathBuf],
) -> BTreeMap<Option<String>, Vec<&'a PathBuf>> {
    let topmost = |name: &str| dir.ancestors().filter(|dir| holds(dir, &[name])).last();
    let project = topmost("Gemfile").or_else(|| topmost("gems.rb"));
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for &file in files {
        let config = config_of(file, project);
        let config = config.map(|config| crate::engine::relative(root, &config));
        groups.entry(config).or_default().push(file);
    }
    groups
}

type Crashes = BTreeMap<String, BTreeSet<String>>;

#[derive(Default)]
struct Inspected {
    found: Vec<Found>,
    failed: Option<String>,
    stopped: Vec<FileFailure>,
    unchecked: Option<usize>,
    missing: Option<(Why, usize)>,
    crashes: Crashes,
    read: BTreeSet<String>,
    ran: bool,
}

struct Run {
    output: Output,
    answer: Option<Report>,
    asked: BTreeSet<PathBuf>,
}

impl Run {
    fn new(dir: &Path, files: &[&PathBuf], partial: Option<&Partial>) -> Result<Self> {
        let report = crate::crash::file()?.into_temp_path();
        let mut args = vec![
            "--format=json".to_owned(),
            format!("--out={}", report.display()),
            "--force-exclusion".to_owned(),
        ];
        let own = asks_for_another_job(dir)
            .then(crate::crash::folder)
            .transpose()?;
        if let Some(own) = &own {
            let script = own.path().join("report.rb");
            keep_script(&script, ONLY_REPORT)?;
            args.extend(["--require".to_owned(), script.display().to_string()]);
            if asks_for_a_server(dir) {
                args.push("--no-server".to_owned());
            }
        }
        args.extend(files.iter().map(|p| argument(dir, p)));
        let limits = crate::child::Limits::per_file(files.len());
        let cache = own.as_ref().map(|own| ("RUBOCOP_CACHE_ROOT", own.path()));
        let output = match partial {
            Some(partial) => partial.run(&args, dir, limits)?,
            None => run(&args, None, dir, cache.as_slice(), limits)?,
        };
        let answer = serde_json::from_slice(&rasp_write::read(&report)?).ok();
        let asked = files
            .iter()
            .filter_map(|file| rasp_write::canonicalize(file).ok());
        Ok(Self {
            output,
            answer,
            asked: asked.collect(),
        })
    }

    fn is_whole(&self) -> bool {
        self.answer
            .as_ref()
            .map(Report::summary)
            .is_some_and(|Summary { target, inspected }| {
                let failed = self.output.status.code().is_none_or(|code| code > 1);
                inspected == target && !(failed && target == 0)
            })
    }

    fn stopped(&self, dir: &Path) -> Option<String> {
        if self.is_whole() {
            let failed = self.output.status.code().is_none_or(|code| code > 1);
            let told = || String::from_utf8_lossy(&self.output.stderr).contains(COP_ERROR);
            return (failed && !told()).then(|| failure(dir, &self.output));
        }
        let Some(Summary { target, inspected }) = self.answer.as_ref().map(Report::summary) else {
            return Some(failure(dir, &self.output));
        };
        let stopped = format!("RuboCop stopped after {inspected} of {target} files");
        let stderr = String::from_utf8_lossy(&self.output.stderr);
        Some(match (inspected, after_new_cops(&stderr)) {
            (_, "") => stopped,
            (0, _) => failure(dir, &self.output),
            _ => format!("{stopped}, {}", failure(dir, &self.output)),
        })
    }

    fn inspected(self, root: &Path, dir: &Path, missing: Option<Missing>) -> Inspected {
        let checked = |cop: &str| missing.as_ref().is_none_or(|missing| missing.checked(cop));
        let stderr = String::from_utf8_lossy(&self.output.stderr);
        let mut inspected = Inspected {
            failed: self.stopped(dir),
            crashes: crashes(&stderr, root, dir, checked),
            ..Inspected::default()
        };
        let Some(answer) = self.answer else {
            if let (Some(failed), Some(missing)) = (&mut inspected.failed, &missing) {
                failed.push_str(&missing.beside());
            }
            return inspected;
        };
        let Summary {
            target,
            inspected: read,
        } = answer.summary();
        inspected.unchecked = Some(target.saturating_sub(read));
        inspected.ran = read > 0 || inspected.failed.is_none();
        let is_asked = |file: &FileReport| {
            file.offenses.is_empty()
                || rasp_write::canonicalize(&dir.join(&file.path))
                    .map_or(true, |file| self.asked.contains(&file))
        };
        for file in answer.files.into_iter().filter(is_asked) {
            let path = crate::engine::relative(root, &dir.join(&file.path));
            _ = inspected.read.insert(path.clone());
            let offenses = file.offenses.into_iter();
            let offenses = offenses.filter(|offense| checked(&offense.cop_name));
            let found = offenses.map(|offense| {
                let mut found = offense.found(path.clone());
                if let Some(missing) = &missing {
                    found.severity = missing.severity(found.severity);
                }
                found
            });
            inspected.found.extend(found);
        }
        inspected.missing = missing
            .filter(|_| target > 0)
            .map(|missing| (missing.why(dir), target));
        inspected
    }
}

fn crashes(stderr: &str, root: &Path, dir: &Path, checked: impl Fn(&str) -> bool) -> Crashes {
    let mut crashes = Crashes::new();
    for line in stderr.lines() {
        let told = line
            .split_once(COP_ERROR)
            .and_then(|(_, crash)| crash.split_once(" cop was inspecting "));
        if let Some((cop, place)) = told.filter(|(cop, _)| checked(cop)) {
            let file = crate::engine::relative(root, &dir.join(crashed_file(place)));
            _ = crashes.entry(cop.to_owned()).or_default().insert(file);
        }
    }
    crashes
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

fn wants_a_gem(output: &Output) -> bool {
    lacks_a_gem(&String::from_utf8_lossy(&output.stderr)).is_some()
}

fn inspect_group(root: &Path, dir: &Path, files: &[&PathBuf], plain: Option<Run>) -> Inspected {
    if let Some(plain) = plain
        && (plain.is_whole() || !wants_a_gem(&plain.output))
    {
        return plain.inspected(root, dir, None);
    }
    let run = Partial::new().and_then(|partial| {
        let run = Run::new(dir, files, Some(&partial))?;
        Ok((run, partial.missing()))
    });
    match run {
        Ok((run, missing)) => run.inspected(root, dir, missing),
        Err(error) => unable(&error),
    }
}

fn unable(error: &anyhow::Error) -> Inspected {
    Inspected {
        failed: Some(format!("{error:#}")),
        ..Inspected::default()
    }
}

struct Group {
    config: Option<String>,
    files: Vec<String>,
    span: String,
    inspected: Inspected,
}

impl Group {
    fn unlinted(&self) -> impl Iterator<Item = String> {
        let is_whole = self.inspected.unchecked == Some(0);
        let unread = move |file: &&String| !is_whole && !self.inspected.read.contains(*file);
        self.files.iter().filter(unread).cloned()
    }

    fn excluded(&self) -> impl Iterator<Item = Skipped> {
        let left_out = self.files.len().saturating_sub(self.inspected.read.len());
        let is_whole = self.inspected.unchecked == Some(0) && left_out > 0;
        let excluded = move |file: &&String| is_whole && !self.inspected.read.contains(*file);
        let files = self.files.iter().filter(excluded);
        files.map(|file| Skipped::by_design(file, EXCLUDED))
    }
}

fn names(root: &Path, files: &[&PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect()
}

fn span(root: &Path, files: &[&PathBuf]) -> String {
    let named = |file: Option<&&PathBuf>| {
        file.map_or_else(String::new, |file| crate::engine::relative(root, file))
    };
    match files {
        [file] => named(Some(file)),
        files => format!(
            "{} files from {} to {}",
            files.len(),
            named(files.first()),
            named(files.last())
        ),
    }
}

const SHOWN: usize = 20;

pub(super) const EXCLUDED: &str = "left out by RuboCop";

fn first_of(files: &BTreeSet<String>) -> String {
    let shown: Vec<&str> = files.iter().take(SHOWN).map(String::as_str).collect();
    match files.len() - shown.len() {
        0 => shown.join(", "),
        1 => format!("{} and 1 more file", shown.join(", ")),
        more => format!("{} and {more} more files", shown.join(", ")),
    }
}

type Spans<'a> = (Vec<&'a str>, usize);

type LeftOut = BTreeMap<String, BTreeSet<Option<String>>>;

fn left_out(groups: &mut [Group]) -> LeftOut {
    let mut runs: BTreeMap<Option<String>, usize> = BTreeMap::new();
    let mut failed: BTreeMap<(Option<String>, String), Spans<'_>> = BTreeMap::new();
    let mut missing: BTreeMap<Why, (BTreeSet<Option<String>>, usize)> = BTreeMap::new();
    for group in groups {
        *runs.entry(group.config.clone()).or_default() += 1;
        if let Some(reason) = group.inspected.failed.take() {
            let key = (group.config.clone(), reason);
            let (spans, files) = failed.entry(key).or_default();
            spans.push(&group.span);
            *files += group.inspected.unchecked.unwrap_or(group.files.len());
        }
        if let Some((why, read)) = group.inspected.missing.take() {
            let (configs, files) = missing.entry(why).or_default();
            _ = configs.insert(group.config.clone());
            *files += read;
        }
    }
    let mut left = LeftOut::new();
    for (why, (configs, files)) in missing {
        left.entry(why.told(files)).or_default().extend(configs);
    }
    for ((config, reason), (spans, files)) in failed {
        let reason = format!("{reason}; {} not checked", plural(files, "file"));
        let reason = if runs.get(&config) == Some(&spans.len()) {
            reason
        } else {
            format!("{reason}; this is about {}", spans.join(", "))
        };
        _ = left.entry(reason).or_default().insert(config);
    }
    left
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let chunks = chunks(root, files, MOST_LINTED);
    let patience = Patience::default();
    let mut groups: Vec<Group> = chunks
        .par_iter()
        .flat_map(|(dir, chunk)| {
            told_by_config(root, dir, chunk, lint_chunk(root, dir, chunk, &patience))
        })
        .collect();
    let left = left_out(&mut groups);
    if let Some((reason, configs)) = left.first_key_value()
        && (!is_chosen() || (left.len() == 1 && configs.contains(&None)))
        && groups.iter().all(|group| !group.inspected.ran)
    {
        bail!("rubocop {reason}");
    }
    let mut linted = Linted::default();
    let mut crashes = Crashes::new();
    for group in groups {
        linted.unlinted.extend(group.unlinted());
        linted.skipped.extend(group.excluded());
        linted.failed.extend(group.inspected.stopped);
        linted.found.extend(group.inspected.found);
        for (cop, files) in group.inspected.crashes {
            crashes.entry(cop).or_default().extend(files);
        }
    }
    let failure = |path, reason| FileFailure {
        tool: Linter::Rubocop.tool(),
        path,
        reason,
    };
    linted
        .failed
        .extend(left.into_iter().map(|(reason, configs)| {
            let named =
                |config: Option<String>| config.unwrap_or_else(|| "your RuboCop config".to_owned());
            let configs: Vec<String> = configs.into_iter().map(named).collect();
            failure(configs.join(", "), reason)
        }));
    linted
        .failed
        .extend(crashes.into_iter().map(|(cop, files)| {
            let hint = if files.len() > SHOWN {
                format!("; `rubocop --only {cop}` shows them all")
            } else {
                String::new()
            };
            let reason = format!("{CRASHED}{cop}, so that cop did not finish{hint}");
            failure(first_of(&files), reason)
        }));
    Ok(linted)
}

const HUGE_FILE: u64 = 1024 * 1024;

fn is_huge(path: &Path) -> bool {
    rasp_write::metadata(path).is_ok_and(|file| file.len() > HUGE_FILE)
}

const MOST_LINTED: usize = if cfg!(windows) { 256 } else { 8192 };

fn told_by_config(root: &Path, dir: &Path, all: &[&PathBuf], mut groups: Vec<Group>) -> Vec<Group> {
    let stopped: BTreeMap<String, String> = groups
        .iter()
        .flat_map(|group| &group.inspected.stopped)
        .map(|failure| (failure.path.clone(), failure.reason.clone()))
        .collect();
    if stopped.is_empty() {
        return groups;
    }
    for (config, files) in configured(root, dir, all) {
        let paths = names(root, &files);
        let reasons: Option<Vec<&String>> = paths.iter().map(|path| stopped.get(path)).collect();
        let Some((_, reason)) = config
            .as_ref()
            .zip(reasons.and_then(|all| all.first().copied()))
        else {
            continue;
        };
        let own: BTreeSet<&String> = paths.iter().collect();
        for group in &mut groups {
            group.files.retain(|file| !own.contains(file));
            let stopped = &mut group.inspected.stopped;
            stopped.retain(|failure| !own.contains(&failure.path));
        }
        groups.retain(|group| !group.files.is_empty());
        groups.push(Group {
            config,
            span: span(root, &files),
            inspected: Inspected {
                failed: Some(reason.clone()),
                ..Inspected::default()
            },
            files: paths,
        });
    }
    groups
}

fn lint_parts(
    root: &Path,
    dir: &Path,
    files: &[&PathBuf],
    patience: &Patience,
    error: &anyhow::Error,
) -> Vec<Group> {
    let parts = files.par_chunks(files.len().div_ceil(batches::PARTS));
    parts
        .flat_map(|part| {
            if patience.is_over() {
                let named = |file: &&PathBuf| {
                    let rel = crate::engine::relative(root, file);
                    FileFailure::new(Linter::Rubocop.tool(), &rel, error)
                };
                return vec![Group {
                    config: None,
                    files: names(root, part),
                    span: span(root, part),
                    inspected: Inspected {
                        stopped: part.iter().map(named).collect(),
                        ..Inspected::default()
                    },
                }];
            }
            lint_chunk(root, dir, part, patience)
        })
        .collect()
}

fn lint_chunk(root: &Path, dir: &Path, all: &[&PathBuf], patience: &Patience) -> Vec<Group> {
    let plain = Run::new(dir, all, None);
    let is_stuck = |error: &anyhow::Error| is_chosen() && super::ends_one_file(error);
    if let Err(error) = &plain
        && is_stuck(error)
    {
        if all.len() > 1 {
            return lint_parts(root, dir, all, patience, error);
        }
        patience.stop();
    } else {
        patience.note(plain.is_ok());
    }
    let groups = configured(root, dir, all);
    let told = |plain: Result<Run>, files: &[&PathBuf]| match plain {
        Ok(plain) => inspect_group(root, dir, files, Some(plain)),
        Err(error) => match files {
            [file] if is_stuck(&error) => Inspected {
                stopped: vec![FileFailure::new(
                    Linter::Rubocop.tool(),
                    &crate::engine::relative(root, file),
                    &error,
                )],
                ..Inspected::default()
            },
            _ => unable(&error),
        },
    };
    if groups.len() < 2 || plain.as_ref().is_ok_and(Run::is_whole) {
        return vec![Group {
            config: groups.into_keys().next().flatten(),
            files: names(root, all),
            span: span(root, all),
            inspected: told(plain, all),
        }];
    }
    let gem = plain.is_ok_and(|plain| wants_a_gem(&plain.output));
    groups
        .into_par_iter()
        .map(|(config, files)| Group {
            config,
            files: names(root, &files),
            span: span(root, &files),
            inspected: if gem {
                inspect_group(root, dir, &files, None)
            } else {
                told(Run::new(dir, &files, None), &files)
            },
        })
        .collect()
}

impl Offense {
    fn found(self, path: String) -> Found {
        let is_error = matches!(self.severity.as_str(), "fatal" | "error" | "warning");
        Found {
            rule: format!("rubocop/{}", self.cop_name).into(),
            severity: if is_error {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: path.into(),
            line: self.location.start_line,
            column: self.location.start_column,
            end_line: self.location.last_line,
            end_column: self.location.last_column,
            message: self.message.into(),
            has_fix: self.correctable,
            fixes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rayon::prelude::*;

    use super::{
        Answer, Plugins, argument, available, first_of, format, format_all, is_another_job,
        loads_more, other_encoding, tells, together,
    };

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
    fn every_way_to_name_a_config_or_code_in_an_option_is_found() {
        for option in [
            "-c a.yml",
            "-ca.yml",
            "-Dc a.yml",
            "-Dra",
            "'-c' a.yml",
            "--config a.yml",
            "--config=a.yml",
            "--conf a.yml",
            "--require a",
            "--req=a",
            "--plugin a",
            "--pl a",
        ] {
            assert!(loads_more(option), "{option}");
        }
        for option in [
            "",
            "-D",
            "-fc",
            "-C true",
            "--color",
            "--cache false",
            "--parallel",
            "--only Style/AndOr",
            "--no-color",
            "-",
        ] {
            assert!(!loads_more(option), "{option}");
        }
    }

    const GOOD: &str = "def  f\nx   = 1\n  x\nend\n";

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn large_files_are_spread_over_the_batches() {
        let sizes = [900, 800, 700, 1, 1, 1, 1];
        let group: Vec<usize> = (0..sizes.len()).collect();
        let dealt = super::dealt(&group, 3, |index| sizes[index]);
        assert_eq!(dealt, [vec![0, 3, 6], vec![1, 4], vec![2, 5]]);
        assert_eq!(
            super::dealt(&[], 3, |index| sizes[index]),
            Vec::<Vec<usize>>::new()
        );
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
    fn a_crash_while_fixing_is_told_unless_lint_told_the_same_cop() {
        let told = "RuboCop itself failed in Style/One, so that cop did not finish";
        for (cop, wanted) in [("Style/One", true), ("Style/OneMore", false)] {
            let crash = anyhow::anyhow!(
                "rubocop --autocorrect failed: An error occurred while {cop} cop was inspecting a.rb:1:0."
            );
            assert_eq!(tells(told, &crash), wanted, "{cop}");
        }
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
            ("@at.rb", "./@at.rb"),
            ("!not.rb", "./!not.rb"),
            ("~home.rb", "./~home.rb"),
            ("~*.rb", r"./~\*.rb"),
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
                    .map_err(|error| format!("{error:#}"))
            })
            .collect();
        let alone: Vec<Result<String, String>> = files
            .par_iter()
            .map(|(path, text)| format(path, text).map_err(|error| format!("{error:#}")))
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
        assert_eq!(together(&files[..3], Plugins::All).len(), 3);
        let broken = together(&files[5..7], Plugins::All);
        assert_eq!(broken.len(), 2);
        let expected = root.join("bad/.rubocop.yml").canonicalize().unwrap();
        for answer in broken {
            assert!(
                matches!(answer, Answer::Refused(refused) if refused.config.canonicalize().unwrap() == expected)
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
