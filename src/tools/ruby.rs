use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::{Result, anyhow, bail};
use rasp_ruby::config::{
    Config, ConfigError as LoadError, ConfigStore, Environment, Options as ConfigOptions,
    Unsupported, Value, is_standard,
};
use rasp_ruby::cop::{Offense, Options, Severity as CopSeverity};
use rasp_ruby::encoding;
use rasp_ruby::meaning::fingerprint;
use rasp_ruby::parse::parse;
use rasp_ruby::ruby_regex::take_given_up;
use rasp_ruby::runner::{self, Error, Linted as Inspected, Outcome, Request, run};
use rasp_ruby::source::Source;
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::ruby_follow::{CommandLine, Links, RubySettings};
use super::{FileFailure, Fixed, Found, rubocop};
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

const INTERPRETERS: &[&str] = &["ruby", "rake", "jruby"];

fn may_be_script(path: &Path) -> bool {
    path.extension().is_none()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| !name.starts_with('.'))
}

fn runs_ruby(start: &[u8]) -> bool {
    let line = start.split(|byte| *byte == b'\n').next().unwrap_or(start);
    let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
    line.strip_prefix(b"#!").is_some_and(|command| {
        String::from_utf8_lossy(command)
            .split_whitespace()
            .map(|word| word.rsplit('/').next().unwrap_or(word))
            .any(|word| INTERPRETERS.iter().any(|name| word.contains(name)))
    })
}

pub(crate) fn is_script(path: &Path) -> bool {
    let mut start = Vec::new();
    may_be_script(path)
        && path.is_file()
        && std::fs::File::open(path)
            .and_then(|file| file.take(256).read_to_end(&mut start))
            .is_ok()
        && runs_ruby(&start)
}

pub(crate) fn is_script_text(path: &Path, text: &str) -> bool {
    may_be_script(path) && runs_ruby(text.as_bytes())
}

const VERSION: &str = "1.93.0";
const GAVE_UP: &str = "a pattern, such as one in AllowedPatterns of a RuboCop configuration, took too long on some text, so this file was not fully checked";
const NEWEST_RUBY: u16 = 40;

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

static FROM_RUBOCOP: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

pub(crate) fn is_from_rubocop(path: &Path) -> bool {
    FROM_RUBOCOP
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&absolute(path))
}

fn record(path: &Path, is_from_rubocop: bool) {
    let mut known = FROM_RUBOCOP.lock().unwrap_or_else(PoisonError::into_inner);
    if is_from_rubocop {
        _ = known.insert(absolute(path));
    } else {
        _ = known.remove(&absolute(path));
    }
}

pub(super) fn note(text: String) {
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(text);
}

#[derive(Debug, Clone)]
struct Locked {
    version: String,
    file: PathBuf,
    is_asked_for: bool,
}

fn asks_for_rubocop(lock: &str) -> bool {
    lock.lines()
        .skip_while(|line| line.trim_end() != "DEPENDENCIES")
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .any(|line| line.trim_start().split([' ', '!']).next() == Some("rubocop"))
}

#[derive(Clone)]
enum Engine {
    BuiltIn(Arc<Config>),
    Partial(Arc<Config>, ConfigError),
    Installed(Chosen<Arc<Config>>),
    Left(ConfigError),
}

type Chosen<T = Engine> = Result<T, ConfigError>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Base {
    dir: PathBuf,
    beside_files: bool,
}

struct Configs {
    root: PathBuf,
    beside_files: bool,
    settings: RubySettings,
    command_line: CommandLine,
    chosen: Mutex<HashMap<PathBuf, Arc<OnceLock<Chosen>>>>,
    bases: Mutex<HashMap<PathBuf, Base>>,
    stores: Mutex<HashMap<Base, Arc<ConfigStore>>>,
    locked: Mutex<HashMap<PathBuf, Option<Locked>>>,
}

impl Configs {
    fn new(root: &Path, beside_files: bool, settings: RubySettings) -> Self {
        Self {
            root: root.to_path_buf(),
            beside_files,
            settings,
            command_line: CommandLine::read(root, beside_files),
            chosen: Mutex::default(),
            bases: Mutex::default(),
            stores: Mutex::default(),
            locked: Mutex::default(),
        }
    }

