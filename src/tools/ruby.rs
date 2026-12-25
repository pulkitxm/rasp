use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::batches::{self, Formatted, Results, Source};
use super::lint_cache::Linted;
use super::rubocop_args;
use super::tool_key::Key;
use super::{Corrected, FileFailure, Fixed, Found};
use crate::diagnostic::Severity;
use crate::fmt::discover::ConfigError;

const EXTENSIONS: &[&str] = &[
    "axlsx",
    "builder",
    "gemfile",
    "gemspec",
    "jb",
    "jbuilder",
    "mspec",
    "opal",
    "pluginspec",
    "podspec",
    "rabl",
    "rake",
    "rb",
    "rbw",
    "ru",
    "ruby",
    "thor",
];

const NAMES: &[&str] = &[
    ".irbrc",
    ".pryrc",
    ".simplecov",
    "Appraisals",
    "Berksfile",
    "Brewfile",
    "Buildfile",
    "Capfile",
    "Dangerfile",
    "Deliverfile",
    "Gemfile",
    "Guardfile",
    "Jarfile",
    "Mavenfile",
    "Podfile",
    "Puppetfile",
    "Rakefile",
    "Schemafile",
    "Snapfile",
    "Steepfile",
    "Thorfile",
    "Vagrantfile",
    "buildfile",
    "rakefile",
];

pub(crate) fn is_ruby(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext))
        || NAMES.contains(&name)
        || name.ends_with("Fastfile")
}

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

pub(crate) fn format_identity(key: &mut Key, root: &Path) -> Option<()> {
    key.binary(rubocop()?)?;
    let limits = crate::child::Limits::per_file(1);
    let version = run(Mode::Version, &[], None, root, limits).ok()?;
    let version = Some(version).filter(|output| output.status.success())?;
    key.part(Some(String::from_utf8_lossy(&version.stdout).into_owned()))
}

pub(crate) fn available() -> bool {
    rubocop().is_some()
}

const CONFIGS: [&str; 4] = [
    CONFIG,
    ".rubocop",
    ".config/.rubocop.yml",
    ".config/rubocop/config.yml",
];

const GEMFILES: [&str; 2] = ["Gemfile", "gems.rb"];

fn has(dir: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| dir.join(name).is_file())
}

static HOMES: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let home = std::env::home_dir();
    let resolved = home.as_deref().and_then(|home| home.canonicalize().ok());
    home.into_iter().chain(resolved).collect()
});

fn folders_of_project(path: &Path) -> Vec<&Path> {
    if path.components().any(|part| part == Component::ParentDir) {
        return Vec::new();
    }
    let mut dirs: Vec<&Path> = Vec::new();
    for dir in path.ancestors().skip(1) {
        let is_repo = dir.join(".git").exists();
        if is_home(dir) && !is_repo && !has(dir, &GEMFILES) {
            break;
        }
        dirs.push(dir);
        if is_repo {
            break;
        }
    }
    dirs
}

fn project(path: &Path) -> Option<&Path> {
    let dirs = folders_of_project(path);
    let nearest = |wanted: &dyn Fn(&Path) -> bool| dirs.iter().find(|dir| wanted(dir));
    let topmost = |names: &[&str]| dirs.iter().rfind(|dir| has(dir, names));
    nearest(&|dir| has(dir, &CONFIGS) && has(dir, &GEMFILES))
        .or_else(|| topmost(&CONFIGS))
        .or_else(|| nearest(&|dir| !gemspecs(dir).is_empty()))
        .or_else(|| topmost(&GEMFILES))
        .or_else(|| nearest(&|dir| dir.join(".git").exists()))
        .copied()
}

pub(super) fn config_folders(path: &Path) -> impl Iterator<Item = &Path> {
    path.ancestors().skip(1).filter(|dir| has(dir, &CONFIGS))
}

pub(super) fn has_other_settings(path: &Path) -> bool {
    std::env::var_os("RUBOCOP_OPTS").is_some_and(|options| !options.is_empty())
        || path
            .ancestors()
            .skip(1)
            .any(|dir| dir.join(".rubocop").exists())
}

