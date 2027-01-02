use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

use anyhow::{Context as _, Result, anyhow, bail};
use rasp_ruby::config::{
    Config, ConfigError as LoadError, ConfigStore, Environment, Options as ConfigOptions,
    Unsupported, Value, is_standard,
};
use rasp_ruby::cop::{Offense, Options, Severity as CopSeverity, Status};
use rasp_ruby::encoding;
use rasp_ruby::meaning::fingerprint_without_layout_of_texts;
use rasp_ruby::parse::parse;
use rasp_ruby::ruby_regex::take_given_up;
use rasp_ruby::runner::{self, Error, Linted as Inspected, Outcome, Request, run};
use rasp_ruby::source::Source;
use rayon::prelude::*;

use super::batches::{Formatted, Results, Source as SourceFile};
use super::lint_cache::Linted;
use super::ruby_follow::{CommandLine, Links, OPTIONS_FILE, RubySettings};
use super::{Corrected, FileFailure, Fixed, Found, Unusable, begin, rubocop};
use crate::diagnostic::Severity;
use crate::fmt::LeftAlone;
use crate::fmt::discover::ConfigError;
use crate::skipped::Skipped;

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
    let is_russian_document =
        |stem: &str, ext: &str| ext == "ru" && stem.starts_with(char::is_uppercase);
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| EXTENSIONS.contains(&ext) && !is_russian_document(stem, ext))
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
        && !crate::engine::is_stream(path)
        && path.is_file()
        && crate::skipped::named(
            path,
            rasp_write::once_let_go(path, || {
                start.clear();
                std::fs::File::open(path)?.take(256).read_to_end(&mut start)
            }),
        )
        .is_ok()
        && runs_ruby(&start)
}

pub(crate) fn is_script_text(path: &Path, text: &str) -> bool {
    may_be_script(path) && runs_ruby(text.as_bytes())
}

const TOOL: &str = "rubocop";
const VERSION: &str = "1.93.0";
const GAVE_UP: &str = "a pattern, such as one in AllowedPatterns of a RuboCop configuration, took too long on some text, so this file was not fully checked";
const NEWEST_RUBY: u16 = 40;
const RUBIES: [u16; 14] = [20, 21, 22, 23, 24, 25, 26, 27, 30, 31, 32, 33, 34, 40];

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
    ignores_parents: bool,
}

struct Configs {
    root: PathBuf,
    beside_files: bool,
    settings: RubySettings,
    chosen: Mutex<HashMap<PathBuf, Arc<OnceLock<Chosen>>>>,
    bases: Mutex<HashMap<PathBuf, Base>>,
    stores: Mutex<HashMap<Base, Arc<ConfigStore>>>,
    lines: Mutex<HashMap<PathBuf, Arc<CommandLine>>>,
    excluded: Mutex<HashMap<PathBuf, Result<bool, Arc<anyhow::Error>>>>,
    locked: Mutex<HashMap<PathBuf, Option<Locked>>>,
}

fn known_or<T: Clone>(
    known: &Mutex<HashMap<PathBuf, T>>,
    dir: &Path,
    find: impl FnOnce() -> T,
) -> T {
    let lock = || known.lock().unwrap_or_else(PoisonError::into_inner);
    let found = lock().get(dir).cloned();
    found.unwrap_or_else(|| {
        let found = find();
        lock().entry(dir.to_path_buf()).or_insert(found).clone()
    })
}

const ODD_FOLDER: &str =
    "cannot be read, because the path of its folder is not valid UTF-8; rename the folder";

impl Configs {
    fn new(root: &Path, beside_files: bool, settings: RubySettings) -> Self {
        Self {
            root: root.to_path_buf(),
            beside_files,
            settings,
            chosen: Mutex::default(),
            bases: Mutex::default(),
            stores: Mutex::default(),
            lines: Mutex::default(),
            excluded: Mutex::default(),
            locked: Mutex::default(),
        }
    }