    fn find_base(&self, path: &Path) -> Base {
        if !self.beside_files {
            return Base {
                dir: rubocop::project_folder(&self.root, path).to_path_buf(),
                beside_files: false,
            };
        }
        let configured = rubocop::config_folder(path);
        let dir = configured
            .or_else(|| rubocop::nearest(path, &mut HashMap::new(), rubocop::is_project))
            .unwrap_or(&self.root);
        Base {
            dir: dir.to_path_buf(),
            beside_files: configured.is_none(),
        }
    }

    fn base(&self, path: &Path) -> Base {
        let folder = path.parent().unwrap_or(&self.root);
        let mut bases = self.bases.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = bases.get(folder) {
            return known.clone();
        }
        let base = self.find_base(path);
        drop(bases.insert(folder.to_path_buf(), base.clone()));
        base
    }

    fn at_run_folder(&self, path: &Path) -> Option<Arc<Config>> {
        self.store(path).for_pwd().ok()
    }

    fn store(&self, path: &Path) -> Arc<ConfigStore> {
        let base = self.base(path);
        Arc::clone(
            self.stores
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(base)
                .or_insert_with_key(|base| {
                    let options = ConfigOptions {
                        beside_files: base.beside_files,
                        ..ConfigOptions::default()
                    };
                    let environment = Environment::from_process();
                    Arc::new(ConfigStore::new(&base.dir, options, environment))
                }),
        )
    }

    fn locked_version(&self, dir: &Path) -> Option<Locked> {
        let mut locked = self.locked.lock().unwrap_or_else(PoisonError::into_inner);
        let mut passed = Vec::new();
        let mut version = None;
        for dir in dir.ancestors() {
            if let Some(known) = locked.get(dir) {
                version.clone_from(known);
                break;
            }
            passed.push(dir);
            if let Some(lock) = rubocop::lockfile(dir) {
                let name = if dir.join("Gemfile.lock").is_file() {
                    "Gemfile.lock"
                } else {
                    "gems.locked"
                };
                version = rubocop::version_in(&lock).map(|version| Locked {
                    version,
                    file: absolute(&dir.join(name)),
                    is_asked_for: asks_for_rubocop(&lock),
                });
                break;
            }
        }
        for dir in passed {
            drop(locked.insert(dir.to_path_buf(), version.clone()));
        }
        version
    }

    fn choose(&self, path: &Path) -> Chosen {
        let dir = path.parent().unwrap_or(&self.root).to_path_buf();
        let slot = Arc::clone(
            self.chosen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(dir)
                .or_default(),
        );
        slot.get_or_init(|| self.decide(path)).clone()
    }

    fn decide(&self, path: &Path) -> Chosen {
        let store = self.store(path);
        let loaded = store.for_file(path);
        let needs_gem = matches!(loaded, Err(LoadError::MissingGem(_)));
        let config = loaded.map_err(|error| {
            let file = store.config_path(path).unwrap_or_default();
            let reason = error.to_string();
            let reason = reason.strip_prefix(&format!("{file}: ")).unwrap_or(&reason);
            let hint = path.parent().and_then(rubocop::bundle_hint);
            let hint = hint.map_or_default(|hint| format!(" ({hint})"));
            ConfigError::new(PathBuf::from(&file), format!("{reason}{hint}"))
        });
        let is_standard = store
            .config_path(path)
            .is_some_and(|path| is_standard(&path));
        let may_run = self.command_line.held_back.is_empty() && self.options_beside(path).is_none();
        let can_run = rubocop::available() && may_run;
        if (rubocop::is_chosen() && may_run) || (config.is_err() && !is_standard && can_run) {
            return Ok(Engine::Installed(config));
        }
        let config = match config {
            Err(error) if needs_gem && self.settings.allow_unfollowed_settings => {
                return Ok(Engine::Left(error));
            }
            config => config?,
        };
        let locked = self.other_locked_version(path, is_standard);
        let has_gaps =
            !gaps(&config).is_empty() || (!is_standard && self.command_line.changes_results());
        if !is_standard && can_run {
            let is_locked_one = locked
                .as_ref()
                .is_some_and(|locked| rubocop::version() == Some(locked.version.as_str()));
            if has_gaps || is_locked_one {
                return Ok(Engine::Installed(Ok(config)));
            }
        }
        match self.shortfall(path, &config) {
            None => Ok(Engine::BuiltIn(config)),
            Some(error) => Ok(Engine::Partial(config, error)),
        }
    }