pub(super) fn is_home(dir: &Path) -> bool {
    HOMES.iter().any(|home| home == dir)
}

pub(super) fn has_user_config() -> bool {
    let from_env = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let of_home = HOMES.iter().map(|home| home.join(".config"));
    HOMES.iter().any(|home| has(home, &[CONFIG]))
        || from_env
            .into_iter()
            .chain(of_home)
            .any(|dir| dir.join("rubocop/config.yml").is_file())
}

pub(super) fn has_gemfile(dir: &Path) -> bool {
    has(dir, &GEMFILES)
}

fn folder(path: &Path) -> &Path {
    static CWD: OnceLock<PathBuf> = OnceLock::new();
    let cwd = CWD.get_or_init(|| std::env::current_dir().unwrap_or_default());
    let is_cwd = |dir: &&Path| dir.as_os_str().is_empty() || *dir == cwd.as_path();
    folders_of_project(path)
        .into_iter()
        .find(|dir| has(dir, &CONFIGS))
        .or_else(|| project(path))
        .or_else(|| path.ancestors().skip(1).find(is_cwd))
        .or_else(|| path.parent())
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn name_in(dir: &Path, path: &Path) -> String {
    let name = crate::engine::relative(dir, path);
    let is_below = !Path::new(&name).is_absolute() && !name.starts_with("../");
    if is_below { format!("./{name}") } else { name }
}

fn chunks<'a>(
    root: &'a Path,
    files: &'a [PathBuf],
    most: usize,
) -> Vec<(&'a Path, Vec<&'a PathBuf>)> {
    let mut projects: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    let mut known = HashMap::new();
    for file in files {
        let dir = known
            .entry(file.parent())
            .or_insert_with(|| project(file).unwrap_or(root));
        projects.entry(*dir).or_default().push(file);
    }
    projects
        .into_iter()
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
    if other_encoding(text.as_bytes()).is_some() {
        return Ok(text.to_owned());
    }
    let dir = folder(path);
    let args = [
        "--fix-layout".to_owned(),
        "--force-exclusion".to_owned(),
        "--stderr".to_owned(),
        "--format=quiet".to_owned(),
        "--stdin".to_owned(),
        name_in(dir, path),
    ];
    let output = run(
        Mode::Format,
        &args,
        Some(text),
        dir,
        crate::child::Limits::per_file(1),
    )?;
    if !finished(&output) {
        bail!("{}", reason(&output));
    }
    if let Some(error) = String::from_utf8_lossy(&output.stderr)
        .lines()
        .find_map(|line| line.strip_prefix(SYNTAX_ERROR))
    {
        return Err(syntax_error(error));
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
            "holds characters that RuboCop cannot read ({reason})"
        ))
        .into();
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

pub(super) const CONFIG: &str = ".rubocop.yml";