    fn find_base(&self, path: &Path) -> Base {
        let ignores_parents = self.command_line(path).ignores_parents();
        if !self.beside_files {
            return Base {
                dir: rubocop::project_folder(&self.root, path).to_path_buf(),
                beside_files: false,
                ignores_parents,
            };
        }
        let from_outside = || {
            path.parent()
                .filter(|_| rubocop::has_config_outside_its_repository(path))
        };
        if let Some(dir) = rubocop::config_folder(path).or_else(from_outside) {
            return Base {
                dir: dir.to_path_buf(),
                beside_files: false,
                ignores_parents,
            };
        }
        let project = rubocop::nearest(path, &mut HashMap::new(), rubocop::is_project);
        Base {
            dir: project.unwrap_or(&self.root).to_path_buf(),
            beside_files: true,
            ignores_parents,
        }
    }

    fn base(&self, path: &Path) -> Base {
        let folder = path.parent().unwrap_or(&self.root);
        known_or(&self.bases, folder, || self.find_base(path))
    }

    fn command_line(&self, path: &Path) -> Arc<CommandLine> {
        let folder = path.parent().unwrap_or(&self.root);
        known_or(&self.lines, folder, || {
            Arc::new(if self.beside_files {
                let dir = rubocop::run_folder(path);
                let root = absolute(&self.root);
                let project = Some(rubocop::project_folder(&root, path));
                let project = project.filter(|project| path.starts_with(project));
                CommandLine::for_fmt(dir, project.unwrap_or(dir))
            } else {
                CommandLine::for_lint(rubocop::project_folder(&self.root, path))
            })
        })
    }

    fn options_file(&self, line: &CommandLine) -> String {
        crate::engine::relative(
            &absolute(&self.root),
            &absolute(&line.dir).join(OPTIONS_FILE),
        )
    }

    fn config_of_excludes(&self, path: &Path) -> Option<Arc<Config>> {
        let store = self.store(path);
        let unreadable = self.unreadable_config(path);
        let is_own_standard = || {
            let own = unreadable.as_ref().map(|config| config.to_string_lossy());
            own.map(Cow::into_owned)
                .or_else(|| store.config_path(path))
                .is_some_and(|config| is_standard(&config))
        };
        if !self.command_line(path).ignores_parents() || is_own_standard() {
            return self.config_of_run_folder(path);
        }
        store.for_file(path).ok().filter(|_| unreadable.is_none())
    }

    fn config_of_run_folder(&self, path: &Path) -> Option<Arc<Config>> {
        let is_odd = self.base(path).dir.to_str().is_none();
        if is_odd && self.unreadable_config(path).is_some() {
            return None;
        }
        self.store(path).for_pwd().ok()
    }