    fn options_beside(&self, path: &Path) -> Option<String> {
        let dir = if self.beside_files {
            rubocop::run_folder(path).0
        } else {
            rubocop::project_folder(&self.root, path)
        };
        if dir == self.command_line.dir {
            return None;
        }
        let options = CommandLine::options_of_a_folder(dir);
        (!options.is_empty()).then(|| {
            format!(
                "{} in {}, which an installed RuboCop would read there",
                options.join(" and "),
                crate::engine::relative(&absolute(&self.root), &dir.join(".rubocop"))
            )
        })
    }

    fn other_locked_version(&self, path: &Path, is_standard: bool) -> Option<Locked> {
        let dir = path.parent().filter(|_| !is_standard)?;
        self.locked_version(dir)
            .filter(|locked| locked.version != VERSION)
    }

    fn shortfall(&self, path: &Path, config: &Config) -> Option<ConfigError> {
        for warning in config.warnings() {
            note(warning.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        let config_file = self.store(path).config_path(path);
        let is_standard = config_file.as_deref().is_some_and(is_standard);
        let mut missing = gaps(config);
        let locked = self
            .other_locked_version(path, is_standard)
            .filter(|locked| config_file.is_some() || locked.is_asked_for);
        if let Some(locked) = &locked {
            missing.push(format!(
                "the locked RuboCop {}, in whose place rasp has {VERSION} built in",
                locked.version
            ));
        }
        if !is_standard {
            missing.extend(self.command_line.gaps());
            if (rubocop::is_chosen() || !missing.is_empty())
                && let Some(options) = self.options_beside(path)
            {
                missing.push(options);
            }
            if rubocop::is_chosen() && !self.command_line.held_back.is_empty() {
                missing.push(format!(
                    "the RuboCop that RASP_RUBOCOP names, which rasp does not run with {}",
                    self.command_line.held_back.join(" and ")
                ));
            }
        }
        if missing.is_empty() {
            return None;
        }
        let named = config_file.map_or_else(
            || self.source_of_gaps(locked.map(|locked| locked.file)),
            PathBuf::from,
        );
        let missing = missing.join(", ");
        if self.settings.allow_unfollowed_settings {
            note(format!(
                "{}: rasp did not follow {missing}, and allow_unfollowed_settings accepts that",
                crate::engine::relative(&absolute(Path::new(".")), &named)
            ));
            return None;
        }
        let remedy = match (is_standard, self.command_line.held_back.is_empty()) {
            (true, _) => "Run standardrb".to_owned(),
            (false, true) => "Install RuboCop and what the configuration asks for".to_owned(),
            (false, false) => format!(
                "Take {} out of .rubocop and RUBOCOP_OPTS",
                self.command_line.held_back.join(" and ")
            ),
        };
        Some(ConfigError::new(
            named,
            format!(
                "rasp did not follow {missing}, so the Ruby files that use this configuration were not fully checked and are not rewritten. {remedy}, or set allow_unfollowed_settings = true under [ruby] in rasp.toml to accept this"
            ),
        ))
    }

    fn source_of_gaps(&self, lockfile: Option<PathBuf>) -> PathBuf {
        let name = if self.command_line.in_file.is_empty() {
            "RUBOCOP_OPTS"
        } else {
            ".rubocop"
        };
        lockfile.unwrap_or_else(|| absolute(&self.command_line.dir).join(name))
    }
}

fn gaps(config: &Config) -> Vec<String> {
    let mut cops = Vec::new();
    let mut settings = Vec::new();
    let mut versions = Vec::new();
    for item in config.unsupported() {
        match item {
            Unsupported::Plugin(name) | Unsupported::RequiredFile(name) => cops.push(name.clone()),
            Unsupported::Cop(_) => {}
            Unsupported::Erb { .. } | Unsupported::Remote(_) | Unsupported::Pattern { .. } => {
                settings.push(item.to_string());
            }
            Unsupported::GemVersion { gem, wanted, used } => versions.push(format!(
                "the locked {gem} {wanted}, in whose place rasp has {used} built in"
            )),
        }
    }
    let mut gaps = versions;
    if !cops.is_empty() {
        gaps.push(format!("the cops from {}", cops.join(", ")));
    }
    gaps.extend(settings);
    if matches!(
        config.all_cops().get("UseProjectIndex"),
        Some(Value::Bool(true))
    ) {
        gaps.push("UseProjectIndex, as rasp has no project index".to_owned());
    }
    gaps
}

fn note_left_alone(error: &ConfigError) {
    let here = absolute(Path::new("."));
    let config = crate::engine::relative(&here, &error.path);
    note(format!("{config}: {}", left_alone(error)));
}

fn left_alone(error: &ConfigError) -> String {
    format!(
        "{} The Ruby files that use this configuration were left alone",
        error.reason
    )
}

fn first_reason(error: &anyhow::Error) -> String {
    let reason = format!("{error:#}");
    reason
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

fn note_fallback(error: &anyhow::Error) {
    note(format!(
        "rasp used its built-in cops, because the installed RuboCop could not run: {}",
        first_reason(error)
    ));
}

fn with_failure(shortfall: &ConfigError, error: &anyhow::Error) -> ConfigError {
    ConfigError::new(
        shortfall.path.clone(),
        format!(
            "{} (the installed RuboCop could not run: {})",
            shortfall.reason,
            first_reason(error)
        ),
    )
}

pub(crate) fn note_skipped_links(
    root: &Path,
    targets: &[PathBuf],
    checked: &HashSet<&Path>,
    files: &crate::config::Files,
) {
    let named_ruby = |file: &Path| {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(is_ruby)
    };
    let is_ruby_project = root.join(".rubocop.yml").is_file() || root.join("Gemfile").is_file();
    if !is_ruby_project && !checked.iter().any(|file| named_ruby(file)) {
        return;
    }
    let Ok(excluded) = crate::config::globset(&files.exclude) else {
        return;
    };
    let configs = LazyLock::new(|| Configs::new(root, false, RubySettings::default()));
    let links = Links {
        root,
        targets,
        checked,
        vendored: files.vendored,
    };
    let is_checked = |file: &Path| named_ruby(file) || is_script(file);
    let is_left_out = |file: &Path| {
        excluded.is_match(crate::engine::relative(root, file))
            || configs
                .at_run_folder(file)
                .is_some_and(|config| config.file_excluded(file))
    };
    for skipped in links.skipped(is_checked, is_left_out) {
        note(skipped);
    }
}

pub(crate) fn excludes_link(root: &Path, link: &Path) -> bool {
    let is_ruby_file = link
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_ruby)
        || is_script(link);
    is_ruby_file
        && Configs::new(root, false, RubySettings::default())
            .at_run_folder(link)
            .is_some_and(|config| config.file_excluded(link))
}

pub(crate) fn has_result_options() -> bool {
    CommandLine::read(Path::new("."), true).changes_results()
}

pub(crate) fn needs_rubocop(files: &[PathBuf], settings: RubySettings) -> bool {
    let configs = Configs::new(Path::new("."), true, settings);
    rubocop::available()
        && files.par_iter().any(|file| {
            let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
            matches!(configs.choose(&file), Ok(Engine::Installed(_)))
        })
}

fn is_skipped(config: &Config, path: &Path, is_script: impl Fn() -> bool) -> bool {
    let is_visible_script = || is_script() && !config.is_in_hidden_folder(path);
    let is_linked_from_outside = || {
        config.path_relative_to_config(path).starts_with("../")
            && !config.is_in_hidden_folder(path)
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_ruby)
    };
    config.file_excluded(path)
        || !(config.file_to_include(path) || is_linked_from_outside() || is_visible_script())
}

fn is_file_skipped(config: &Config, path: &Path) -> bool {
    is_skipped(config, path, || is_script(path))
}

fn explain(path: &Path, text: &str, error: Error) -> anyhow::Error {
    match error {
        Error::Syntax(errors) => {
            let source = Source::new(&path.to_string_lossy(), text.to_owned());
            let Some(first) = errors.first() else {
                return anyhow!("the syntax is invalid");
            };
            let at = source.range(first.begin as usize, first.end as usize);
            anyhow!("{}:{}: {}", at.line(), at.column() + 1, first.message)
        }
        Error::BrokenByCorrection(_) => {
            anyhow!("left unchanged, because the corrections would break its syntax")
        }
        Error::Config(message) | Error::Encoding(message) => anyhow!("{message}"),
    }
}

fn check_corrections(outcome: &Outcome) -> Result<()> {
    if let Some(cops) = &outcome.endless {
        bail!(
            "left unchanged, because the corrections of {} undo each other",
            cops.join(" and ")
        );
    }
    Ok(())
}

fn why_unreadable(path: &Path, text: &str, config: &Config) -> Option<String> {
    if text.contains("<%") && text.contains("%>") {
        return Some(
            "this is a template and not plain Ruby, so it was not formatted; exclude it in .rubocop.yml"
                .to_owned(),
        );
    }
    let version = config.target_ruby_version();
    let source = Source::new(&path.to_string_lossy(), text.to_owned());
    let setting = if config.is_standard() {
        "ruby_version in .standard.yml"
    } else {
        "TargetRubyVersion in .rubocop.yml"
    };
    (version < NEWEST_RUBY && parse(&source, NEWEST_RUBY).is_valid()).then(|| {
        format!(
            "this needs a newer Ruby than {}.{}, the version RuboCop finds for it, so it was not formatted; set {setting}",
            version.div_euclid(10),
            version.rem_euclid(10)
        )
    })
}

fn format_built_in(path: &Path, text: &str, config: &Config) -> Result<String> {
    _ = take_given_up();
    let skipped = is_skipped(config, path, || is_script_text(path, text));
    if take_given_up() {
        bail!(GAVE_UP);
    }
    if skipped {
        return Ok(text.to_owned());
    }
    let request = Request {
        only: &["Layout"],
        options: Options {
            autocorrect: true,
            stdin: true,
            keep_code: true,
            ..Options::default()
        },
        ..Request::default()
    };
    let outcome = match run(&path.to_string_lossy(), text, config, request) {
        Ok(outcome) => outcome,
        Err(error @ Error::Syntax(_)) => {
            return Err(why_unreadable(path, text, config)
                .map_or_else(|| explain(path, text, error), |reason| anyhow!(reason)));
        }
        Err(error) => return Err(explain(path, text, error)),
    };
    if take_given_up() {
        bail!(GAVE_UP);
    }
    check_corrections(&outcome)?;
    let changes_encoding = outcome
        .output
        .as_ref()
        .is_some_and(|output| encoding::changes(text, output));
    if !outcome.same_meaning || changes_encoding {
        bail!("left unchanged, because the layout corrections would change what the code does");
    }
    let output = outcome
        .output
        .filter(|output| !output.trim().is_empty() || text.trim().is_empty())
        .map(|output| with_data(text, output));
    Ok(output.unwrap_or_else(|| text.to_owned()))
}

fn has_windows_data(text: &str) -> bool {
    text.split_once("__END__")
        .is_some_and(|(_, rest)| rest.contains("\r\n"))
}

fn data_at(text: &str) -> Option<usize> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        if line.trim_end_matches(['\r', '\n']) == "__END__" {
            let program = Source::new("", text.get(..start)?.to_owned());
            if parse(&program, NEWEST_RUBY).is_valid() {
                return Some(at);
            }
        }
    }
    None
}