const PROJECT: [&str; 10] = [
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

type Group<'a> = (Option<&'a Path>, Option<&'a Path>, BTreeSet<PathBuf>);

fn is_project(dir: &Path) -> bool {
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

pub(crate) fn files_named_by_options(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    let folders: HashMap<Option<&Path>, &PathBuf> =
        files.iter().map(|file| (file.parent(), file)).collect();
    let projects: BTreeSet<PathBuf> = folders
        .into_values()
        .filter_map(|file| std::path::absolute(file).ok())
        .map(|file| folder(&file).to_path_buf())
        .collect();
    projects
        .iter()
        .flat_map(|dir| {
            own_options(dir)
                .iter()
                .flat_map(|word| {
                    let glued = word.strip_prefix("-c").or_else(|| word.strip_prefix("-r"));
                    let given = word.split_once('=').map(|(_, value)| value);
                    [Some(word.as_str()), glued, given]
                })
                .flatten()
                .filter(|word| !word.is_empty())
                .flat_map(|word| [dir.join(word), dir.join(format!("{word}.rb"))])
                .filter(|path| path.is_file())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn nearest<'a>(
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
    let mut own_options: HashMap<Option<&Path>, Option<&Path>> = HashMap::new();
    let mut groups: BTreeMap<Group<'_>, Vec<usize>> = BTreeMap::new();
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
        let own = *own_options
            .entry(path.parent())
            .or_insert_with(|| Some(folder(path)).filter(|dir| dir.join(".rubocop").is_file()));
        groups
            .entry((own, nearest(path, &mut known, is_project), loaders))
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
    let lock = dir
        .ancestors()
        .flat_map(|dir| ["Gemfile.lock", "gems.locked"].map(|name| dir.join(name)))
        .find_map(|path| std::fs::read_to_string(path).ok())?;
    lock.lines().find_map(|line| {
        let version = line.strip_prefix("    rubocop (")?.strip_suffix(')')?;
        Some(version.to_owned())
    })
}

fn bundle_hint(dir: &Path) -> Option<String> {
    if std::env::var_os("BUNDLE_GEMFILE").is_some() {
        return None;
    }
    let version = locked_version(dir)?;
    Some(format!(
        "this project is locked to RuboCop {version}, which `bundle exec rasp` runs"
    ))
}

fn failure(root: &Path, output: &Output) -> String {
    let hint = bundle_hint(root).map_or_default(|hint| format!(" ({hint})"));
    format!("failed{hint}: {}", reason(output))
}

fn finished(output: &Output) -> bool {
    matches!(output.status.code(), Some(40 | 41))
}

fn reason(output: &Output) -> String {
    if matches!(output.status.code(), Some(0 | 1)) {
        return format!(
            "{}, because an option in `.rubocop` or `RUBOCOP_OPTS` stops RuboCop before it reads a file",
            rubocop_args::REFUSED
        );
    }
    super::reason(output)
}

fn together(files: &[Source<'_>]) -> Vec<Answer> {
    let answers = || {
        let scratch = tempfile::tempdir().ok()?;
        ask(files, scratch.path())?;
        std::fs::read_to_string(scratch.path().join("answers")).ok()
    };
    answers()
        .unwrap_or_default()
        .lines()
        .map_while(|answer| serde_json::from_str(answer).ok())
        .collect()
}

fn ask(files: &[Source<'_>], scratch: &Path) -> Option<()> {
    let (first, _) = files.first()?;
    let sources: Vec<(String, &str, String)> = files
        .iter()
        .map(|(path, text)| {
            _ = path.to_str()?;
            let dir = folder(path);
            let whole = std::path::absolute(dir).ok()?;
            let whole = dunce::simplified(&whole).to_str()?.to_owned();
            Some((name_in(dir, path), *text, whole))
        })
        .collect::<Option<_>>()?;
    let seconds = crate::child::Limits::per_file(1).seconds();
    let request = serde_json::json!({ "seconds": seconds, "files": sources }).to_string();
    let driver = scratch.join("batch.rb");
    std::fs::write(&driver, DRIVER).ok()?;
    let args = [
        "--require".to_owned(),
        driver.to_str()?.to_owned(),
        "--version".to_owned(),
    ];
    let limits = crate::child::Limits::per_file(2);
    drop(run(
        Mode::Batch,
        &args,
        Some(&request),
        folder(first),
        limits,
    ));
    Some(())
}

const KEEP_LITERALS: &str = include_str!("rubocop_literals.rb");

const CORRECTIONS: &str = include_str!("rubocop_corrections.rb");

const RUN: &str = include_str!("rubocop_run.rb");

const OWN_COMMAND: &str = include_str!("rubocop_options.rb");

const GUARD: &str = include_str!("rubocop_guard.rb");

const GUARD_NAME: &str = "rasp_rubocop_guard";

const VERSION: &str = "puts RuboCop::Version::STRING\nexit 0\n";

const CACHE_ROOT: &str = "RUBOCOP_CACHE_ROOT";

const OWN_CACHE_ROOT: &str = "RASP_RUBOCOP_CACHE_ROOT";

#[derive(Clone, Copy)]
enum Mode {
    Batch,
    Format,
    Fix,
    Lint,
    Version,
}

impl Mode {
    fn script(self) -> String {
        match self {
            Self::Batch => format!("COMMAND = :format\n{OWN_COMMAND}{KEEP_LITERALS}"),
            Self::Format => format!("COMMAND = :format\n{OWN_COMMAND}{KEEP_LITERALS}\n{RUN}"),
            Self::Fix => {
                format!("COMMAND = :fix\n{OWN_COMMAND}{KEEP_LITERALS}\n{CORRECTIONS}\n{RUN}")
            }
            Self::Lint => format!("COMMAND = :lint\n{OWN_COMMAND}\n{RUN}"),
            Self::Version => VERSION.to_owned(),
        }
    }
}

fn run(
    mode: Mode,
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let scratch = crate::child::private_temp_folder()?;
    run_in(scratch.path(), mode, args, stdin, dir, limits)
}

fn run_in(
    scratch: &Path,
    mode: Mode,
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let options = rubocop_args::own(dir);
    if let Some(refusal) = rubocop_args::refusal(&options) {
        bail!("{refusal}");
    }
    let mut command = command(scratch, mode, args, dir)?;
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, "rubocop", Path::new(command.get_program())))
}

fn command(scratch: &Path, mode: Mode, args: &[String], dir: &Path) -> Result<Command> {
    let rubocop = rubocop().context("RuboCop is not installed; run `gem install rubocop`")?;
    let script = scratch.join("run.rb");
    std::fs::write(&script, mode.script())?;
    let guard = scratch.join(format!("{GUARD_NAME}.rb"));
    std::fs::write(&guard, GUARD)?;
    let mut command = Command::new(rubocop);
    load_first(&mut command, &guard)?;
    if asks_for_a_server(dir) {
        _ = command.arg("--no-server");
    }
    if let Some(cache) = std::env::var_os(CACHE_ROOT) {
        _ = command.env(OWN_CACHE_ROOT, cache);
    }
    _ = command
        .env(CACHE_ROOT, scratch.join("servers"))
        .arg("--require")
        .arg(&script)
        .args(args)
        .current_dir(dunce::simplified(dir));
    Ok(command)
}

fn load_first(command: &mut Command, guard: &Path) -> Result<()> {
    let libraries = std::env::var_os("RUBYLIB").unwrap_or_default();
    let beside = guard.parent().map(Path::to_path_buf);
    let libraries = beside
        .into_iter()
        .chain(std::env::split_paths(&libraries).filter(|library| !library.as_os_str().is_empty()));
    let mut options = std::env::var_os("RUBYOPT").unwrap_or_default();
    options.push(" -r");
    if let Ok(libraries) = std::env::join_paths(libraries) {
        _ = command.env("RUBYLIB", libraries);
        options.push(GUARD_NAME);
    } else {
        if guard.to_string_lossy().contains(char::is_whitespace) {
            bail!(
                "{}, because Ruby cannot load a file from {}; set TMPDIR to a folder without spaces",
                rubocop_args::REFUSED,
                guard.display()
            );
        }
        options.push(guard);
    }
    _ = command.env("RUBYOPT", options);
    Ok(())
}

fn own_options(dir: &Path) -> Vec<String> {
    rubocop_args::own(dir)
        .into_iter()
        .map(|option| option.text)
        .collect()
}

fn asks_for_a_server(dir: &Path) -> bool {
    cfg!(unix) && own_options(dir).iter().any(|option| option == "--server")
}

#[derive(Deserialize)]
struct Report {
    files: Vec<FileReport>,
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
    let path = name_in(root, file);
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
    match std::str::from_utf8(after) {
        Ok(text) if cfg!(windows) && !crlf(before) => undo_text_mode(text.to_owned()).into_bytes(),
        _ => after.to_vec(),
    }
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
    Ok(Corrected {
        path,
        before,
        after,
    })
}

fn fix_chunk(root: &Path, dir: &Path, files: &[&PathBuf], fixed: &mut Fixed) -> Result<()> {
    let scratch = crate::child::private_temp_folder()?;
    let reports = scratch.path().join("corrected");
    std::fs::create_dir_all(&reports)?;
    let mut args = vec![
        "--autocorrect".to_owned(),
        "--force-exclusion".to_owned(),
        "--format=quiet".to_owned(),
    ];
    args.extend(files.iter().map(|path| argument(dir, path)));
    let limits = crate::child::Limits::per_file(files.len());
    let mut texts: Texts = files
        .iter()
        .filter_map(|file| {
            let text = std::fs::read(file).ok()?;
            Some((std::fs::canonicalize(file).ok()?, ((*file).clone(), text)))
        })
        .collect();
    let output = run_in(scratch.path(), Mode::Fix, &args, None, dir, limits)?;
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
                    None => corrections.push(correction),
                },
                Err(error) => fixed.fail(error),
            }
        }
    }
    fixed.save(corrections);
    for (path, before) in texts.into_values() {
        if std::fs::read(&path).is_ok_and(|now| now != before) {
            fixed.fail(anyhow::anyhow!(
                "RuboCop wrote {} itself instead of handing its fix to rasp, so it was not saved in one step; update RuboCop",
                crate::engine::relative(root, &path)
            ));
        }
    }
    if !finished(&output) {
        bail!("rubocop --autocorrect {}", failure(dir, &output));
    }
    Ok(())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    if !available() {
        return Fixed::default();
    }
    chunks(root, files, 256)
        .into_par_iter()
        .map(|(dir, chunk)| {
            let mut fixed = Fixed::default();
            if let Err(error) = fix_chunk(root, dir, &chunk, &mut fixed) {
                fixed.fail(error);
            }
            fixed
        })
        .reduce(Fixed::default, Fixed::and)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut linted = Linted::from(Vec::new());
    let checked: Vec<Checked<'_>> = chunks(root, files, MOST_LINTED)
        .into_par_iter()
        .flat_map(|(dir, chunk)| lint_apart(root, dir, &chunk))
        .collect();
    let mut failed: BTreeMap<String, anyhow::Error> = BTreeMap::new();
    let mut is_any_read = false;
    for (dir, files, found) in checked {
        match found {
            Ok(found) => {
                is_any_read = true;
                linted.found.extend(found);
            }
            Err(error) => {
                let files = files.iter().map(|file| crate::engine::relative(root, file));
                linted.unlinted.extend(files);
                let inside = dir.strip_prefix(root).ok();
                let path = inside
                    .filter(|inside| !inside.as_os_str().is_empty())
                    .map_or_else(|| ".".to_owned(), |_| crate::engine::relative(root, dir));
                _ = failed.entry(path).or_insert(error);
            }
        }
    }
    let reasons: BTreeSet<String> = failed.values().map(|error| format!("{error:#}")).collect();
    if !is_any_read
        && reasons.len() == 1
        && let Some((_, error)) = failed.pop_first()
    {
        return Err(error);
    }
    linted.failed = failed
        .into_iter()
        .map(|(path, error)| FileFailure {
            tool: "rubocop",
            path,
            reason: format!("{error:#}"),
        })
        .collect();
    Ok(linted)
}