    fn unreadable_config(&self, path: &Path) -> Option<PathBuf> {
        let has_odd_folder = path.parent().is_some_and(|dir| dir.to_str().is_none());
        has_odd_folder
            .then(|| rubocop::unreadable_config(path, &absolute(&self.base(path).dir)))
            .flatten()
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
                        ignore_parent_exclusion: base.ignores_parents,
                        files_from: Some(absolute(&self.root)),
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
        if let Some(config) = self.unreadable_config(path) {
            return Err(ConfigError::new(config, ODD_FOLDER.to_owned()));
        }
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

    fn leaves_out(&self, path: &Path) -> bool {
        let excludes = self.config_of_excludes(path);
        excludes.is_some_and(|config| config.file_excluded(path))
            || self
                .config_of_run_folder(path)
                .is_some_and(|config| !is_included(&config, path, || is_script(path)))
    }

    fn excludes(&self, path: &Path) -> bool {
        !self.command_line(path).replaces_the_excludes()
            && self
                .config_of_excludes(path)
                .is_some_and(|config| config.file_excluded(path))
    }

    fn decide(&self, path: &Path) -> Chosen {
        let store = self.store(path);
        let loaded = store.for_file(path);
        let needs_gem = matches!(loaded, Err(LoadError::MissingGem(_)));
        let config = loaded.map_err(|error| {
            let file = store.config_path(path).unwrap_or_default();
            let reason = error.to_string();
            let reason = reason.strip_prefix(&format!("{file}: ")).unwrap_or(&reason);
            let reason = reason.replacen("\n(obsolete", " (obsolete", 1);
            let hint = path.parent().and_then(rubocop::bundle_hint);
            let hint = hint.map_or_default(|hint| format!(" ({hint})"));
            let (first, rest) = reason.split_at(reason.find('\n').unwrap_or(reason.len()));
            ConfigError::new(PathBuf::from(&file), format!("{first}{hint}{rest}"))
        });
        let is_standard = store
            .config_path(path)
            .is_some_and(|path| is_standard(&path));
        let line = self.command_line(path);
        let may_run = line.held_back.is_empty() && !is_kept_from_running(path);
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
        let has_gaps = !gaps(&config).is_empty() || (!is_standard && line.changes_results());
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
        let line = self.command_line(path);
        let options_file = self.options_file(&line);
        if !is_standard {
            missing.extend(line.gaps(&options_file));
            if rubocop::is_chosen() && !line.held_back.is_empty() {
                missing.push(format!(
                    "the RuboCop that RASP_RUBOCOP names, which rasp does not run with {}",
                    line.held_back.join(" and ")
                ));
            }
        }
        if missing.is_empty() {
            return None;
        }
        let named = config_file.map_or_else(
            || locked.map_or_else(|| absolute(&line.source_of_gaps()), |locked| locked.file),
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
        let remedy = match (is_standard, line.held_back.is_empty()) {
            (true, _) => "Run standardrb".to_owned(),
            (false, true) if is_kept_from_running(path) => format!(
                "Only RuboCop follows that, and with this configuration it can run code of the project, which `rasp fmt` never does; {}",
                crate::project_code::WAY_OUT
            ),
            (false, true) => "Install RuboCop and what the configuration asks for".to_owned(),
            (false, false) => format!(
                "Take {} out of {options_file} and RUBOCOP_OPTS",
                line.held_back.join(" and ")
            ),
        };
        Some(ConfigError::new(
            named,
            format!(
                "rasp did not follow {missing}, so the Ruby files that use this configuration were not fully checked and are not rewritten. {remedy}, or set allow_unfollowed_settings = true under [ruby] in rasp.toml to accept this"
            ),
        ))
    }
}

fn is_kept_from_running(path: &Path) -> bool {
    crate::project_code::is_refused() && rubocop::code::is_in_the_setup_of(path)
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

fn note_left_alone(error: &ConfigError) -> anyhow::Error {
    let here = absolute(Path::new("."));
    let config = crate::engine::relative(&here, &error.path);
    note(format!("{config}: {}", left_alone(error)));
    LeftAlone::new(format!(
        "uses {config}, which cannot be used without a gem that is missing"
    ))
    .into()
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
    tree: &crate::config::Tree,
) -> Result<()> {
    let named_ruby = |file: &Path| {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(is_ruby)
    };
    let is_ruby_project = rasp_write::is_there(&root.join(".rubocop.yml"))
        || rasp_write::is_there(&root.join("Gemfile"));
    if !is_ruby_project && !checked.iter().any(|file| named_ruby(file)) {
        return Ok(());
    }
    let configs = LazyLock::new(|| Configs::new(root, false, RubySettings::default()));
    let links = Links {
        root,
        targets,
        checked,
        vendored: tree.home(root)?.config.files.vendored,
    };
    let is_checked = |file: &Path| named_ruby(file) || is_script(file);
    let is_left_out = |file: &Path| {
        tree.home(file.parent().unwrap_or(root))
            .is_ok_and(|home| home.excludes(file))
            || excludes(&configs, file)
    };
    for skipped in links.skipped(is_checked, is_left_out) {
        note(skipped);
    }
    Ok(())
}

pub(crate) fn excludes_link(root: &Path, link: &Path) -> bool {
    let is_ruby_file = link
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_ruby)
        || is_script(link);
    is_ruby_file && excludes(&Configs::new(root, false, RubySettings::default()), link)
}

fn excludes(configs: &Configs, file: &Path) -> bool {
    rasp_crash::working(TOOL, file).is_some_and(|_working| configs.excludes(file))
}

pub(crate) fn leaves_out(path: &Path) -> bool {
    let path = absolute(path);
    let configs = Configs::new(Path::new("."), true, RubySettings::default());
    match configs.choose(&path) {
        Ok(Engine::Installed(_)) => rubocop::leaves_out(&path),
        _ => configs.leaves_out(&path),
    }
}

pub(crate) fn has_result_options(files: &[PathBuf]) -> bool {
    let configs = Configs::new(Path::new("."), true, RubySettings::default());
    files
        .par_iter()
        .any(|file| configs.command_line(&absolute(file)).changes_results())
}

pub(crate) fn needs_rubocop(files: &[PathBuf], settings: RubySettings) -> bool {
    let configs = Configs::new(Path::new("."), true, settings);
    rubocop::available()
        && files.par_iter().any(|file| {
            rasp_crash::working(TOOL, file).is_some_and(|_working| {
                matches!(configs.choose(&absolute(file)), Ok(Engine::Installed(_)))
            })
        })
}

fn is_included(config: &Config, path: &Path, is_script: impl Fn() -> bool) -> bool {
    let is_visible_script = || is_script() && !config.is_in_hidden_folder(path);
    let is_linked_from_outside = || {
        config.path_relative_to_config(path).starts_with("../")
            && !config.is_in_hidden_folder(path)
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_ruby)
    };
    config.file_to_include(path)
        || config.hidden_file_to_include(path)
        || is_linked_from_outside()
        || is_visible_script()
}

fn is_skipped(config: &Config, path: &Path, is_script: impl Fn() -> bool) -> bool {
    config.file_excluded(path) || !is_included(config, path, is_script)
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

fn why_unreadable(path: &Path, text: &str, config: &Config) -> Option<anyhow::Error> {
    if text.contains("<%") && text.contains("%>") {
        return Some(anyhow!(
            "this is a template and not plain Ruby, so it was not formatted; exclude it in .rubocop.yml"
        ));
    }
    let used = config.target_ruby_version();
    let source = Source::new(&path.to_string_lossy(), text.to_owned());
    let (older, newer): (Vec<u16>, Vec<u16>) = RUBIES.iter().partition(|version| **version <= used);
    let version = newer
        .into_iter()
        .chain(older.into_iter().rev())
        .find(|version| *version != used && parse(&source, *version).is_valid())?;
    let version = format!("{}.{}", version.div_euclid(10), version.rem_euclid(10));
    let setting = if config.is_standard() {
        format!("`ruby_version: {version}` in .standard.yml")
    } else {
        format!("`TargetRubyVersion: {version}` under AllCops in .rubocop.yml")
    };
    let reason = format!(
        "is written for Ruby {version}, which is not the version RuboCop reads it as; set {setting}"
    );
    Some(LeftAlone::new(reason).into())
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
            return Err(
                why_unreadable(path, text, config).unwrap_or_else(|| explain(path, text, error))
            );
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
    if !outcome.same_comments {
        bail!("left unchanged, because the layout corrections would change a comment");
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
            let program = Source::new("", text.get(..start)?.to_owned()).with_heredocs_like_ruby();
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
    let parts: Vec<Component<'_>> = path.components().collect();
    let straight = || {
        let last = parts
            .iter()
            .rposition(|part| *part == Component::ParentDir)?;
        let (goes_up, rest) = parts.split_at_checked(last + 1)?;
        let folder = dunce::canonicalize(goes_up.iter().collect::<PathBuf>()).ok()?;
        Some(folder.join(rest.iter().collect::<PathBuf>()))
    };
    straight().unwrap_or_else(|| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()))
}

fn is_same_program(before: &str, after: &str) -> bool {
    let meaning = |text: &str| {
        let source = Source::new("", text.to_owned()).with_heredocs_like_ruby();
        let parsed = parse(&source, NEWEST_RUBY);
        parsed
            .is_valid()
            .then(|| fingerprint_without_layout_of_texts(parsed.tree.root()))
    };
    before == after || meaning(before).is_none_or(|before| meaning(after) == Some(before))
}

fn unfollowed(
    configs: &Configs,
    path: &Path,
    text: &str,
    config: &Config,
    error: ConfigError,
) -> Result<String> {
    if configs.leaves_alone(config, path, text) {
        return Ok(text.to_owned());
    }
    Err(error.into())
}

fn without_rubocop(
    configs: &Configs,
    path: &Path,
    text: &str,
    result: Result<Formatted>,
    fallback: Chosen<Arc<Config>>,
) -> std::result::Result<Arc<Config>, Result<Formatted>> {
    let error = match result {
        Ok(after)
            if is_same_program(text, &after.text) && !encoding::changes(text, &after.text) =>
        {
            record(path, true);
            return Err(Ok(Formatted {
                text: with_data(text, after.text),
                ..after
            }));
        }
        Ok(_) => anyhow!("rubocop printed code that does something else"),
        Err(error) if error.is::<crate::child::Stopped>() || error.is::<LeftAlone>() => {
            return Err(Err(error));
        }
        Err(error) => error,
    };
    record(path, false);
    match fallback {
        Ok(_) if rubocop::is_chosen() => Err(Err(error)),
        Ok(config) => {
            let shortfall = configs.shortfall(path, &config);
            match shortfall.filter(|_| !configs.leaves_alone(&config, path, text)) {
                None => {
                    note_fallback(&error);
                    Ok(config)
                }
                Some(_) if error.is::<rubocop::Unparsable>() => Err(Err(error)),
                Some(shortfall) => Err(Err(with_failure(&shortfall, &error).into())),
            }
        }
        Err(_) if error.is::<ConfigError>() || rubocop::is_chosen() => Err(Err(error)),
        Err(refused) => Err(Err(refused.into())),
    }
}

impl Configs {
    fn format_alone(&self, path: &Path, text: &str) -> Option<Result<String>> {
        let line = self.command_line(path);
        if !line.changes_results() {
            return None;
        }
        if self.checks_excludes_elsewhere(path) {
            match self.is_excluded(path) {
                Ok(false) => {}
                Ok(true) => return Some(Ok(text.to_owned())),
                Err(error) => return Some(Err(error)),
            }
        }
        Some(rubocop::format_from(&line.dir, path, text))
    }

    fn leaves_alone(&self, config: &Config, path: &Path, text: &str) -> bool {
        !self.command_line(path).replaces_the_excludes()
            && is_skipped(config, path, || is_script_text(path, text))
    }

    fn checks_excludes_elsewhere(&self, path: &Path) -> bool {
        let line = self.command_line(path);
        line.changes_results()
            && !line.replaces_the_excludes()
            && line.dir != rubocop::run_folder(path)
    }

    fn is_excluded(&self, path: &Path) -> Result<bool> {
        if let Some(config) = self.with_every_exclude(path) {
            return Ok(config.file_excluded(path));
        }
        let known = || self.known_excludes().get(path).cloned();
        let answer = known().or_else(|| {
            self.ask_for_excludes(&[path.to_path_buf()]);
            known()
        });
        answer
            .context("RuboCop did not say whether this file is excluded")?
            .map_err(|error| {
                error
                    .downcast_ref::<crate::child::Stopped>()
                    .cloned()
                    .map_or_else(|| anyhow!("{error:#}"), Into::into)
            })
    }

    fn known_excludes(&self) -> MutexGuard<'_, HashMap<PathBuf, Result<bool, Arc<anyhow::Error>>>> {
        self.excluded.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_every_exclude(&self, path: &Path) -> Option<Arc<Config>> {
        let is_harmless =
            |gap: &Unsupported| matches!(gap, Unsupported::Cop(_) | Unsupported::GemVersion { .. });
        self.config_of_excludes(path)
            .filter(|config| config.unsupported().iter().all(is_harmless))
    }

    fn ask_for_excludes(&self, files: &[PathBuf]) {
        let mut folders: BTreeMap<&Path, Vec<PathBuf>> = BTreeMap::new();
        for file in files {
            let _working = rasp_crash::working(TOOL, file);
            if self.checks_excludes_elsewhere(file) && self.with_every_exclude(file).is_none() {
                let folder = rubocop::run_folder(file);
                folders.entry(folder).or_default().push(file.clone());
            }
        }
        folders.into_par_iter().for_each(|(folder, files)| {
            let ignores_parents = files
                .first()
                .is_some_and(|file| self.command_line(file).ignores_parents());
            let answers = match rubocop::excluded(folder, &files, ignores_parents) {
                Ok(answers) => answers.into_iter().map(Ok).collect(),
                Err(error) => vec![Err(Arc::new(error)); files.len()],
            };
            self.known_excludes().extend(files.into_iter().zip(answers));
        });
    }
}

pub(crate) fn format(path: &Path, text: &str, settings: RubySettings) -> Result<String> {
    let at = absolute(path);
    let configs = Configs::new(Path::new("."), true, settings);
    let config = match configs.choose(&at)? {
        Engine::BuiltIn(config) => config,
        Engine::Partial(config, error) => return unfollowed(&configs, &at, text, &config, error),
        Engine::Left(error) => {
            return Err(note_left_alone(&error));
        }
        Engine::Installed(fallback) => {
            let result = configs
                .format_alone(&at, text)
                .unwrap_or_else(|| rubocop::format(&at, text));
            match without_rubocop(&configs, &at, text, result.map(Formatted::from), fallback) {
                Ok(config) => config,
                Err(result) => return result.map(|formatted| formatted.text),
            }
        }
    };
    crate::fmt::on_large_stack(|| format_built_in(&at, text, &config))?
}

pub(crate) fn format_all(files: &[SourceFile<'_>], settings: RubySettings) -> Results<Formatted> {
    let configs = Configs::new(Path::new("."), true, settings);
    let format = || {
        let engines: Vec<Chosen> = files
            .par_iter()
            .map(|(path, _)| {
                let _working = rasp_crash::working(TOOL, path);
                configs.choose(&absolute(path))
            })
            .collect();
        let installed: Vec<usize> = engines
            .iter()
            .enumerate()
            .filter(|(_, engine)| matches!(engine, Ok(Engine::Installed(_))))
            .map(|(index, _)| index)
            .collect();
        let sources: Vec<PathBuf> = installed
            .iter()
            .filter_map(|index| Some(absolute(files.get(*index)?.0)))
            .collect();
        configs.ask_for_excludes(&sources);
        let mut answers: HashMap<usize, Result<Formatted>> = installed
            .par_iter()
            .filter_map(|index| {
                let (path, text) = files.get(*index)?;
                let _working = rasp_crash::working(TOOL, path);
                let answer = configs.format_alone(&absolute(path), text)?;
                Some((*index, answer.map(Formatted::from)))
            })
            .collect();
        let together: Vec<(usize, SourceFile<'_>)> = installed
            .into_iter()
            .filter(|index| !answers.contains_key(index))
            .filter_map(|index| Some((index, *files.get(index)?)))
            .collect();
        let sources: Vec<SourceFile<'_>> = together.iter().map(|(_, source)| *source).collect();
        let results = rubocop::format_all(&sources);
        answers.extend(together.iter().map(|(index, _)| *index).zip(results));
        let work: Vec<_> = files
            .iter()
            .zip(engines)
            .enumerate()
            .map(|(index, (file, engine))| (file, engine, answers.remove(&index)))
            .collect();
        work.into_par_iter()
            .map(|((path, text), engine, answer)| {
                let _working = rasp_crash::working(TOOL, path);
                let config = match (engine?, answer) {
                    (Engine::BuiltIn(config), _) => config,
                    (Engine::Partial(config, error), _) => {
                        return unfollowed(&configs, &absolute(path), text, &config, error)
                            .map(Formatted::from);
                    }
                    (Engine::Left(error), _) => {
                        return Err(note_left_alone(&error));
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
                format_built_in(&absolute(path), text, &config).map(Formatted::from)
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
#[expect(clippy::unnecessary_wraps, reason = "it can fail on Unix")]
const fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

fn corrections() -> Request<'static> {
    Request {
        options: Options {
            autocorrect: true,
            safe: true,
            keep_code: true,
            ..Options::default()
        },
        ..Request::default()
    }
}

pub(crate) fn would_correct(
    root: &Path,
    files: &[PathBuf],
    settings: RubySettings,
) -> Result<BTreeSet<(String, String)>> {
    let mut split = split(root, files, settings);
    let configs = Configs::new(root, false, settings);
    let installed = split.run_installed(&configs, |files| rubocop::would_correct(root, files))?;
    let made: Vec<_> = crate::fmt::on_large_stacks(|| {
        split
            .built_in
            .par_iter()
            .filter_map(|(file, config)| {
                let _working = rasp_crash::working(TOOL, file);
                let rel = crate::engine::relative(root, file);
                let text = rasp_write::own_utf8(file)?;
                let outcome = run(&rel, &text, config, corrections()).ok()?;
                let made = outcome.offenses.into_iter();
                let made = made.filter(|offense| offense.status == Status::Corrected);
                let rules = made.map(|offense| format!("rubocop/{}", offense.cop));
                Some(rules.map(|rule| (rel.clone(), rule)).collect::<Vec<_>>())
            })
            .collect()
    })?;
    let mut found = installed.unwrap_or_default();
    found.extend(made.into_iter().flatten());
    Ok(found)
}

fn fix_file(root: &Path, file: &Path, config: &Config) -> Result<Option<Corrected>> {
    let _working = rasp_crash::working(TOOL, file);
    let rel = crate::engine::relative(root, file);
    let path = Path::new(&rel);
    let Ok(text) = String::from_utf8(rasp_write::read(file)?) else {
        bail!("left unchanged, because it is not UTF-8 text");
    };
    _ = take_given_up();
    let outcome = match run(&rel, &text, config, corrections()) {
        Ok(outcome) => outcome,
        Err(Error::Syntax(_)) => return Ok(None),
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
        return Ok(None);
    };
    if output.trim().is_empty() {
        bail!("left unchanged, because the corrections would empty it");
    }
    if encoding::changes(&text, output) {
        bail!("left unchanged, because the corrections would change the encoding of its text");
    }
    let output = with_data(&text, output.clone());
    if output == text {
        return Ok(None);
    }
    let made = outcome.offenses.iter();
    let made = made.filter(|offense| offense.status == Status::Corrected);
    Ok(Some(Corrected {
        problems: made.count(),
        path: file.to_path_buf(),
        before: text.into_bytes(),
        after: output.into_bytes(),
    }))
}

struct Split {
    built_in: Vec<(PathBuf, Arc<Config>)>,
    partial: Vec<(PathBuf, Arc<Config>)>,
    installed: Vec<(PathBuf, Chosen<Arc<Config>>)>,
    refused: Vec<ConfigError>,
    crashed: Vec<FileFailure>,
    unchecked: Vec<PathBuf>,
    excluded: Vec<PathBuf>,
    left: BTreeMap<PathBuf, (String, Vec<PathBuf>)>,
}

fn split(root: &Path, files: &[PathBuf], settings: RubySettings) -> Split {
    let configs = Configs::new(root, false, settings);
    let mut crashed = Vec::new();
    let mut whole = Vec::new();
    for file in files {
        match begin(TOOL, root, file) {
            Ok(_working) => whole.push(file),
            Err(failure) => crashed.push(failure),
        }
    }
    let engines: Vec<(&PathBuf, Option<Chosen>)> = whole
        .into_par_iter()
        .map(|file| {
            let _working = rasp_crash::working(TOOL, file);
            _ = take_given_up();
            let is_left_out = configs.leaves_out(file);
            let engine = if !is_left_out {
                Some(configs.choose(file))
            } else if configs.command_line(file).replaces_the_excludes() {
                match configs.choose(file) {
                    Ok(Engine::BuiltIn(_) | Engine::Left(_)) => None,
                    Ok(Engine::Partial(_, error)) => Some(Err(error)),
                    engine => Some(engine),
                }
            } else {
                None
            };
            if take_given_up() {
                let gave_up = ConfigError::new(file.clone(), GAVE_UP.to_owned());
                return (file, Some(Err(gave_up)));
            }
            (file, engine)
        })
        .collect();
    let mut split = Split {
        built_in: Vec::new(),
        partial: Vec::new(),
        installed: Vec::new(),
        refused: Vec::new(),
        crashed,
        unchecked: Vec::new(),
        excluded: Vec::new(),
        left: BTreeMap::new(),
    };
    for (file, engine) in engines {
        let _working = rasp_crash::working(TOOL, file);
        let Some(engine) = engine else {
            split.excluded.push(file.clone());
            continue;
        };
        match engine {
            Ok(Engine::Partial(config, _) | Engine::BuiltIn(config))
                if config.is_standard() && is_file_skipped(&config, file) =>
            {
                split.excluded.push(file.clone());
            }
            Ok(Engine::Partial(config, error)) => {
                split.partial.push((file.clone(), config));
                split.refuse(file, error);
            }
            Ok(Engine::BuiltIn(config)) => split.built_in.push((file.clone(), config)),
            Ok(Engine::Installed(fallback)) => split.installed.push((file.clone(), fallback)),
            Ok(Engine::Left(error)) => {
                let reason = left_alone(&error);
                let left = split.left.entry(error.path);
                left.or_insert_with(|| (reason, Vec::new()))
                    .1
                    .push(file.clone());
            }
            Err(error) => split.refuse(file, error),
        }
    }
    split
}

impl Split {
    fn refuse(&mut self, file: &Path, error: ConfigError) {
        self.unchecked.push(file.to_path_buf());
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
                Err(refused) => self.refuse(&file, refused),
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
            let _working = rasp_crash::working(TOOL, &file);
            let is_left_out = configs.leaves_out(&file);
            let checked = if let Some(shortfall) = configs.shortfall(&file, &config) {
                self.refuse(&file, with_failure(&shortfall, &error));
                &mut self.partial
            } else {
                note_fallback(&error);
                if is_left_out {
                    self.excluded.push(file);
                    continue;
                }
                &mut self.built_in
            };
            if !is_left_out {
                checked.push((file, config));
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
    let mut corrected = Vec::new();
    for (file, result) in results.unwrap_or_else(|error| {
        fixed.fail(error);
        Vec::new()
    }) {
        match result {
            Ok(made) => corrected.extend(made),
            Err(error) => fixed.note(format!(
                "{}: {error:#}",
                crate::engine::relative(root, file)
            )),
        }
    }
    fixed.save(corrected);
    fixed
}

fn found(path: &str, offense: Offense) -> Found {
    let (end_line, end_column) = if offense.last_column == 0 && offense.last_line > offense.line {
        (offense.last_line, 1)
    } else {
        (offense.last_line, offense.last_column)
    };
    Found {
        rule: format!("rubocop/{}", offense.cop).into(),
        severity: if offense.severity >= CopSeverity::Warning {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: path.into(),
        line: offense.line,
        column: offense.column + 1,
        end_line,
        end_column,
        message: offense.message.into(),
        has_fix: true,
        fixes: Vec::new(),
    }
}

fn lint_file(rel: &str, file: &Path, config: &Config) -> Result<Inspected> {
    let path = Path::new(rel);
    runner::lint(rel, rasp_write::read(file)?, config).map_err(|error| match error {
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
        Ok(installed) => linted = installed.unwrap_or_default(),
        Err(error) if split.refused.is_empty() && split.crashed.is_empty() => return Err(error),
        Err(error) => {
            let files = split.installed_files().into_iter();
            linted
                .unlinted
                .extend(files.map(|file| crate::engine::relative(root, &file)));
            linted.failed.push(FileFailure {
                tool: TOOL,
                path: ".".to_owned(),
                reason: format!("{error:#}"),
            });
        }
    }
    let results: Vec<_> = crate::fmt::on_large_stacks(|| {
        split
            .built_in
            .par_iter()
            .chain(&split.partial)
            .map(|(file, config)| {
                let _working = rasp_crash::working(TOOL, file);
                let rel = crate::engine::relative(root, file);
                _ = take_given_up();
                let inspected = lint_file(&rel, file, config);
                (rel, inspected, take_given_up())
            })
            .collect()
    })?;
    linted.failed.extend(split.crashed);
    linted.refused = split.refused;
    let excluded = split.excluded.iter();
    linted.skipped.extend(
        excluded.map(|file| {
            Skipped::by_design(&crate::engine::relative(root, file), rubocop::EXCLUDED)
        }),
    );
    let unchecked = split.unchecked.iter();
    linted
        .unlinted
        .extend(unchecked.map(|file| crate::engine::relative(root, file)));
    for (config, (reason, files)) in split.left {
        let path = crate::engine::relative(root, &config);
        linted.skipped.extend(files.iter().map(|file| {
            Skipped::new(
                &crate::engine::relative(root, file),
                format!("not linted, because {path} needs a gem that is missing"),
            )
        }));
        linted.unusable.push(Unusable {
            tool: TOOL,
            path,
            reason,
            fatal: false,
        });
    }
    for (path, inspected, gave_up) in results {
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
                    linted.unlinted.push(path.clone());
                    if !linted.refused.iter().any(|known| known.path == config.path) {
                        linted.refused.push(config);
                    }
                }
                Err(error) => unchecked.push(format!("{error:#}")),
            },
        }
        if !unchecked.is_empty() {
            linted.failed.push(FileFailure {
                tool: TOOL,
                path,
                reason: unchecked.join("; "),
            });
        }
    }
    Ok(linted)
}