pub(super) fn with_data(before: &str, mut after: String) -> String {
    if !has_windows_data(before) {
        return after;
    }
    let data = data_at(before).and_then(|at| before.get(at..));
    if let (Some(data), Some(at)) = (data, data_at(&after)) {
        after.truncate(at);
        after.push_str(data);
    }
    after
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_same_program(before: &str, after: &str) -> bool {
    let meaning = |text: &str| {
        let source = Source::new("", text.to_owned());
        let parsed = parse(&source, NEWEST_RUBY);
        parsed.is_valid().then(|| fingerprint(parsed.tree.root()))
    };
    before == after || meaning(before).is_none_or(|before| meaning(after) == Some(before))
}

fn unfollowed(path: &Path, text: &str, config: &Config, error: ConfigError) -> Result<String> {
    if is_skipped(config, path, || is_script_text(path, text)) {
        return Ok(text.to_owned());
    }
    Err(error.into())
}

fn without_rubocop(
    configs: &Configs,
    path: &Path,
    text: &str,
    result: Result<String>,
    fallback: Chosen<Arc<Config>>,
) -> std::result::Result<Arc<Config>, Result<String>> {
    let error = match result {
        Ok(after) if is_same_program(text, &after) && !encoding::changes(text, &after) => {
            record(path, true);
            return Err(Ok(with_data(text, after)));
        }
        Ok(_) => anyhow!("rubocop printed code that does something else"),
        Err(error) if error.is::<crate::child::Stopped>() => return Err(Err(error)),
        Err(error) => error,
    };
    record(path, false);
    match fallback {
        Ok(_) if rubocop::is_chosen() => Err(Err(error)),
        Ok(config) => configs
            .shortfall(path, &config)
            .filter(|_| !is_skipped(&config, path, || is_script_text(path, text)))
            .map_or_else(
                || {
                    note_fallback(&error);
                    Ok(config)
                },
                |shortfall| Err(Err(with_failure(&shortfall, &error).into())),
            ),
        Err(_) if error.is::<ConfigError>() => Err(Err(error)),
        Err(refused) => Err(Err(refused.into())),
    }
}

impl Configs {
    const fn run_alone(&self) -> bool {
        self.command_line.changes_results()
    }

    fn format_installed(&self, path: &Path, text: &str) -> Result<String> {
        if self.run_alone() {
            rubocop::format_from(&absolute(&self.command_line.dir), path, text)
        } else {
            rubocop::format(path, text)
        }
    }
}

pub(crate) fn format(path: &Path, text: &str, settings: RubySettings) -> Result<String> {
    let at = absolute(path);
    let configs = Configs::new(Path::new("."), true, settings);
    let config = match configs.choose(&at)? {
        Engine::BuiltIn(config) => config,
        Engine::Partial(config, error) => return unfollowed(&at, text, &config, error),
        Engine::Left(error) => {
            note_left_alone(&error);
            return Ok(text.to_owned());
        }
        Engine::Installed(fallback) => {
            let result = configs.format_installed(&at, text);
            match without_rubocop(&configs, &at, text, result, fallback) {
                Ok(config) => config,
                Err(result) => return result,
            }
        }
    };
    crate::fmt::on_large_stack(|| format_built_in(&at, text, &config))?
}

pub(crate) fn format_all(files: &[(&Path, &str)], settings: RubySettings) -> Vec<Result<String>> {
    let configs = Configs::new(Path::new("."), true, settings);
    let format = || {
        let engines: Vec<Chosen> = files
            .par_iter()
            .map(|(path, _)| configs.choose(&absolute(path)))
            .collect();
        let installed: Vec<usize> = engines
            .iter()
            .enumerate()
            .filter(|(_, engine)| matches!(engine, Ok(Engine::Installed(_))))
            .map(|(index, _)| index)
            .collect();
        let sources: Vec<(&Path, &str)> = installed
            .iter()
            .filter_map(|index| files.get(*index).copied())
            .collect();
        let results: Vec<Result<String>> = if configs.run_alone() {
            sources
                .par_iter()
                .map(|(path, text)| configs.format_installed(&absolute(path), text))
                .collect()
        } else {
            rubocop::format_all(&sources)
        };
        let mut answers: HashMap<usize, Result<String>> =
            installed.into_iter().zip(results).collect();
        let work: Vec<_> = files
            .iter()
            .zip(engines)
            .enumerate()
            .map(|(index, (file, engine))| (file, engine, answers.remove(&index)))
            .collect();
        work.into_par_iter()
            .map(|((path, text), engine, answer)| {
                let config = match (engine?, answer) {
                    (Engine::BuiltIn(config), _) => config,
                    (Engine::Partial(config, error), _) => {
                        return unfollowed(&absolute(path), text, &config, error);
                    }
                    (Engine::Left(error), _) => {
                        note_left_alone(&error);
                        return Ok((*text).to_owned());
                    }
                    (Engine::Installed(fallback), answer) => {
                        let answer =
                            answer.unwrap_or_else(|| Err(anyhow!("RuboCop returned no result")));
                        match without_rubocop(&configs, path, text, answer, fallback) {
                            Ok(config) => config,
                            Err(result) => return result,
                        }
                    }
                };
                format_built_in(&absolute(path), text, &config)
            })
            .collect()
    };
    let formatted = crate::fmt::on_large_stacks(format);
    formatted.unwrap_or_else(|error| {
        let reason = format!("{error:#}");
        files.iter().map(|_| Err(anyhow!("{reason}"))).collect()
    })
}

#[cfg(unix)]
fn make_executable(file: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut permissions = std::fs::metadata(file)?.permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    std::fs::set_permissions(file, permissions)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

fn fix_file(root: &Path, file: &Path, config: &Config) -> Result<bool> {
    let rel = crate::engine::relative(root, file);
    let path = Path::new(&rel);
    let Ok(text) = String::from_utf8(std::fs::read(file)?) else {
        bail!("left unchanged, because it is not UTF-8 text");
    };
    let request = Request {
        options: Options {
            autocorrect: true,
            safe: true,
            keep_code: true,
            ..Options::default()
        },
        ..Request::default()
    };
    _ = take_given_up();
    let outcome = match run(&rel, &text, config, request) {
        Ok(outcome) => outcome,
        Err(Error::Syntax(_)) => return Ok(false),
        Err(error) => return Err(explain(path, &text, error)),
    };
    if take_given_up() {
        bail!(GAVE_UP);
    }
    check_corrections(&outcome)?;
    if outcome.make_executable {
        make_executable(file)?;
    }
    let Some(output) = &outcome.output else {
        return Ok(false);
    };
    if output.trim().is_empty() {
        bail!("left unchanged, because the corrections would empty it");
    }
    if encoding::changes(&text, output) {
        bail!("left unchanged, because the corrections would change the encoding of its text");
    }
    let output = with_data(&text, output.clone());
    if output == text {
        return Ok(false);
    }
    crate::engine::overwrite(file, &text, &output)
        .map_err(|error| crate::engine::Unsaved::new(file, error))?;
    Ok(true)
}

struct Split {
    built_in: Vec<(PathBuf, Arc<Config>)>,
    partial: Vec<(PathBuf, Arc<Config>)>,
    installed: Vec<(PathBuf, Chosen<Arc<Config>>)>,
    refused: Vec<ConfigError>,
    left: BTreeMap<PathBuf, String>,
}

fn split(root: &Path, files: &[PathBuf], settings: RubySettings) -> Split {
    let configs = Configs::new(root, false, settings);
    let engines: Vec<(&PathBuf, Chosen)> = files
        .par_iter()
        .filter_map(|file| {
            _ = take_given_up();
            let engine = configs
                .at_run_folder(file)
                .is_none_or(|config| !is_file_skipped(&config, file))
                .then(|| configs.choose(file));
            if take_given_up() {
                let gave_up = ConfigError::new(file.clone(), GAVE_UP.to_owned());
                return Some((file, Err(gave_up)));
            }
            engine.map(|engine| (file, engine))
        })
        .collect();
    let mut split = Split {
        built_in: Vec::new(),
        partial: Vec::new(),
        installed: Vec::new(),
        refused: Vec::new(),
        left: BTreeMap::new(),
    };
    for (file, engine) in engines {
        match engine {
            Ok(Engine::Partial(config, _))
                if config.is_standard() && is_file_skipped(&config, file) => {}
            Ok(Engine::Partial(config, error)) => {
                split.partial.push((file.clone(), config));
                split.refuse(error);
            }
            Ok(Engine::BuiltIn(config))
                if config.is_standard() && is_file_skipped(&config, file) => {}
            Ok(Engine::BuiltIn(config)) => split.built_in.push((file.clone(), config)),
            Ok(Engine::Installed(fallback)) => split.installed.push((file.clone(), fallback)),
            Ok(Engine::Left(error)) => {
                let reason = left_alone(&error);
                drop(split.left.insert(error.path, reason));
            }
            Err(error) => split.refuse(error),
        }
    }
    split
}

impl Split {
    fn refuse(&mut self, error: ConfigError) {
        if !self.refused.iter().any(|known| known.path == error.path) {
            self.refused.push(error);
        }
    }

    fn run_installed<T>(
        &mut self,
        configs: &Configs,
        run: impl Fn(&[PathBuf]) -> Result<T>,
    ) -> Result<Option<T>> {
        if self.installed.is_empty() {
            return Ok(None);
        }
        let error = match run(&self.installed_files()) {
            Ok(done) => return Ok(Some(done)),
            Err(error) => error,
        };
        let count = self.installed.len();
        for (file, fallback) in std::mem::take(&mut self.installed) {
            match fallback {
                Ok(config) => self.installed.push((file, Ok(config))),
                Err(refused) => self.refuse(refused),
            }
        }
        if self.installed.is_empty() {
            return Ok(None);
        }
        let error = if self.installed.len() < count {
            match run(&self.installed_files()) {
                Ok(done) => return Ok(Some(done)),
                Err(error) => error,
            }
        } else {
            error
        };
        if rubocop::is_chosen() {
            return Err(error);
        }
        for (file, fallback) in std::mem::take(&mut self.installed) {
            let Ok(config) = fallback else {
                continue;
            };
            if let Some(shortfall) = configs.shortfall(&file, &config) {
                self.partial.push((file, config));
                self.refuse(with_failure(&shortfall, &error));
            } else {
                note_fallback(&error);
                self.built_in.push((file, config));
            }
        }
        Ok(None)
    }

    fn installed_files(&self) -> Vec<PathBuf> {
        self.installed
            .iter()
            .map(|(file, _)| file.clone())
            .collect()
    }
}

pub(crate) fn fix(root: &Path, files: &[PathBuf], settings: RubySettings) -> Fixed {
    let mut split = split(root, files, settings);
    let configs = Configs::new(root, false, settings);
    let mut fixed = Fixed::default();
    match split.run_installed(&configs, |files| rubocop::fix(root, files)) {
        Ok(installed) => fixed = installed.unwrap_or_default(),
        Err(error) => fixed.fail(error),
    }
    let results: Result<Vec<_>> = crate::fmt::on_large_stacks(|| {
        split
            .built_in
            .par_iter()
            .map(|(file, config)| (file, fix_file(root, file, config)))
            .collect()
    });
    for (file, result) in results.unwrap_or_else(|error| {
        fixed.fail(error);
        Vec::new()
    }) {
        match result {
            Ok(is_fixed) => fixed.files += usize::from(is_fixed),
            Err(error) if error.is::<crate::engine::Unsaved>() => fixed.fail(error),
            Err(error) => fixed.note(format!(
                "{}: {error:#}",
                crate::engine::relative(root, file)
            )),
        }
    }
    fixed
}

fn found(path: &str, offense: Offense) -> Found {
    let (end_line, end_column) = if offense.last_column == 0 && offense.last_line > offense.line {
        (offense.last_line, 1)
    } else {
        (offense.last_line, offense.last_column)
    };
    Found {
        rule: format!("rubocop/{}", offense.cop),
        severity: if offense.severity >= CopSeverity::Warning {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: path.to_owned(),
        line: offense.line,
        column: offense.column + 1,
        end_line,
        end_column,
        message: offense.message,
        fixes: Vec::new(),
    }
}

fn lint_file(rel: &str, file: &Path, config: &Config) -> Result<Inspected> {
    let path = Path::new(rel);
    runner::lint(rel, std::fs::read(file)?, config).map_err(|error| match error {
        Error::Config(reason) => {
            let file = PathBuf::from(config.loaded_path().unwrap_or(".rubocop.yml"));
            ConfigError::new(file, reason).into()
        }
        error => explain(path, "", error),
    })
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], settings: RubySettings) -> Result<Linted> {
    let mut split = split(root, files, settings);
    let configs = Configs::new(root, false, settings);
    let mut linted = Linted::default();
    match split.run_installed(&configs, |files| rubocop::lint(root, files)) {
        Ok(found) => linted.found = found.unwrap_or_default(),
        Err(error) if split.refused.is_empty() => return Err(error),
        Err(error) => linted.failed.push(FileFailure {
            tool: "rubocop",
            path: ".".to_owned(),
            reason: format!("{error:#}"),
        }),
    }
    let results: Vec<_> = crate::fmt::on_large_stacks(|| {
        split
            .built_in
            .par_iter()
            .chain(&split.partial)
            .map(|(file, config)| {
                let rel = crate::engine::relative(root, file);
                _ = take_given_up();
                let inspected = lint_file(&rel, file, config);
                (file, rel, inspected, take_given_up())
            })
            .collect()
    })?;
    linted.refused = split.refused;
    for (config, reason) in split.left {
        linted.failed.push(FileFailure {
            tool: "rubocop",
            path: crate::engine::relative(root, &config),
            reason,
        });
    }
    for (file, path, inspected, gave_up) in results {
        let mut unchecked = Vec::new();
        if gave_up {
            unchecked.push(GAVE_UP.to_owned());
        }
        match inspected {
            Ok(inspected) => {
                for failure in inspected.failures {
                    unchecked.push(format!(
                        "{} stopped at line {}, as it does in RuboCop, so findings may be missing",
                        failure.cop, failure.line
                    ));
                }
                let offenses = inspected.offenses.into_iter();
                linted
                    .found
                    .extend(offenses.map(|offense| found(&path, offense)));
            }
            Err(error) => match error.downcast::<ConfigError>() {
                Ok(config) => {
                    if !linted.refused.iter().any(|known| known.path == config.path) {
                        linted.refused.push(config);
                    }
                }
                Err(error) => unchecked.push(format!("{error:#}")),
            },
        }
        if !unchecked.is_empty() {
            linted
                .refused
                .push(ConfigError::new(file.clone(), unchecked.join("; ")));
        }
    }
    Ok(linted)
}
