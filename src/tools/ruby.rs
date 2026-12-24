use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::batches::{self, Formatted, Results, Source};
use super::tool_key::Key;
use super::{Corrected, Fixed, Found};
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
    let rubocop = rubocop()?;
    key.binary(rubocop)?;
    key.probe(rubocop, &["--version"], root)
}

pub(crate) fn available() -> bool {
    rubocop().is_some()
}

fn run(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    settings: Option<(&str, &Path)>,
    limits: crate::child::Limits,
) -> Result<Output> {
    let rubocop = rubocop().context("RuboCop is not installed; run `gem install rubocop`")?;
    let mut command = Command::new(rubocop);
    _ = command.args(args).envs(settings).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .with_context(|| format!("cannot run {}", rubocop.display()))
}

fn asks_for_a_server(dir: &Path) -> bool {
    let options = std::env::var("RUBOCOP_OPTS").unwrap_or_default();
    let options = options + &std::fs::read_to_string(dir.join(".rubocop")).unwrap_or_default();
    options.contains("--server")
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
        if dir.as_os_str().is_empty() || HOMES.iter().any(|home| home == dir) {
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

fn run_folder(path: &Path) -> (&Path, String) {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let globbed = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().contains('*'));
    let dir = nearest_folder(path, |dir| holds(dir, &CONFIGS))
        .filter(|_| !globbed)
        .unwrap_or(parent);
    (dir, format!("./{}", crate::engine::relative(dir, path)))
}

fn by_project<'a>(root: &'a Path, files: &'a [PathBuf]) -> BTreeMap<&'a Path, Vec<PathBuf>> {
    let mut projects: BTreeMap<&Path, Vec<PathBuf>> = BTreeMap::new();
    for file in files {
        let project = nearest_folder(file, |dir| {
            holds(dir, &CONFIGS) && holds(dir, &["Gemfile", "gems.rb"])
        });
        projects
            .entry(project.unwrap_or(root))
            .or_default()
            .push(file.clone());
    }
    projects
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    if other_encoding(text.as_bytes()).is_some() {
        return Ok(text.to_owned());
    }
    let (dir, name) = run_folder(path);
    let args = [
        "--fix-layout".to_owned(),
        "--force-exclusion".to_owned(),
        "--stderr".to_owned(),
        "--format=quiet".to_owned(),
        "--stdin".to_owned(),
        name,
    ];
    let output = run_correction(&args, Some(text), dir, crate::child::Limits::per_file(1))?;
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("{}", super::reason(&output));
    }
    Ok(undo_text_mode(String::from_utf8(output.stdout)?))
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
    let size = |index: usize| files.get(index).map_or(0, |(_, text)| text.len());
    let chunks: Vec<Vec<usize>> = groups
        .into_values()
        .flat_map(|group| shared_by_size(&group, rayon::current_num_threads(), size))
        .collect();
    let mut folders = HashMap::new();
    let runs: Vec<Option<ConfigRun>> = files
        .iter()
        .map(|(path, _)| {
            let run = || ConfigRun::of(path);
            if path.to_string_lossy().contains('*') {
                return run();
            }
            folders.entry(path.parent()).or_insert_with(run).clone()
        })
        .collect();
    let refused = Mutex::new(HashMap::new());
    let formatted: Vec<_> = chunks
        .into_par_iter()
        .flat_map_iter(|chunk| format_unless_refused(files, &runs, chunk, &refused))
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ConfigRun {
    started_in: PathBuf,
    config: PathBuf,
}

impl ConfigRun {
    fn of(path: &Path) -> Option<Self> {
        let started_in = run_folder(path).0;
        let above = path.ancestors().skip(1).map(|dir| dir.join(CONFIG));
        let beside = CONFIGS.iter().map(|name| started_in.join(name));
        Some(Self {
            started_in: started_in.to_path_buf(),
            config: above.chain(beside).find(|config| config.is_file())?,
        })
    }
}

fn format_unless_refused(
    files: &[Source<'_>],
    runs: &[Option<ConfigRun>],
    chunk: Vec<usize>,
    refused: &Mutex<HashMap<ConfigRun, ConfigError>>,
) -> Vec<(usize, Result<Formatted>)> {
    let known = |index: usize| {
        let run = runs.get(index)?.as_ref()?;
        let refused = refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused.get(run).cloned()
    };
    let remember = |first: &Path, path: &Path, error: &ConfigError| {
        let started_in = run_folder(first).0;
        if run_folder(path).0 != started_in {
            return;
        }
        let run = ConfigRun {
            started_in: started_in.to_path_buf(),
            config: error.path.clone(),
        };
        let mut refused = refused.lock().unwrap_or_else(PoisonError::into_inner);
        _ = refused.entry(run).or_insert_with(|| error.clone());
    };
    let mut results = Vec::with_capacity(chunk.len());
    let mut asked = Vec::with_capacity(chunk.len());
    for index in chunk {
        if let Some(error) = known(index) {
            results.push((index, Err(error.into())));
        } else if let Some(source) = files.get(index) {
            asked.push((index, *source));
        }
    }
    let (indexes, sources): (Vec<usize>, Vec<Source<'_>>) = asked.into_iter().unzip();
    results.extend(indexes.into_iter().zip(format_chunk(&sources, &remember)));
    results
}

fn shared_by_size(group: &[usize], parts: usize, size: impl Fn(usize) -> usize) -> Vec<Vec<usize>> {
    let mut ordered = group.to_vec();
    ordered.sort_by_key(|index| Reverse(size(*index)));
    let parts = parts.max(group.len().div_ceil(BATCH));
    let mut chunks: Vec<(usize, Vec<usize>)> = vec![(0, Vec::new()); parts];
    for index in ordered {
        if let Some((load, chunk)) = chunks
            .iter_mut()
            .filter(|(_, chunk)| chunk.len() < BATCH)
            .min_by_key(|(load, _)| *load)
        {
            *load += size(index) + 1;
            chunk.push(index);
        }
    }
    let chunks = chunks.into_iter().map(|(_, mut chunk)| {
        chunk.sort_unstable();
        chunk
    });
    chunks.filter(|chunk| !chunk.is_empty()).collect()
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    Text(Option<String>),
    Settled(String),
    TimedOut(bool),
    Refused { config: PathBuf, reason: String },
}

fn format_chunk(
    files: &[Source<'_>],
    remember: &(dyn Fn(&Path, &Path, &ConfigError) + Sync),
) -> Results<Formatted> {
    let format = |path: &Path, text: &str| format(path, text).map(Formatted::from);
    let mut results = Vec::with_capacity(files.len());
    while let Some(rest @ [(first, _), ..]) = files.get(results.len()..) {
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
                    Answer::Refused { config, reason } => {
                        let error = refusal(config, reason);
                        remember(first, path, &error);
                        Err(error.into())
                    }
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
    format!("failed{hint}: {}", super::reason(output))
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
            let (dir, name) = run_folder(path);
            Some((path.to_str()?, *text, dir.to_str()?, name))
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
        run_folder(first).0,
        limits,
    ));
    Some(())
}

const KEEP_LITERALS: &str = include_str!("rubocop_literals.rb");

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
    let no_server = Some(("RUBOCOP_CACHE_ROOT", own.path()));
    run(&guarded, stdin, dir, no_server, limits)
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
    let path = crate::engine::relative(root, file);
    let path = if path.starts_with('-') {
        format!("./{path}")
    } else {
        path
    };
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

const CORRECTIONS: &str = include_str!("rubocop_corrections.rb");

fn autocorrect(root: &Path, folder: &Path, files: &[PathBuf], fixed: &mut Fixed) -> Result<()> {
    let dir = tempfile::tempdir()?;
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
    for report in std::fs::read_dir(&reports)? {
        let report = report?.path();
        if report.extension().is_none() {
            match corrected(&report, &mut texts) {
                Ok(correction) => match other_encoding(&correction.before) {
                    Some(encoding) => fixed.note(format!(
                        "{} was not fixed, because it is written in {encoding} and RuboCop would save it as UTF-8",
                        crate::engine::relative(root, &correction.path)
                    )),
                    None => fixed.save([correction]),
                },
                Err(error) => fixed.fail(error),
            }
        }
    }
    for (path, before) in texts.into_values() {
        if std::fs::read(&path).is_ok_and(|now| now != before) {
            fixed.fail(anyhow::anyhow!(
                "RuboCop wrote {} itself instead of handing its fix to rasp, so it was not saved in one step; update RuboCop",
                crate::engine::relative(root, &path)
            ));
        }
    }
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("rubocop --autocorrect {}", failure(folder, &output));
    }
    Ok(())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut fixed = Fixed::default();
    if available() {
        for (dir, files) in by_project(root, files) {
            for chunk in files.chunks(256) {
                if let Err(error) = autocorrect(root, dir, chunk, &mut fixed) {
                    fixed.fail(error);
                }
            }
        }
    }
    fixed
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Vec<Found>> {
    if !available() {
        return Ok(Vec::new());
    }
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
    let found: Vec<Vec<Found>> = chunks
        .par_iter()
        .map(|(dir, chunk)| lint_chunk(root, dir, chunk))
        .collect::<Result<_>>()?;
    Ok(found.into_iter().flatten().collect())
}

const MOST_LINTED: usize = if cfg!(windows) { 256 } else { 8192 };

fn lint_chunk(root: &Path, dir: &Path, chunk: &[String]) -> Result<Vec<Found>> {
    let mut found = Vec::new();
    let report = tempfile::NamedTempFile::new()?.into_temp_path();
    let mut args = vec![
        "--format=json".to_owned(),
        format!("--out={}", report.display()),
        "--force-exclusion".to_owned(),
    ];
    args.extend_from_slice(chunk);
    let output = run(
        &args,
        None,
        dir,
        None,
        crate::child::Limits::per_file(chunk.len()),
    )?;
    let Ok(report) = serde_json::from_slice::<Report>(&std::fs::read(&report)?) else {
        bail!("rubocop {}", failure(dir, &output));
    };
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
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rayon::prelude::*;

    use super::{
        Answer, BATCH, CONFIGS, ConfigRun, argument, available, format, format_all, other_encoding,
        shared_by_size, together,
    };

    const GOOD: &str = "def  f\nx   = 1\n  x\nend\n";

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_large_file_does_not_wait_with_the_others() {
        let sizes = [10, 900, 10, 10, 10, 10, 10, 10];
        let group: Vec<usize> = (0..sizes.len()).collect();
        let chunks = shared_by_size(&group, 3, |index| sizes[index]);
        assert_eq!(chunks.len(), 3);
        assert!(chunks.contains(&vec![1]), "{chunks:?}");
        let mut all = chunks.concat();
        all.sort_unstable();
        assert_eq!(all, group);

        assert_eq!(shared_by_size(&[4], 8, |_| 0), [vec![4]]);
        assert_eq!(shared_by_size(&[], 8, |_| 0).len(), 0);
        let many: Vec<usize> = (0..=BATCH * 3).collect();
        let chunks = shared_by_size(&many, 2, |index| usize::from(index == 0) * 1_000_000);
        assert!(chunks.iter().all(|chunk| chunk.len() <= BATCH));
        let mut all = chunks.concat();
        all.sort_unstable();
        assert_eq!(all, many);
    }

    #[test]
    fn a_refused_config_is_known_by_the_folder_that_starts_rubocop() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = |name: &str| ConfigRun::of(&root.join(name));
        let expected = |started_in: &str, config: &str| {
            Some(ConfigRun {
                started_in: root.join(started_in),
                config: root.join(config),
            })
        };
        assert_eq!(run("lib/a.rb"), None);
        for config in CONFIGS.iter().rev() {
            write(root, config, "");
            assert_eq!(run("lib/a.rb"), expected("", config));
        }
        write(root, "own/.rubocop.yml", "");
        assert_eq!(run("own/b/a.rb"), expected("own", "own/.rubocop.yml"));
        write(root, "own/repo/.git/HEAD", "");
        assert_eq!(
            run("own/repo/a.rb"),
            expected("own/repo", "own/.rubocop.yml")
        );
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
}