type Checked<'a> = (&'a Path, Vec<&'a PathBuf>, Result<Vec<Found>>);

fn lint_apart<'a>(root: &Path, dir: &'a Path, files: &[&'a PathBuf]) -> Vec<Checked<'a>> {
    let found = lint_chunk(root, dir, files);
    if found.is_ok() {
        return vec![(dir, files.to_vec(), found)];
    }
    let mut configs: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    for file in files {
        let config = file
            .ancestors()
            .skip(1)
            .take_while(|above| above.starts_with(dir))
            .find(|above| above.join(CONFIG).is_file());
        configs.entry(config.unwrap_or(dir)).or_default().push(file);
    }
    if configs.len() == 1 {
        return vec![(dir, files.to_vec(), found)];
    }
    configs
        .into_par_iter()
        .map(|(config, files)| {
            let found = lint_chunk(root, dir, &files);
            (config, files, found)
        })
        .collect()
}

const MOST_LINTED: usize = if cfg!(windows) { 256 } else { 8192 };

fn lint_chunk(root: &Path, dir: &Path, files: &[&PathBuf]) -> Result<Vec<Found>> {
    let report = tempfile::NamedTempFile::new()?.into_temp_path();
    let mut args = vec![
        "--format=json".to_owned(),
        format!("--out={}", report.display()),
        "--force-exclusion".to_owned(),
    ];
    args.extend(files.iter().map(|path| argument(dir, path)));
    let output = run(
        Mode::Lint,
        &args,
        None,
        dir,
        crate::child::Limits::per_file(files.len()),
    )?;
    let report = serde_json::from_slice::<Report>(&std::fs::read(&report)?);
    let Some(report) = report.ok().filter(|_| finished(&output)) else {
        bail!("rubocop {}", failure(dir, &output));
    };
    Ok(report
        .files
        .into_iter()
        .flat_map(|file| {
            let path = crate::engine::relative(root, &dir.join(&file.path));
            file.offenses.into_iter().map(move |offense| Found {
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
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rayon::prelude::*;

    use super::{
        Answer, DRIVER, Mode, argument, available, command, format, format_all, other_encoding,
        together,
    };

    const GOOD: &str = "def  f\nx   = 1\n  x\nend\n";

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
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
            ("lib/a.rb", "./lib/a.rb"),
            ("-dash.rb", "./-dash.rb"),
            ("@at.rb", "./@at.rb"),
            ("!not.rb", "./!not.rb"),
            ("~home.rb", "./~home.rb"),
            ("~*.rb", r"./~\*.rb"),
            ("lib/-dash.rb", "./lib/-dash.rb"),
            ("[id].rb", "./[id].rb"),
            ("[g]lob*.rb", r"./\[g\]lob\*.rb"),
        ] {
            assert_eq!(argument(root, &root.join(name)), wanted);
        }
    }

    #[test]
    fn the_guard_stops_rubocop_writing_when_it_never_reads_what_rasp_passes() {
        if !available() {
            return;
        }
        let ugly = "x  =  1\nputs  \"a\"\n";
        for options in ["-A --", "-A --cache-root", "-A -o"] {
            let batched = || {
                let dir = tempfile::tempdir().unwrap();
                let scratch = tempfile::tempdir().unwrap();
                write(dir.path(), ".rubocop", options);
                let driver = scratch.path().join("batch.rb");
                std::fs::write(&driver, DRIVER).unwrap();
                let args = [
                    "--require".to_owned(),
                    driver.display().to_string(),
                    "--version".to_owned(),
                ];
                let mut command = command(scratch.path(), Mode::Batch, &args, dir.path()).unwrap();
                let request = serde_json::json!({ "files": [["./a.rb", ugly]] }).to_string();
                let limits = crate::child::Limits::per_file(1);
                drop(crate::child::output(&mut command, Some(&request), limits).unwrap());
                std::fs::read_to_string(scratch.path().join("answers")).unwrap_or_default()
            };
            let answers = batched();
            assert!(!answers.contains(r#""text":""#), "{options}: {answers}");
            let written = |is_guarded: bool| {
                let dir = tempfile::tempdir().unwrap();
                let scratch = tempfile::tempdir().unwrap();
                write(dir.path(), "a.rb", ugly);
                write(dir.path(), ".rubocop", options);
                let args = ["--force-exclusion".to_owned(), "a.rb".to_owned()];
                let mut command = command(scratch.path(), Mode::Fix, &args, dir.path()).unwrap();
                if !is_guarded {
                    _ = command.env_remove("RUBYOPT");
                }
                let limits = crate::child::Limits::per_file(1);
                let output = crate::child::output(&mut command, None, limits).unwrap();
                (
                    std::fs::read_to_string(dir.path().join("a.rb")).unwrap(),
                    output,
                )
            };
            let (guarded, output) = written(true);
            assert_eq!(guarded, ugly, "{options}: {output:?}");
            assert!(!super::finished(&output), "{options}: {output:?}");
            assert_ne!(
                written(false).0,
                ugly,
                "{options} no longer writes without the guard"
            );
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
}
