use std::borrow::Borrow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use serde_yaml_ng::{Mapping, Value};
use url::Url;

use crate::lint::RULES;
use crate::lint::sets::{self, LintSet, Release, SetKey};
use crate::lint::settings::{Excluded, Rules};
use crate::options::{Options, TrailingCommas, Version};
use crate::project::{Local, Pinned, Project, Projects, below, is_from_default_host, normal, yaml};

const MAX_INCLUDE_DEPTH: usize = 64;
const MAX_INCLUDED_FILES: usize = 1024;
const MOST_CHOICES: usize = 256;
const PACKAGE_CONFIG: &str = ".dart_tool/package_config.json";
pub const FLUTTER: [&str; 6] = [
    "flutter",
    "flutter_driver",
    "flutter_localizations",
    "flutter_test",
    "flutter_web_plugins",
    "integration_test",
];
static WITHOUT_PRINT: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    include_str!("lint/without_print.txt")
        .lines()
        .map(|line| line.split_once(' ').unwrap_or((line, "")))
        .collect()
});
const OPTIONS: &str = "analysis_options.yaml";
const OWN_FILES: [&str; 3] = [OPTIONS, "pubspec.yaml", ".dart_tool"];

#[derive(Debug)]
struct Package {
    name: String,
    root: Url,
    library: Url,
    version: Option<Version>,
}

#[derive(Debug, Default)]
struct Packages {
    file: PathBuf,
    all: Vec<Package>,
}

impl Packages {
    fn has_root(&self, directory: &Path) -> bool {
        Url::from_directory_path(directory).is_ok_and(|directory| {
            let directory = with_upper_drive(directory);
            self.all.iter().any(|package| package.root == directory)
        })
    }

    fn containing(&self, directory: &Path) -> Option<&Package> {
        let file = with_upper_drive(Url::from_directory_path(directory).ok()?);
        self.all
            .iter()
            .filter(|package| file.as_str().starts_with(package.root.as_str()))
            .max_by_key(|package| package.root.as_str().len())
    }

    fn library(&self, name: &str) -> Option<PathBuf> {
        let package = self.all.iter().find(|package| package.name == name)?;
        package.library.to_file_path().ok()
    }

    fn resolve(&self, uri: &Url) -> Option<PathBuf> {
        let (name, rest) = uri.path().split_once('/')?;
        below(&self.library(name)?, rest)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Note {
    MissingInclude {
        include: String,
        file: PathBuf,
        is_dependency: bool,
    },
    DamagedPackages {
        file: PathBuf,
    },
    DamagedProject {
        file: PathBuf,
    },
    UncertainStyle {
        file: PathBuf,
    },
    UncertainExclusion {
        file: PathBuf,
    },
    NewerLanguage {
        version: Version,
    },
}

#[derive(Debug)]
enum Resolved {
    Missing,
    Damaged(PathBuf),
    Read(Packages),
}

impl Resolved {
    fn packages(&self) -> Option<&Packages> {
        match self {
            Self::Read(packages) => Some(packages),
            Self::Missing | Self::Damaged(_) => None,
        }
    }
}

#[derive(Debug)]
pub struct Settings {
    pub options: Options,
    pub rules: Rules,
    pub notes: BTreeSet<Note>,
    pub lint_notes: BTreeSet<Note>,
    pub uncertain_rules: BTreeSet<&'static str>,
    file: PathBuf,
    excluded: Vec<Vec<Excluded>>,
    packages: Arc<Resolved>,
    projects: Arc<Projects>,
    directory: PathBuf,
    local: OnceLock<Option<Arc<Local>>>,
    scope: OnceLock<Scope>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Exclusion {
    No,
    Yes,
    Unknown(Note),
}

pub(crate) type Scope = (Option<PathBuf>, Option<PathBuf>);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Place {
    File(PathBuf),
    Nowhere,
    Listed(&'static str),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presence {
    Present,
    Absent,
    Unknown,
}

impl Settings {
    pub(crate) fn project_of(&self, file: &Path) -> Project {
        self.projects.project_of(file)
    }

    pub(crate) fn presence(&self, package: &str) -> Presence {
        match &*self.packages {
            Resolved::Read(packages) if packages.library(package).is_some() => Presence::Present,
            Resolved::Read(_) => Presence::Absent,
            _ if self
                .project_of(&self.directory.join(OPTIONS))
                .lists(package) =>
            {
                Presence::Present
            }
            _ => Presence::Unknown,
        }
    }

    pub(crate) fn file_presence(&self, uri: &str, from: &Path) -> Presence {
        let package = uri
            .strip_prefix("package:")
            .and_then(|uri| uri.split_once('/'))
            .map(|(package, _)| package);
        if package.is_some_and(|package| self.presence(package) == Presence::Absent) {
            return Presence::Absent;
        }
        match self.place(uri, from) {
            Place::File(_) => Presence::Present,
            Place::Nowhere if !package.is_some_and(|package| FLUTTER.contains(&package)) => {
                Presence::Absent
            }
            Place::Nowhere | Place::Listed(_) | Place::Unknown => Presence::Unknown,
        }
    }

    fn weigh(&mut self, outer: &Self) {
        let is_missing = |note: &Note| matches!(note, Note::MissingInclude { .. });
        if self.lint_notes.iter().any(is_missing) {
            self.lint_notes.retain(|note| !is_missing(note));
            self.lint_notes.extend(outer.lint_notes.iter().cloned());
            self.rules = outer.rules.clone();
            self.uncertain_rules.clone_from(&outer.uncertain_rules);
            self.excluded.clone_from(&outer.excluded);
            return;
        }
        if outer.lint_notes.iter().any(is_missing) {
            return;
        }
        for &rule in RULES {
            let is_same = self.rules.is_enabled(rule) == outer.rules.is_enabled(rule);
            if !is_same || outer.uncertain_rules.contains(rule) {
                self.rules.disable(rule);
                _ = self.uncertain_rules.insert(rule);
            }
            self.rules.soften(rule, outer.rules.severity(rule));
        }
        for excluded in &outer.excluded {
            if !self.excluded.contains(excluded) {
                self.excluded.push(excluded.clone());
            }
        }
    }

    pub(crate) fn scope(&self) -> &Scope {
        self.scope.get_or_init(|| {
            (
                self.packages
                    .packages()
                    .map(|packages| packages.file.clone()),
                self.local().and_then(|local| local.scope.clone()),
            )
        })
    }

    fn local(&self) -> Option<&Local> {
        self.local
            .get_or_init(|| self.projects.local(&self.directory).ok())
            .as_deref()
    }

    pub(crate) fn place(&self, uri: &str, from: &Path) -> Place {
        let Some((scheme, path)) = uri.split_once(':') else {
            let path = from.parent().and_then(|folder| below(folder, uri));
            return path
                .filter(|path| path.is_file())
                .map_or(Place::Nowhere, Place::File);
        };
        if scheme == "file" {
            let path = Url::parse(uri).ok().and_then(|uri| uri.to_file_path().ok());
            return path
                .filter(|path| path.is_file())
                .map_or(Place::Nowhere, Place::File);
        }
        let Some((name, rest)) = path.split_once('/').filter(|_| scheme == "package") else {
            return Place::Nowhere;
        };
        if FLUTTER.contains(&name) {
            return Place::Nowhere;
        }
        let resolved = self
            .packages
            .packages()
            .and_then(|packages| packages.library(name));
        let library = match resolved {
            Some(library) => Some(library),
            None => match self.local().map(|local| local.get(name)) {
                None | Some(Some(None)) => return Place::Unknown,
                Some(Some(Some(folder))) => {
                    let library = folder.join("lib");
                    if !library.is_dir() {
                        return Place::Unknown;
                    }
                    Some(library)
                }
                Some(None) if !self.local().is_some_and(Local::is_complete) => {
                    return Place::Unknown;
                }
                Some(None) => None,
            },
        };
        if let Some(library) = &library {
            if let Some(path) = below(library, rest).filter(|path| path.is_file()) {
                return Place::File(path);
            }
            let root = library.parent().unwrap_or(library);
            if library.is_dir() {
                return Place::Nowhere;
            }
            if !is_from_default_host(root) {
                return Place::Unknown;
            }
        }
        WITHOUT_PRINT
            .get(name)
            .map_or(Place::Unknown, |names| Place::Listed(names))
    }

    pub(crate) fn package_uri(&self, file: &Path, from: &Path) -> Option<String> {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.');
        let uri = |name: &str, folder: &Path| {
            let rest = file.strip_prefix(folder).ok()?.to_str()?.replace('\\', "/");
            let uri = format!("package:{name}/{rest}");
            rest.chars().all(is_plain).then_some(uri)
        };
        if let Resolved::Missing = *self.packages {
            let (name, folder) = self.projects.library_of(file)?;
            let is_own = self.projects.library_of(from)?.1 == folder;
            return uri(&name, &folder).filter(|_| is_own);
        }
        let packages = self.packages.packages()?.all.iter();
        let uris = packages
            .filter_map(|package| uri(&package.name, &package.library.to_file_path().ok()?));
        uris.min_by_key(String::len)
    }

    pub fn exclusion(&self, file: &Path) -> Exclusion {
        let Ok(file) = std::path::absolute(file) else {
            return Exclusion::No;
        };
        let excluding = self
            .excluded
            .iter()
            .filter(|choice| choice.iter().any(|excluded| excluded.contains(&file)))
            .count();
        if excluding == 0 {
            Exclusion::No
        } else if excluding == self.excluded.len() {
            Exclusion::Yes
        } else {
            let file = self.file.clone();
            Exclusion::Unknown(Note::UncertainExclusion { file })
        }
    }
}

pub(crate) type Cached<T, K = PathBuf> = Mutex<HashMap<K, Arc<OnceLock<T>>>>;

#[derive(Debug, Default)]
pub struct ConfigCache {
    packages: Cached<Result<Arc<Resolved>, String>>,
    settings: Cached<Result<Arc<Settings>, String>>,
    projects: Arc<Projects>,
    options: Cached<Result<Option<Arc<Mapping>>, String>>,
}

pub(crate) fn cached<T: Clone, K, Q>(
    cache: &Cached<T, K>,
    key: &Q,
    compute: impl FnOnce() -> T,
) -> T
where
    K: Borrow<Q> + Eq + Hash,
    Q: Eq + Hash + ToOwned<Owned = K> + ?Sized,
{
    let entry = {
        let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
        match cache.get(key) {
            Some(entry) => Arc::clone(entry),
            None => Arc::clone(cache.entry(key.to_owned()).or_default()),
        }
    };
    entry.get_or_init(compute).clone()
}

impl ConfigCache {
    pub fn settings(&self, file: &Path) -> Result<Arc<Settings>, String> {
        let file = std::path::absolute(file).map_err(|error| error.to_string())?;
        self.settings_of(file.parent().unwrap_or(&file))
    }

    fn settings_of(&self, directory: &Path) -> Result<Arc<Settings>, String> {
        cached(&self.settings, directory, || {
            let resolved = self.packages(directory)?;
            let own = OWN_FILES
                .iter()
                .any(|name| std::fs::symlink_metadata(directory.join(name)).is_ok())
                || resolved
                    .packages()
                    .is_some_and(|packages| packages.has_root(directory));
            match directory.parent() {
                Some(parent) if !own => self.settings_of(parent),
                _ => self.load(directory, resolved).map(Arc::new),
            }
        })
    }

    fn packages(&self, directory: &Path) -> Result<Arc<Resolved>, String> {
        cached(&self.packages, directory, || {
            let file = directory.join(PACKAGE_CONFIG);
            let Some(content) = read(&file)? else {
                return directory.parent().map_or_else(
                    || Ok(Arc::new(Resolved::Missing)),
                    |parent| self.packages(parent),
                );
            };
            Ok(Arc::new(match read_packages(&file, &content) {
                Some(packages) => Resolved::Read(packages),
                None => Resolved::Damaged(file),
            }))
        })
    }
}

impl ConfigCache {
    fn load(&self, directory: &Path, resolved: Arc<Resolved>) -> Result<Settings, String> {
        let mut notes = BTreeSet::new();
        let language_version = match resolved.packages().map(|found| found.containing(directory)) {
            Some(Some(package)) => package.version,
            _ => self.pubspec_version(directory, &mut notes)?,
        };
        if let Resolved::Damaged(file) = &*resolved {
            if language_version.is_none() {
                return Err(format!("{} is damaged", file.display()));
            }
            _ = notes.insert(Note::DamagedPackages { file: file.clone() });
        }
        let mut search = Search {
            cache: self,
            pinned: HashMap::new(),
            directory,
            resolved: &resolved,
            notes,
            file: directory.join(OPTIONS),
            decisions: Vec::new(),
            made: 0,
            impossible: Vec::new(),
            lost: BTreeSet::new(),
            left_out: BTreeSet::new(),
            open: Vec::new(),
            merged: HashMap::new(),
            merged_sets: HashMap::new(),
        };
        let language_version = language_version.unwrap_or(Version::LATEST);
        if language_version > Version::LATEST {
            _ = search.notes.insert(Note::NewerLanguage {
                version: language_version,
            });
        }
        let mut settings = search.all_settings(language_version)?;
        settings.packages = Arc::clone(&resolved);
        let is_of_rules = |note: &&Note| !matches!(note, Note::UncertainStyle { .. });
        settings.lint_notes = settings.notes.iter().filter(is_of_rules).cloned().collect();
        if let Some(folder) = settings.file.parent().filter(|&folder| folder != directory) {
            match self.settings_of(folder) {
                Ok(outer) if outer.scope() != settings.scope() => settings.weigh(&outer),
                Ok(_) => {}
                Err(_) => {
                    if let Resolved::Damaged(file) = &*self.packages(folder)? {
                        let note = Note::DamagedPackages { file: file.clone() };
                        _ = settings.lint_notes.insert(note);
                    }
                }
            }
        }
        Ok(settings)
    }

    fn pubspec_version(
        &self,
        directory: &Path,
        notes: &mut BTreeSet<Note>,
    ) -> Result<Option<Version>, String> {
        for directory in directory.ancestors() {
            let pubspec = self.projects.pubspec(directory)?;
            if pubspec.is_damaged {
                let file = directory.join("pubspec.yaml");
                _ = notes.insert(Note::DamagedProject { file });
            }
            if pubspec.version.is_some() {
                return Ok(pubspec.version);
            }
        }
        Ok(None)
    }

    fn options(&self, file: &Path) -> Result<Option<Arc<Mapping>>, String> {
        cached(&self.options, file, || {
            let Some(content) = read(file)? else {
                return Ok(None);
            };
            let value = yaml(&content).map_err(|error| format!("{}: {error}", file.display()))?;
            Ok(Some(Arc::new(match value {
                Value::Mapping(options) => options,
                _ => Mapping::new(),
            })))
        })
    }
}

fn apply(analysis: &Mapping, options: &mut Options) {
    match analysis
        .get("analyzer")
        .and_then(|analyzer| analyzer.get("enable-experiment"))
    {
        Some(Value::String(flag)) => options.experiments.push(flag.clone()),
        Some(Value::Sequence(flags)) => options
            .experiments
            .extend(flags.iter().filter_map(Value::as_str).map(str::to_owned)),
        _ => {}
    }
    if let Some(formatter) = analysis.get("formatter") {
        if let Some(width) = formatter.get("page_width").and_then(Value::as_i64) {
            options.page_width = usize::try_from(width).unwrap_or(0);
        }
        if formatter.get("trailing_commas").and_then(Value::as_str) == Some("preserve") {
            options.trailing_commas = TrailingCommas::Preserve;
        }
    }
}

pub(crate) fn read(file: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(file) {
        Ok(content) => Ok(Some(content)),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound
                    | ErrorKind::NotADirectory
                    | ErrorKind::IsADirectory
                    | ErrorKind::InvalidFilename
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(format!("cannot read {}: {error}", file.display())),
    }
}

fn read_packages(file: &Path, content: &[u8]) -> Option<Packages> {
    let base = Url::from_file_path(file).ok()?;
    let content = content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(content);
    let json: serde_json::Value = serde_json::from_slice(content).ok()?;
    if !matches!(json.get("configVersion")?.as_i64()?, 1..=2) {
        return None;
    }
    let mut names = HashSet::new();
    let mut packages = Vec::new();
    for entry in json.get("packages")?.as_array()? {
        let name = entry.get("name")?.as_str()?;
        if !names.insert(name) {
            return None;
        }
        let root = directory_url(&base.join(entry.get("rootUri")?.as_str()?).ok()?)?;
        let library = match entry.get("packageUri") {
            Some(uri) => directory_url(&root.join(uri.as_str()?).ok()?)?,
            None => root.clone(),
        };
        if !library.as_str().starts_with(root.as_str()) {
            return None;
        }
        let version = match entry.get("languageVersion") {
            Some(version) => Some(parse_version(version.as_str()?)?),
            None => None,
        };
        packages.push(Package {
            name: name.to_owned(),
            root,
            library,
            version,
        });
    }
    Some(Packages {
        file: file.to_path_buf(),
        all: packages,
    })
}

fn directory_url(url: &Url) -> Option<Url> {
    if url.path().ends_with('/') {
        Some(with_upper_drive(url.clone()))
    } else {
        Url::parse(&format!("{url}/")).ok().map(with_upper_drive)
    }
}

fn with_upper_drive(mut url: Url) -> Url {
    if let [b'/', b'a'..=b'z', b':', ..] = url.path().as_bytes()
        && url.scheme() == "file"
    {
        let mut path = url.path().to_owned();
        if let Some(letter) = path.get_mut(1..2) {
            letter.make_ascii_uppercase();
        }
        url.set_path(&path);
    }
    url
}

fn parse_version(text: &str) -> Option<Version> {
    let number = |text: &str| {
        let plain = text.bytes().all(|byte| byte.is_ascii_digit());
        let leading_zero = text.len() > 1 && text.starts_with('0');
        (plain && !leading_zero)
            .then(|| text.parse().ok())
            .flatten()
    };
    let (major, minor) = text.split_once('.')?;
    Some(Version::new(number(major)?, number(minor)?))
}

pub(crate) fn lower_bound(constraint: &str) -> Option<Version> {
    let constraint = ['<', '>', '=', '^']
        .iter()
        .fold(constraint.to_owned(), |text, sign| {
            text.replace(&format!("{sign} "), &sign.to_string())
        });
    let version = constraint.split_whitespace().find_map(|part| {
        part.strip_prefix(">=")
            .or_else(|| part.strip_prefix(['^', '>']))
            .or_else(|| {
                part.starts_with(|c: char| c.is_ascii_digit())
                    .then_some(part)
            })
    })?;
    let mut numbers = version.split('.');
    let major = numbers.next()?.parse().ok()?;
    let minor = numbers.next()?.parse().ok()?;
    Some(Version::new(major, minor))
}

struct Decision {
    package: String,
    kinds: Vec<Vec<Release>>,
    chosen: usize,
    is_fixed: bool,
    releases: Vec<Release>,
}

struct Search<'a> {
    cache: &'a ConfigCache,
    pinned: HashMap<String, Pinned>,
    directory: &'a Path,
    resolved: &'a Resolved,
    notes: BTreeSet<Note>,
    file: PathBuf,
    decisions: Vec<Decision>,
    made: usize,
    impossible: Vec<String>,
    lost: BTreeSet<String>,
    left_out: BTreeSet<String>,
    open: Vec<PathBuf>,
    merged: HashMap<PathBuf, Arc<Mapping>>,
    merged_sets: HashMap<(SetKey, PathBuf), Arc<Mapping>>,
}

#[derive(Clone, Copy)]
enum Origin<'a> {
    File(&'a Path),
    Set(LintSet),
}

impl Search<'_> {
    fn all_settings(&mut self, language_version: Version) -> Result<Settings, String> {
        loop {
            match self.search(language_version)? {
                Ok(settings) => return Ok(settings),
                Err(include) => _ = self.lost.insert(include),
            }
            self.decisions.clear();
            self.made = 0;
            self.merged.clear();
            self.merged_sets.clear();
        }
    }

    fn search(&mut self, language_version: Version) -> Result<Result<Settings, String>, String> {
        let mut found: Option<Settings> = None;
        let mut enabled = Vec::new();
        let mut packages = BTreeSet::new();
        let mut blocking: Option<Vec<String>> = None;
        let mut first = None;
        let mut is_finished = false;
        for _ in 0..MOST_CHOICES {
            let known = self.notes.clone();
            let choice = self.settings(language_version)?;
            packages.extend(
                self.decisions
                    .iter()
                    .map(|decision| decision.package.clone()),
            );
            let impossible = std::mem::take(&mut self.impossible);
            if let Some(include) = impossible.first() {
                self.notes = known;
                first.get_or_insert_with(|| include.clone());
                match &mut blocking {
                    Some(blocking) => {
                        let impossible: HashSet<String> = impossible.into_iter().collect();
                        blocking.retain(|include| impossible.contains(include));
                    }
                    None => blocking = Some(impossible),
                }
            } else if let Some(settings) = &mut found {
                self.compare(settings, &enabled, choice);
            } else {
                let is_enabled = |rule: &&str| choice.rules.is_enabled(rule);
                enabled = RULES.iter().copied().filter(is_enabled).collect();
                found = Some(choice);
            }
            if !self.next_choice() {
                is_finished = true;
                break;
            }
        }
        let Some(mut settings) = found else {
            let always = blocking.into_iter().flatten().next();
            return Ok(Err(always.or(first).unwrap_or_default()));
        };
        if !is_finished {
            for package in &packages {
                let (rules, has_style) = sets::reach(package);
                for &rule in RULES.iter().filter(|rule| rules.contains(**rule)) {
                    settings.rules.disable(rule);
                    _ = settings.uncertain_rules.insert(rule);
                }
                if has_style {
                    let file = settings.file.clone();
                    _ = self.notes.insert(Note::UncertainStyle { file });
                }
            }
        }
        settings.notes = std::mem::take(&mut self.notes);
        Ok(Ok(settings))
    }

    fn compare(&mut self, settings: &mut Settings, enabled: &[&str], other: Settings) {
        if other.options.style() != settings.options.style() {
            let file = settings.file.clone();
            _ = self.notes.insert(Note::UncertainStyle { file });
        }
        for &rule in RULES {
            if other.rules.is_enabled(rule) != enabled.contains(&rule) {
                settings.rules.disable(rule);
                _ = settings.uncertain_rules.insert(rule);
            }
            settings.rules.soften(rule, other.rules.severity(rule));
        }
        for excluded in other.excluded {
            if !settings.excluded.contains(&excluded) {
                settings.excluded.push(excluded);
            }
        }
    }

    fn next_choice(&mut self) -> bool {
        self.decisions.truncate(self.made);
        self.made = 0;
        self.merged.clear();
        self.merged_sets.clear();
        while let Some(last) = self.decisions.last_mut() {
            last.chosen += 1;
            if last.chosen < last.kinds.len() {
                return true;
            }
            _ = self.decisions.pop();
        }
        false
    }

    fn local(&self) -> Arc<Local> {
        let local = self.cache.projects.local(self.directory);
        local.unwrap_or_default()
    }

    fn pinned(&mut self, package: &str) -> Pinned {
        if let Some(pinned) = self.pinned.get(package) {
            return pinned.clone();
        }
        let pinned = self.local().pinned(package);
        _ = self.pinned.insert(package.to_owned(), pinned.clone());
        pinned
    }

    fn choose_dependents(&mut self, package: &str) -> bool {
        let local = self.local();
        let mut dependents: Vec<&str> = local.lint_sets().collect();
        dependents.retain(|dependent| sets::can_need(dependent, package));
        dependents.sort_unstable();
        let mut are_known = true;
        for dependent in dependents {
            let is_elsewhere = self.pinned(dependent) == Pinned::Elsewhere;
            are_known &= !is_elsewhere && self.choose(dependent).is_some();
        }
        are_known
    }

    fn choose(&mut self, package: &str) -> Option<Release> {
        let pinned = &self.pinned(package);
        let made = self.decisions.iter().take(self.made);
        if let Some(known) = made.clone().find(|decision| decision.package == package) {
            return known.releases.first().copied();
        }
        let is_allowed = |release: Release| match pinned {
            Pinned::Fixed(constraint) => release.is_allowed(constraint),
            Pinned::To(constraints) => constraints
                .iter()
                .all(|constraint| release.is_allowed(constraint)),
            Pinned::Unlisted | Pinned::Unknown | Pinned::Elsewhere => true,
        };
        let is_needed = |release: Release| {
            made.clone()
                .filter_map(|decision| decision.releases.first()?.needs(package))
                .all(|needed| release.is_allowed(&needed))
        };
        let is_fixed = matches!(pinned, Pinned::Fixed(_));
        if self.made == self.decisions.len() {
            let kinds = sets::kinds(package, |release| {
                is_allowed(release) && (is_fixed || is_needed(release))
            });
            self.decisions.push(Decision {
                package: package.to_owned(),
                kinds,
                chosen: 0,
                is_fixed,
                releases: Vec::new(),
            });
        }
        let decision = self.decisions.get_mut(self.made)?;
        self.made += 1;
        self.merged_sets.clear();
        decision.releases = decision
            .kinds
            .get(decision.chosen)
            .cloned()
            .unwrap_or_default();
        let release = decision.releases.first().copied()?;
        let mut is_possible = true;
        for decision in self.decisions.iter_mut().take(self.made) {
            if let Some(needed) = release.needs(&decision.package)
                && !decision.is_fixed
            {
                let releases = &mut decision.releases;
                releases.retain(|release| release.is_allowed(&needed));
                is_possible &= !releases.is_empty();
            }
        }
        is_possible.then_some(release)
    }

    fn is_needed(&self, package: &str) -> bool {
        self.decisions.iter().take(self.made).any(|decision| {
            let release = decision.releases.first();
            release.is_some_and(|release| release.needs(package).is_some())
        })
    }

    fn settings(&mut self, language_version: Version) -> Result<Settings, String> {
        let found = self.options(self.directory)?;
        let nearest = found.first().map(|(_, options)| options.as_ref());
        let mut options = Options {
            language_version,
            ..Options::default()
        };
        if let Some(analysis) = nearest {
            apply(analysis, &mut options);
        }
        let folder = found.first().map_or(self.directory, |(folder, _)| folder);
        Ok(Settings {
            options,
            rules: nearest.map_or_else(Rules::default, Rules::new),
            notes: BTreeSet::new(),
            lint_notes: BTreeSet::new(),
            uncertain_rules: BTreeSet::new(),
            file: folder.join(OPTIONS),
            packages: Arc::new(Resolved::Missing),
            projects: Arc::clone(&self.cache.projects),
            directory: self.directory.to_path_buf(),
            local: OnceLock::new(),
            scope: OnceLock::new(),
            excluded: vec![
                found
                    .iter()
                    .map(|(directory, options)| Excluded::new(directory, options))
                    .collect(),
            ],
        })
    }

    fn options(&mut self, directory: &Path) -> Result<Vec<(PathBuf, Arc<Mapping>)>, String> {
        let mut found = Vec::new();
        for directory in directory.ancestors() {
            if let Some(options) = self.read(&directory.join(OPTIONS), 0)? {
                found.push((directory.to_path_buf(), options));
            }
            if !found.is_empty() && directory.join("pubspec.yaml").is_file() {
                break;
            }
        }
        Ok(found)
    }

    fn read(&mut self, file: &Path, depth: usize) -> Result<Option<Arc<Mapping>>, String> {
        if depth > MAX_INCLUDE_DEPTH {
            return Err(format!(
                "{} is included through more than {MAX_INCLUDE_DEPTH} files",
                file.display()
            ));
        }
        if self.open.iter().any(|open| open == file) {
            return Ok(Some(Arc::default()));
        }
        if let Some(known) = self.merged.get(file) {
            return Ok(Some(Arc::clone(known)));
        }
        let Some(options) = self.cache.options(file)? else {
            return Ok(None);
        };
        if self.merged.len() + self.open.len() >= MAX_INCLUDED_FILES {
            let first = self.open.first().map_or(file, PathBuf::as_path);
            return Err(format!(
                "{} includes more than {MAX_INCLUDED_FILES} files",
                first.display()
            ));
        }
        self.open.push(file.to_path_buf());
        let outer = std::mem::replace(&mut self.file, file.to_path_buf());
        let merged = self.merged((*options).clone(), Origin::File(file), depth);
        self.file = outer;
        _ = self.open.pop();
        let merged = merged?;
        _ = self.merged.insert(file.to_path_buf(), Arc::clone(&merged));
        Ok(Some(merged))
    }

    fn merged(
        &mut self,
        mut options: Mapping,
        origin: Origin<'_>,
        depth: usize,
    ) -> Result<Arc<Mapping>, String> {
        let includes = match options.shift_remove("include") {
            Some(Value::Sequence(includes)) => includes,
            Some(include) => vec![include],
            None => Vec::new(),
        };
        let mut included = Vec::new();
        for include in includes.iter().filter_map(Value::as_str) {
            if let Some(options) = self.included(include, origin, depth + 1)? {
                included.push(options);
            } else {
                _ = self.notes.insert(Note::MissingInclude {
                    is_dependency: !self.left_out.contains(include),
                    include: include.to_owned(),
                    file: self.file.clone(),
                });
            }
        }
        if let [first, rest @ ..] = included.as_slice()
            && options.is_empty()
            && rest.iter().all(|other| Arc::ptr_eq(first, other))
        {
            return Ok(Arc::clone(first));
        }
        let mut merged = merge_all(&included);
        merge_mapping(&mut merged, options);
        Ok(Arc::new(merged))
    }

    fn package_file(&self, uri: &Url) -> Option<PathBuf> {
        if let Some(packages) = self.resolved.packages() {
            return packages.resolve(uri);
        }
        let (name, rest) = uri.path().split_once('/')?;
        below(&self.local().get(name)?.as_ref()?.join("lib"), rest)
    }

    fn included(
        &mut self,
        include: &str,
        origin: Origin<'_>,
        depth: usize,
    ) -> Result<Option<Arc<Mapping>>, String> {
        let uri = Url::parse(include)
            .ok()
            .filter(|uri| uri.scheme() == "package");
        let path = match (&uri, origin) {
            (Some(uri), _) => self.package_file(uri),
            (None, Origin::File(file)) if include.starts_with("file:") => {
                below(file.parent().unwrap_or(file), include)
            }
            (None, Origin::File(file)) => {
                let folder = file.parent().unwrap_or(file);
                let plain = normal(&folder.join(include));
                match below(folder, include) {
                    Some(decoded) if !plain.is_file() => Some(decoded),
                    _ => Some(plain),
                }
            }
            (None, Origin::Set(_)) => None,
        };
        if let Some(path) = path
            && let Some(options) = self.read(&path, depth)?
        {
            return Ok(Some(options));
        }
        let Some((package, file)) = uri.as_ref().and_then(|uri| uri.path().split_once('/')) else {
            return Ok(None);
        };
        let is_left_out = self
            .resolved
            .packages()
            .is_some_and(|packages| packages.library(package).is_none());
        if is_left_out {
            if !self.local().can_have(package) {
                _ = self.left_out.insert(include.to_owned());
            }
            return Ok(None);
        }
        let file = &plain_uri(file);
        if depth > MAX_INCLUDE_DEPTH {
            return Ok(None);
        }
        let set = match origin {
            Origin::Set(set) if set.is_from(package) => set.beside(file),
            _ => {
                let is_known = sets::is_known(package);
                let wanted = format!("{package}/{file}");
                let is_lost = !sets::has(package, file) || self.lost.contains(&wanted);
                if is_known {
                    for file in self.cache.projects.damaged(self.directory)? {
                        _ = self.notes.insert(Note::DamagedProject { file });
                    }
                }
                let are_dependents_known = is_lost || self.choose_dependents(package);
                let pinned = self.pinned(package);
                let is_elsewhere = pinned == Pinned::Elsewhere;
                let is_unlisted =
                    pinned == Pinned::Unlisted && are_dependents_known && !self.is_needed(package);
                if is_unlisted && is_known || !self.local().can_have(package) {
                    _ = self.left_out.insert(include.to_owned());
                }
                if is_lost || is_elsewhere || is_unlisted {
                    return Ok(None);
                }
                let release = self.choose(package);
                let set = release.and_then(|release| release.file(file));
                if set.is_none() {
                    self.impossible.push(wanted);
                }
                set
            }
        };
        let Some(set) = set else {
            return Ok(None);
        };
        let key = (set.key(), self.file.clone());
        if let Some(known) = self.merged_sets.get(&key) {
            return Ok(Some(Arc::clone(known)));
        }
        let merged = self.merged(set.options(), Origin::Set(set), depth)?;
        _ = self.merged_sets.insert(key, Arc::clone(&merged));
        Ok(Some(merged))
    }
}

fn plain_uri(path: &str) -> String {
    let root = Url::parse("file:///").and_then(|root| root.join(path));
    let path = root.map(|uri| uri.path().trim_start_matches('/').to_owned());
    let path = path.unwrap_or_default();
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after
            .get(..2)
            .and_then(|code| std::str::from_utf8(code).ok());
        let code = code.and_then(|code| u8::from_str_radix(code, 16).ok());
        match code.filter(|_| *first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn merge_all(all: &[Arc<Mapping>]) -> Mapping {
    let mut last = HashMap::new();
    for (index, mapping) in all.iter().enumerate() {
        _ = last.insert(Arc::as_ptr(mapping), index);
    }
    let mut seen = HashSet::new();
    let mut merged = Mapping::new();
    for (index, mapping) in all.iter().enumerate() {
        let is_first = seen.insert(Arc::as_ptr(mapping));
        if is_first || last.get(&Arc::as_ptr(mapping)) == Some(&index) {
            merge_mapping(&mut merged, Mapping::clone(mapping));
        }
    }
    merged
}

fn merge_mapping(defaults: &mut Mapping, overrides: Mapping) {
    for (key, value) in overrides {
        let merged = match defaults.get_mut(&key) {
            Some(default) => merge(std::mem::take(default), value),
            None => value,
        };
        _ = defaults.insert(key, merged);
    }
}

fn merge(defaults: Value, overrides: Value) -> Value {
    let all_strings = |list: &[Value]| list.iter().all(Value::is_string);
    let to_bools = |map: &Mapping| map.values().all(Value::is_bool);
    match (defaults, overrides) {
        (Value::Sequence(list), Value::Mapping(map)) if all_strings(&list) && to_bools(&map) => {
            merge(promote(list), Value::Mapping(map))
        }
        (Value::Mapping(map), Value::Sequence(list)) if to_bools(&map) && all_strings(&list) => {
            merge(Value::Mapping(map), promote(list))
        }
        (Value::Mapping(mut defaults), Value::Mapping(overrides)) => {
            merge_mapping(&mut defaults, overrides);
            Value::Mapping(defaults)
        }
        (Value::Sequence(mut defaults), Value::Sequence(overrides)) => {
            let identity = |value: &Value| format!("{value:?}");
            let mut known: HashSet<String> = defaults.iter().map(identity).collect();
            defaults.extend(
                overrides
                    .into_iter()
                    .filter(|value| known.insert(identity(value))),
            );
            Value::Sequence(defaults)
        }
        (defaults, Value::Null) => defaults,
        (_, overrides) => overrides,
    }
}

fn promote(list: Vec<Value>) -> Value {
    Value::Mapping(
        list.into_iter()
            .map(|name| (name, Value::Bool(true)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lint::Severity;

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    fn settings_within(seconds: u64, root: &Path) -> Result<Arc<Settings>, String> {
        let (send, receive) = std::sync::mpsc::channel();
        let file = root.join("a.dart");
        _ = std::thread::spawn(move || send.send(ConfigCache::default().settings(&file)));
        receive
            .recv_timeout(std::time::Duration::from_secs(seconds))
            .unwrap()
    }

    fn entries(count: usize, prefix: &str) -> String {
        let all: Vec<String> = (0..count).map(|n| format!("{prefix}{n}")).collect();
        all.join(", ")
    }

    #[cfg(unix)]
    #[test]
    fn folders_that_link_to_themselves_do_not_multiply_the_included_files() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..30 {
            let file = format!("a{n}.yaml");
            let next = format!("a{}.yaml", n + 1);
            let text = format!("include: [d1/{next}, d2/{next}]\n");
            write(dir.path(), &[(&file, &text)]);
        }
        write(
            dir.path(),
            &[(OPTIONS, "include: a0.yaml\n"), ("a30.yaml", "x: 1\n")],
        );
        for name in ["d1", "d2"] {
            std::os::unix::fs::symlink(".", dir.path().join(name)).unwrap();
        }
        let error = settings_within(30, dir.path()).unwrap_err();
        assert!(error.contains("includes more than 1024 files"), "{error}");
    }

    #[test]
    fn a_file_that_is_included_again_and_again_is_merged_once() {
        let dir = tempfile::tempdir().unwrap();
        let includes = vec!["a.yaml"; 20_000].join(", ");
        let excluded = entries(20_000, "a");
        write(
            dir.path(),
            &[
                (OPTIONS, &format!("include: [{includes}]\n")),
                ("a.yaml", &format!("analyzer: {{exclude: [{excluded}]}}\n")),
            ],
        );
        let settings = settings_within(30, dir.path()).unwrap();
        let file = dir.path().join("a19999");
        assert_eq!(settings.exclusion(&file), Exclusion::Yes);
    }

    #[test]
    fn long_lists_are_merged_without_comparing_every_pair() {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (entries(100_000, "a"), entries(100_000, "b"));
        write(
            dir.path(),
            &[
                (OPTIONS, "include: [a.yaml, b.yaml]\n"),
                ("a.yaml", &format!("analyzer: {{exclude: [{first}]}}\n")),
                ("b.yaml", &format!("analyzer: {{exclude: [{second}]}}\n")),
            ],
        );
        let settings = settings_within(60, dir.path()).unwrap();
        for name in ["a0", "a99999", "b99999"] {
            assert_eq!(settings.exclusion(&dir.path().join(name)), Exclusion::Yes);
        }
    }

    #[test]
    fn later_includes_and_the_including_file_still_win() {
        let width = |include: &str, own: &str| {
            let dir = tempfile::tempdir().unwrap();
            let file = |width: usize| format!("formatter: {{page_width: {width}}}\n");
            write(
                dir.path(),
                &[
                    (OPTIONS, &format!("include: [{include}]\n{own}")),
                    ("a.yaml", &file(90)),
                    ("b.yaml", &file(100)),
                    ("c.yaml", "include: [a.yaml, b.yaml]\n"),
                    ("d.yaml", "include: [c.yaml, a.yaml, c.yaml, a.yaml]\n"),
                    ("e.yaml", "include: [e.yaml, f.yaml, e.yaml]\n"),
                    ("f.yaml", "include: [e.yaml, a.yaml]\n"),
                ],
            );
            settings_within(30, dir.path()).unwrap().options.page_width
        };
        assert_eq!(width("a.yaml, b.yaml, a.yaml", ""), 90);
        assert_eq!(width("a.yaml, b.yaml, a.yaml, b.yaml", ""), 100);
        assert_eq!(width("c.yaml, a.yaml", ""), 90);
        assert_eq!(width("a.yaml, c.yaml", ""), 100);
        assert_eq!(width("d.yaml", ""), 90);
        assert_eq!(width("e.yaml, b.yaml, e.yaml", ""), 90);
        assert_eq!(width("a.yaml, a.yaml", "formatter: {page_width: 70}\n"), 70);
    }

    #[test]
    fn leaving_out_repeats_does_not_change_the_merge() {
        let mut state = 1_u64;
        let mut random = move |limit: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) % limit
        };
        for _ in 0..3_000 {
            let mappings: Vec<Arc<Mapping>> = (0..4)
                .map(|_| {
                    let mut text = String::from("x: 1\n");
                    if random(2) == 0 {
                        text += &format!("width: {}\n", random(3));
                    }
                    if random(2) == 0 {
                        text += &format!("list: [s{}, s{}]\n", random(5), random(5));
                    }
                    match random(3) {
                        0 => text += &format!("rules: [r{}, r{}]\n", random(5), random(5)),
                        1 => {
                            text += &format!("rules: {{r{}: {}}}\n", random(5), random(2) == 0);
                        }
                        _ => {}
                    }
                    Arc::new(serde_yaml_ng::from_str(&text).unwrap())
                })
                .collect();
            let all: Vec<Arc<Mapping>> = (0..random(10))
                .filter_map(|_| mappings.get(usize::try_from(random(4)).unwrap()).cloned())
                .collect();
            let mut every = Mapping::new();
            for mapping in &all {
                merge_mapping(&mut every, Mapping::clone(mapping));
            }
            assert_eq!(
                serde_yaml_ng::to_string(&merge_all(&all)).unwrap(),
                serde_yaml_ng::to_string(&every).unwrap(),
                "{all:?}"
            );
        }
    }

    #[test]
    fn sets_that_no_version_has_are_left_out_together() {
        let missing: Vec<String> = (0..1_000)
            .map(|n| format!("package:lints/x{n}.yaml"))
            .collect();
        let spelled: Vec<String> = (0..1_000)
            .map(|n| {
                let dots = "./".repeat(n);
                format!("package:very_good_analysis/{dots}analysis_options.11.1.0.yaml")
            })
            .collect();
        for includes in [missing, spelled] {
            let dir = tempfile::tempdir().unwrap();
            let options = format!("include: [{}]\n", includes.join(", "));
            write(
                dir.path(),
                &[
                    (OPTIONS, &options),
                    (
                        "pubspec.yaml",
                        "name: app\ndev_dependencies: {very_good_analysis: 1.0.0}\n",
                    ),
                ],
            );
            let settings = settings_within(60, dir.path()).unwrap();
            assert_eq!(settings.lint_notes.len(), includes.len());
        }
    }

    #[test]
    fn a_language_version_above_the_newest_is_noted() {
        for (version, noted) in [("3.14", false), ("3.15", true)] {
            let dir = tempfile::tempdir().unwrap();
            let config = format!(
                r#"{{"configVersion":2,"packages":[
                    {{"name":"app","rootUri":"../","packageUri":"lib/","languageVersion":"{version}"}}]}}"#
            );
            write(dir.path(), &[(".dart_tool/package_config.json", &config)]);
            let settings = ConfigCache::default()
                .settings(&dir.path().join("lib/a.dart"))
                .unwrap();
            let note = Note::NewerLanguage {
                version: Version::new(3, 15),
            };
            assert_eq!(settings.notes.contains(&note), noted, "{version}");
            assert_eq!(settings.lint_notes.contains(&note), noted, "{version}");
        }
    }

    #[test]
    fn package_roots_match_whatever_the_case_of_the_drive_letter() {
        let file = std::env::temp_dir().join("package_config.json");
        let found = read_packages(
            &file,
            br#"{"configVersion":2,"packages":[
                {"name":"app","rootUri":"file:///c:/work/app","packageUri":"lib/"}]}"#,
        )
        .unwrap();
        let inside = if cfg!(windows) {
            r"C:\work\app\lib"
        } else {
            "/C:/work/app/lib"
        };
        let package = found.containing(Path::new(inside)).unwrap();
        assert_eq!(package.name, "app");
        assert!(found.has_root(Path::new(inside).parent().unwrap()));
    }

    #[test]
    fn finds_version_and_included_options() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                (
                    "app/.dart_tool/package_config.json",
                    r#"{"configVersion":2,"packages":[
                        {"name":"app","rootUri":"../","packageUri":"lib/","languageVersion":"3.9"},
                        {"name":"rules","rootUri":"../../rules","packageUri":"lib/","languageVersion":"3.0"}]}"#,
                ),
                (
                    "app/analysis_options.yaml",
                    "include: package:rules/base.yaml\nlinter:\n  rules:\n    b: false\n",
                ),
                (
                    "rules/lib/base.yaml",
                    "formatter:\n  page_width: 100\n  trailing_commas: preserve\nlinter:\n  rules: [a, b]\n",
                ),
            ],
        );
        let settings = ConfigCache::default()
            .settings(&dir.path().join("app/lib/src/main.dart"))
            .unwrap();
        assert_eq!(settings.options.language_version, Version::new(3, 9));
        assert_eq!(settings.options.page_width, 100);
        assert_eq!(settings.options.trailing_commas, TrailingCommas::Preserve);
        assert!(settings.rules.is_enabled("a") && !settings.rules.is_enabled("b"));
    }

    #[test]
    fn the_language_version_is_the_lower_bound_of_the_sdk_constraint() {
        for (constraint, version) in [
            ("^3.5.0", Some((3, 5))),
            (">=2.12.0 <4.0.0", Some((2, 12))),
            ("<4.0.0 >=2.17.6", Some((2, 17))),
            (">= 3.0.0", Some((3, 0))),
            ("< 4.0.0 >= 2.17.6", Some((2, 17))),
            (">=3.0.0-0 <4.0.0", Some((3, 0))),
            (">3.1.0", Some((3, 1))),
            ("3.2.1", Some((3, 2))),
            ("<4.0.0", None),
            ("any", None),
            ("", None),
        ] {
            assert_eq!(
                lower_bound(constraint),
                version.map(|(major, minor)| Version::new(major, minor)),
                "{constraint}"
            );
        }
    }

    #[test]
    fn the_pubspec_gives_the_version_until_packages_are_resolved() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.5.0\n")],
        );
        let version = || {
            ConfigCache::default()
                .settings(&dir.path().join("lib/main.dart"))
                .unwrap()
                .options
                .language_version
        };
        assert_eq!(version(), Version::new(3, 5));
        write(
            dir.path(),
            &[(
                ".dart_tool/package_config.json",
                r#"{"configVersion":2,"packages":[{"name":"app","rootUri":"../","languageVersion":"3.0"}]}"#,
            )],
        );
        assert_eq!(version(), Version::new(3, 0));
    }

    #[test]
    fn keeps_the_own_options_when_an_include_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                (
                    "analysis_options.yaml",
                    "include: [package:missing/base.yaml, own.yaml, gone.yaml]\nformatter:\n  page_width: 120\nlinter:\n  rules: [b]\n",
                ),
                (
                    "own.yaml",
                    "include: package:flutter_lints/flutter.yaml\nformatter:\n  trailing_commas: preserve\n",
                ),
            ],
        );
        let settings = ConfigCache::default()
            .settings(&dir.path().join("main.dart"))
            .unwrap();
        assert_eq!(settings.options.page_width, 120);
        assert_eq!(settings.options.trailing_commas, TrailingCommas::Preserve);
        assert!(settings.rules.is_enabled("b"));
        let file = dir.path().join("analysis_options.yaml");
        assert_eq!(
            settings.notes,
            ["package:missing/base.yaml", "gone.yaml"]
                .map(|include| Note::MissingInclude {
                    is_dependency: true,
                    include: include.to_owned(),
                    file: file.clone(),
                })
                .into()
        );
    }

    #[test]
    fn the_pubspec_gives_the_version_when_the_packages_do_not() {
        for content in [
            r#"{"configVersion":2,"packages":["#,
            r#"{"configVersion":9,"packages":[]}"#,
            r#"{"configVersion":2,"packages":[]}"#,
            r#"{"configVersion":2,"packages":[{"name":"b","rootUri":"../../b","languageVersion":"3.9"}]}"#,
            "",
        ] {
            let dir = tempfile::tempdir().unwrap();
            write(dir.path(), &[(PACKAGE_CONFIG, content)]);
            let settings = || ConfigCache::default().settings(&dir.path().join("lib/a.dart"));
            let damaged = !content.ends_with("]}");
            let nothing = content.contains("9,");
            assert_eq!(settings().is_err(), damaged || nothing, "{content}");
            write(
                dir.path(),
                &[("pubspec.yaml", "environment:\n  sdk: ^3.0.0\n")],
            );
            let settings = settings().unwrap();
            assert_eq!(settings.options.language_version, Version::new(3, 0));
            assert_eq!(!settings.notes.is_empty(), damaged || nothing, "{content}");
        }
    }

    #[test]
    fn knows_the_recommended_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                ("pubspec.yaml", "dev_dependencies:\n  lints: any\n"),
                (
                    "analysis_options.yaml",
                    "include: package:lints/core.yaml\nanalyzer:\n  exclude: [test/data/**]\nlinter:\n  rules:\n    file_names: false\n    unnecessary_new: true\n",
                ),
                (
                    "test/analysis_options.yaml",
                    "include: ../analysis_options.yaml\n",
                ),
            ],
        );
        let cache = ConfigCache::default();
        let file = dir.path().join("test/data/main.dart");
        let settings = cache.settings(&file).unwrap();
        let is_enabled = |rule| settings.rules.is_enabled(rule);
        assert!(is_enabled("empty_catches") && is_enabled("unnecessary_new"));
        assert!(!is_enabled("file_names") && !is_enabled("unnecessary_late"));
        assert_eq!(settings.exclusion(&file), Exclusion::Yes);
        let other = dir.path().join("test/main.dart");
        assert_eq!(settings.exclusion(&other), Exclusion::No);
    }

    #[test]
    fn the_rules_of_a_set_depend_on_its_version() {
        let lock = |source: &str, version: &str| {
            format!(
                "packages:\n  flutter_lints:\n    source: {source}\n    version: \"{version}\"\n"
            )
        };
        let check = |constraint: &str, lock: &str| {
            let dir = tempfile::tempdir().unwrap();
            let pubspec = format!("name: app\ndev_dependencies:\n  flutter_lints: {constraint}\n");
            write(
                dir.path(),
                &[
                    ("pubspec.yaml", &pubspec),
                    ("pubspec.lock", lock),
                    (OPTIONS, "include: package:flutter_lints/flutter.yaml\n"),
                ],
            );
            let settings = ConfigCache::default()
                .settings(&dir.path().join("lib/main.dart"))
                .unwrap();
            let rule = "unnecessary_library_name";
            (
                settings.rules.is_enabled(rule),
                settings.uncertain_rules.contains(rule),
                settings.notes.len(),
            )
        };
        let hosted = |version: &str| lock("hosted", version);
        assert_eq!(check("^4.0.0", ""), (false, false, 0));
        assert_eq!(check("^5.0.0", ""), (true, false, 0));
        assert_eq!(check("'>=4.0.0 <6.0.0'", ""), (false, true, 0));
        assert_eq!(
            check("'>=4.0.0 <6.0.0'", &hosted("5.0.0")),
            (true, false, 0)
        );
        assert_eq!(
            check("'>=4.0.0 <6.0.0'", &hosted("4.0.0")),
            (false, false, 0)
        );
        let mirrored = |version: &str| {
            hosted(version) + "    description: {url: 'https://pub.flutter-io.cn'}\n"
        };
        assert_eq!(
            check("'>=4.0.0 <6.0.0'", &mirrored("4.0.0")),
            (false, true, 0)
        );
        assert_eq!(check("^5.0.0", &mirrored("5.0.0")), (true, false, 0));
        assert_eq!(check("^5.0.0", &lock("git", "4.0.0")), (true, false, 0));
        assert_eq!(check("any", &lock("other", "5.0.0")), (false, false, 1));
        assert_eq!(check("{path: ../rules}", ""), (false, false, 1));
        assert_eq!(check("^5.0.0", &hosted("5.99.0")), (false, false, 1));
        assert_eq!(check("^5.0.0", &hosted("4.0.0")), (true, false, 0));
        assert_eq!(
            check("{hosted: 'https://pub.dev'}", &hosted("5.0.0")),
            (true, false, 0)
        );
        assert_eq!(check("^18446744073709551615.0.0", ""), (false, false, 1));
    }

    fn rules_of(files: &[(&str, &str)], file: &str) -> Arc<Settings> {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), files);
        let settings = ConfigCache::default().settings(&dir.path().join(file));
        let settings = settings.unwrap();
        assert!(settings.local().is_some());
        settings
    }

    #[test]
    fn a_nested_set_that_is_unknown_is_named() {
        for lock in [
            "packages:\n  flutter_lints: {source: hosted, version: 6.0.0}\n  lints: {source: hosted, version: 99.0.0}\n",
            "packages:\n  flutter_lints: {source: hosted, version: 6.0.0}\n  lints: {source: git, version: 6.0.0}\n",
        ] {
            let settings = rules_of(
                &[
                    (
                        "pubspec.yaml",
                        "dev_dependencies: {flutter_lints: ^6.0.0}\n",
                    ),
                    ("pubspec.lock", lock),
                    (OPTIONS, "include: package:flutter_lints/flutter.yaml\n"),
                ],
                "a.dart",
            );
            assert_eq!(settings.notes.len(), 1, "{lock}");
        }
    }

    #[test]
    fn a_member_of_a_missing_workspace_can_have_every_set() {
        let dir = tempfile::tempdir().unwrap();
        let pubspec = "name: app\nresolution: workspace\nenvironment:\n  sdk: ^3.8.0\n";
        write(
            dir.path(),
            &[
                ("pubspec.yaml", pubspec),
                (
                    OPTIONS,
                    "include: package:flint/analysis_options.dart.yaml\n",
                ),
            ],
        );
        let path = dir.path().join("lib/main.dart");
        let settings = ConfigCache::default().settings(&path).unwrap();
        assert_eq!(settings.options.page_width, 120);
        let is_missing = |note: &Note| matches!(note, Note::MissingInclude { .. });
        assert!(!settings.notes.iter().any(is_missing));
    }

    #[test]
    fn a_lock_counts_only_for_its_own_package_and_workspace() {
        let rule = "unnecessary_library_name";
        let check = |resolution: &str, lock: &str| {
            let member =
                format!("name: a\n{resolution}dev_dependencies: {{lints: \">=4.0.0 <6.0.0\"}}\n");
            let settings = rules_of(
                &[
                    ("pubspec.yaml", "name: root\nworkspace: ['packages/*']\n"),
                    ("pubspec.lock", lock),
                    ("packages/a/pubspec.yaml", &member),
                    (
                        "packages/a/analysis_options.yaml",
                        "include: package:lints/recommended.yaml\n",
                    ),
                ],
                "packages/a/lib/a.dart",
            );
            (
                settings.rules.is_enabled(rule),
                settings.uncertain_rules.contains(rule),
                settings.notes.len(),
            )
        };
        let locked = "packages:\n  lints: {source: hosted, version: 5.0.0}\n";
        assert_eq!(check("resolution: workspace\n", locked), (true, false, 0));
        assert_eq!(check("", locked), (false, true, 0));
        let stale = "packages:\n  lints: {source: hosted, version: 3.0.0}\n";
        assert_eq!(check("resolution: workspace\n", stale), (false, true, 0));
        let damaged = "<<<<<<< HEAD\npackages:\n=======\n";
        assert_eq!(check("resolution: workspace\n", damaged), (false, true, 1));
    }

    #[test]
    fn an_override_decides_the_version_of_a_set() {
        let rule = "unnecessary_library_name";
        let settings = |overrides: &str| {
            rules_of(
                &[
                    (
                        "pubspec.yaml",
                        "name: a\ndev_dependencies: {lints: ^4.0.0}\n",
                    ),
                    ("pubspec_overrides.yaml", overrides),
                    (OPTIONS, "include: package:lints/recommended.yaml\n"),
                ],
                "a.dart",
            )
        };
        assert!(!settings("").rules.is_enabled(rule));
        let newer = settings("dependency_overrides: {lints: ^5.0.0}\n");
        assert!(newer.rules.is_enabled(rule) && newer.notes.is_empty());
        let local = settings("dependency_overrides: {lints: {path: ../lints}}\n");
        assert_eq!(local.notes.len(), 1);
    }

    #[test]
    fn every_combination_of_allowed_versions_counts() {
        let settings = rules_of(
            &[
                (
                    "pubspec.yaml",
                    "dev_dependencies: {dart_flutter_team_lints: \">=3.2.0 <3.3.0\"}\n",
                ),
                (
                    OPTIONS,
                    "include: package:dart_flutter_team_lints/analysis_options.yaml\n",
                ),
            ],
            "a.dart",
        );
        let rule = "unintended_html_in_doc_comment";
        assert!(settings.uncertain_rules.contains(rule));
        assert!(!settings.rules.is_enabled(rule));
    }

    fn including(constraints: &str, includes: &str) -> Arc<Settings> {
        let pubspec = format!("name: app\ndev_dependencies: {{{constraints}}}\n");
        let options = format!("include: [{includes}]\n");
        let files = [("pubspec.yaml", &*pubspec), (OPTIONS, &*options)];
        rules_of(&files, "a.dart")
    }

    #[test]
    fn sets_that_share_a_dependency_use_one_version_of_it() {
        let flutter = "'package:flutter_lints/flutter.yaml'";
        let serverpod = "'package:serverpod_lints/public.yaml'";
        for includes in [
            format!("{flutter}, {serverpod}"),
            format!("{serverpod}, {flutter}"),
        ] {
            let settings = including("flutter_lints: ^4.0.0, serverpod_lints: ^3.0.0", &includes);
            for rule in ["unnecessary_library_name", "use_null_aware_elements"] {
                assert!(!settings.rules.is_enabled(rule), "{includes} {rule}");
                assert!(!settings.uncertain_rules.contains(rule), "{includes}");
            }
            assert!(settings.notes.is_empty(), "{includes} {:?}", settings.notes);
        }
    }

    #[test]
    fn a_rule_is_uncertain_when_there_are_too_many_combinations_of_versions() {
        let settings = including(
            "lint: any, serverpod_lints: any, leancode_lint: any, very_good_analysis: any, pedantic_mono: any",
            "'package:lint/analysis_options.yaml', 'package:serverpod_lints/public.yaml', 'package:leancode_lint/analysis_options.yaml', 'package:very_good_analysis/analysis_options.yaml', 'package:pedantic_mono/analysis_options.yaml'",
        );
        for rule in ["unnecessary_library_name", "avoid_print", "unnecessary_new"] {
            assert!(!settings.rules.is_enabled(rule), "{rule}");
            assert!(settings.uncertain_rules.contains(rule), "{rule}");
        }
    }

    #[test]
    fn an_include_that_is_missing_does_not_decide_the_version_of_another() {
        let check = |others: &str, includes: &str| {
            let pubspec =
                format!("name: app\ndev_dependencies:\n  lints: '>=4.0.0 <6.0.0'\n{others}");
            let options = format!("include: [package:lints/recommended.yaml{includes}]\n");
            let settings = rules_of(&[("pubspec.yaml", &pubspec), (OPTIONS, &options)], "a.dart");
            let rule = "unnecessary_library_name";
            (
                settings.rules.is_enabled(rule),
                settings.uncertain_rules.contains(rule),
                settings.notes.len(),
            )
        };
        assert_eq!(check("", ""), (false, true, 0));
        let newer = "  very_good_analysis: ^99.0.0\n";
        let other = ", package:very_good_analysis/analysis_options.yaml";
        assert_eq!(check(newer, other), (false, true, 1));
        let known = "  flutter_lints: '>=2.0.0 <6.0.0'\n";
        let wrong = ", package:flutter_lints/wrong.yaml, package:lints/gone.yaml";
        assert_eq!(check(known, wrong), (false, true, 2));
    }

    #[test]
    fn versions_come_from_the_project_that_pub_resolves() {
        const SET: &str = "include: package:lints/recommended.yaml\n";
        type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<bool>);
        let locked = |versions: &[(&str, &str)]| {
            let entry = |(name, version): &(&str, &str)| {
                format!("  {name}: {{source: hosted, version: {version}}}\n")
            };
            let entries: String = versions.iter().map(entry).collect();
            format!("packages:\n{entries}")
        };
        let old = locked(&[("flutter_lints", "4.0.0"), ("lints", "4.0.0")]);
        let new = locked(&[("flutter_lints", "6.0.0"), ("lints", "6.0.0")]);
        let flutter = "include: package:flutter_lints/flutter.yaml\n";
        let wants_old = "dev_dependencies: {flutter_lints: ^4.0.0}\n";
        let wants_new = "dev_dependencies: {flutter_lints: ^6.0.0}\n";
        let set_old = "dev_dependencies: {lints: ^4.0.0}\n";
        let set_new = "dev_dependencies: {lints: ^5.0.0}\n";
        let near = "dependencies: {near: {path: ../near}}\n";
        let near_and_set = "dependencies: {near: {path: ../near}, lints: ^5.0.0}\n";
        let fork = "dev_dependencies: {lints: {path: ../fork}}\n";
        let overrides = "dependency_overrides: {lints: {path: ../fork}}\n";
        let needs = "dependencies: {lints: ^5.0.0}\n";
        let from_near = "include: package:near/lints.yaml\n";
        let set_any = "dev_dependencies: {lints: '>=4.0.0 <6.0.0'}\n";
        let to_fork =
            "dependencies: {lints: {path: ../fork}}\ndependency_overrides: {lints: ^5.0.0}\n";
        let old_fork =
            "packages:\n  lints: {source: path, description: {path: ../fork}, version: 9.0.0}\n";
        let once_listed =
            "packages:\n  lints: {dependency: direct dev, source: hosted, version: 5.0.0}\n";
        let member = "resolution: workspace\ndev_dependencies: {lints: any}\n";
        let cases: [Case<'_>; 16] = [
            (
                "a lock file that is older than pubspec.yaml",
                &[
                    ("app/pubspec.yaml", wants_new),
                    ("app/pubspec.lock", &old),
                    ("app/analysis_options.yaml", flutter),
                ],
                Some(true),
            ),
            (
                "a lock file that is newer than pubspec.yaml",
                &[
                    ("app/pubspec.yaml", wants_old),
                    ("app/pubspec.lock", &new),
                    ("app/analysis_options.yaml", flutter),
                ],
                Some(false),
            ),
            (
                "a lock file that a path dependency does not allow",
                &[
                    (
                        "app/pubspec.yaml",
                        "dependencies: {near: {path: ../near}, lints: any}\n",
                    ),
                    ("app/pubspec.lock", &old),
                    ("app/analysis_options.yaml", SET),
                    ("near/pubspec.yaml", needs),
                ],
                Some(true),
            ),
            (
                "a set that only a path dependency wants",
                &[
                    ("pubspec.yaml", set_old),
                    ("app/pubspec.yaml", near),
                    ("app/analysis_options.yaml", from_near),
                    ("near/pubspec.yaml", needs),
                    ("near/lib/lints.yaml", SET),
                ],
                Some(true),
            ),
            (
                "a fork among the development dependencies of a path dependency",
                &[
                    ("app/pubspec.yaml", near_and_set),
                    ("app/analysis_options.yaml", SET),
                    ("near/pubspec.yaml", fork),
                    ("fork/lib/recommended.yaml", "{}"),
                ],
                Some(true),
            ),
            (
                "a fork among the overrides of a path dependency",
                &[
                    ("app/pubspec.yaml", near_and_set),
                    ("app/analysis_options.yaml", SET),
                    ("near/pubspec.yaml", overrides),
                    ("fork/lib/recommended.yaml", "{}"),
                ],
                Some(true),
            ),
            (
                "a parent folder with the name of the set",
                &[
                    ("pubspec.yaml", "name: lints\n"),
                    ("lib/recommended.yaml", "{}"),
                    ("app/pubspec.yaml", set_new),
                    ("app/analysis_options.yaml", SET),
                ],
                Some(true),
            ),
            (
                "options that include those of a folder with the set",
                &[
                    ("pubspec.yaml", set_new),
                    ("analysis_options.yaml", SET),
                    ("app/pubspec.yaml", "name: app\n"),
                    (
                        "app/analysis_options.yaml",
                        "include: ../analysis_options.yaml\n",
                    ),
                ],
                Some(false),
            ),
            (
                "a nested package without the set",
                &[
                    ("pubspec.yaml", set_new),
                    ("analysis_options.yaml", SET),
                    ("app/pubspec.yaml", "name: app\n"),
                ],
                Some(true),
            ),
            (
                "a nested package with an older set",
                &[
                    ("pubspec.yaml", set_new),
                    ("analysis_options.yaml", SET),
                    ("app/pubspec.yaml", set_old),
                ],
                None,
            ),
            (
                "a nested package with a newer set",
                &[
                    ("pubspec.yaml", set_old),
                    ("analysis_options.yaml", SET),
                    ("app/pubspec.yaml", set_new),
                ],
                None,
            ),
            (
                "a nested package with one of the versions of its parent",
                &[
                    ("pubspec.yaml", set_any),
                    ("analysis_options.yaml", SET),
                    ("app/pubspec.yaml", set_old),
                ],
                None,
            ),
            (
                "a path dependency that is overridden with a published version",
                &[
                    ("app/pubspec.yaml", to_fork),
                    ("app/analysis_options.yaml", SET),
                    ("fork/lib/recommended.yaml", "{}"),
                ],
                Some(true),
            ),
            (
                "a lock file with a fork that pubspec.yaml no longer names",
                &[
                    ("app/pubspec.yaml", set_new),
                    ("app/pubspec.lock", old_fork),
                    ("app/analysis_options.yaml", SET),
                    ("fork/lib/recommended.yaml", "{}"),
                ],
                Some(true),
            ),
            (
                "a lock file with a set that pubspec.yaml no longer lists",
                &[
                    ("app/pubspec.yaml", "dependencies: {path: any}\n"),
                    ("app/pubspec.lock", once_listed),
                    ("app/analysis_options.yaml", SET),
                ],
                Some(false),
            ),
            (
                "a workspace whose globs start with the folder itself",
                &[
                    ("pubspec.yaml", "workspace: [./app/, ./pack*/*]\n"),
                    ("app/pubspec.yaml", member),
                    ("app/analysis_options.yaml", SET),
                    (
                        "packages/.other/pubspec.yaml",
                        "dependencies: {lints: ^4.0.0}\n",
                    ),
                ],
                Some(false),
            ),
        ];
        for (name, files, expected) in cases {
            let settings = rules_of(files, "app/lib/a.dart");
            let rule = "unnecessary_library_name";
            let is_uncertain = settings.uncertain_rules.contains(rule);
            let found = (!is_uncertain).then(|| settings.rules.is_enabled(rule));
            assert_eq!(found, expected, "{name}");
        }
    }

    #[test]
    fn a_missing_set_is_either_not_listed_or_not_installed() {
        const NONE: &str = r#"{"configVersion":2,"packages":[]}"#;
        let lints = "include: package:lints/recommended.yaml\n";
        let own = "include: package:company_lints/base.yaml\n";
        for (pubspec, packages, options, is_dependency) in [
            ("dev_dependencies: {lints: ^5.0.0}\n", NONE, lints, true),
            (
                "dev_dependencies: {flutter_lints: any}\n",
                NONE,
                lints,
                true,
            ),
            ("dev_dependencies: {company_lints: any}\n", NONE, own, true),
            ("dev_dependencies: {path: any}\n", NONE, lints, false),
            ("dev_dependencies: {path: any}\n", NONE, own, false),
            ("dev_dependencies: {company_lints: any}\n", "", own, true),
            ("dev_dependencies: {company_lints: any}\n", "", lints, false),
            ("dev_dependencies: {path: any}\n", "", own, false),
        ] {
            let mut files = vec![("pubspec.yaml", pubspec), (OPTIONS, options)];
            if !packages.is_empty() {
                files.push((PACKAGE_CONFIG, packages));
            }
            let found: Vec<bool> = rules_of(&files, "lib/a.dart")
                .notes
                .iter()
                .filter_map(|note| match note {
                    Note::MissingInclude { is_dependency, .. } => Some(*is_dependency),
                    _ => None,
                })
                .collect();
            assert_eq!(found, [is_dependency], "{files:?}");
        }
    }

    #[test]
    fn a_nested_package_is_checked_with_what_both_versions_have() {
        let nested = |set: &str, versions: [&str; 2]| {
            let [outer, inner] =
                versions.map(|version| format!("dev_dependencies: {{{set}: {version}}}\n"));
            let options = format!("include: package:{set}/analysis_options.yaml\n");
            let files = [
                ("pubspec.yaml", &*outer),
                (OPTIONS, &*options),
                ("app/pubspec.yaml", &*inner),
            ];
            rules_of(&files, "app/lib/a.dart")
        };
        for versions in [["4.0.0", "5.0.0"], ["5.0.0", "4.0.0"]] {
            let settings = nested("leancode_lint", versions);
            assert_eq!(settings.rules.severity("empty_statements"), Severity::Info);
        }
        assert_eq!(
            nested("supabase_lints", ["0.1.1", "0.1.1"]).excluded.len(),
            1
        );
        assert_eq!(
            nested("supabase_lints", ["0.1.1", "0.1.2"]).excluded.len(),
            2
        );
    }

    #[test]
    fn a_damaged_file_of_a_parent_folder_does_not_stop_a_nested_package() {
        let config = r#"{"configVersion":2,"packages":[
            {"name":"app","rootUri":"../","packageUri":"lib/","languageVersion":"3.5"}]}"#;
        let files = [
            (PACKAGE_CONFIG, "{"),
            (OPTIONS, "linter:\n  rules: [empty_statements]\n"),
            ("app/.dart_tool/package_config.json", config),
            ("app/pubspec.yaml", "name: app\n"),
        ];
        let settings = rules_of(&files, "app/lib/a.dart");
        assert!(matches!(
            settings.lint_notes.first(),
            Some(Note::DamagedPackages { .. })
        ));
        assert_eq!(settings.options.language_version, Version::new(3, 5));
        assert!(settings.rules.is_enabled("empty_statements"));
    }

    #[test]
    fn a_damaged_file_of_a_workspace_is_named_and_makes_versions_unknown() {
        const MARKER: &str = "<<<<<<< HEAD\n";
        let lints = "include: package:lints/recommended.yaml\n";
        let member = "resolution: workspace\ndev_dependencies: {lints: ^5.0.0}\n";
        let root = "workspace: [a, b]\n";
        for (root, other, lock, damaged) in [
            (root, MARKER, "", &["b/pubspec.yaml"][..]),
            (root, MARKER, MARKER, &["b/pubspec.yaml", "pubspec.lock"]),
            (MARKER, "", "", &["pubspec.yaml"]),
        ] {
            let files = [
                ("pubspec.yaml", root),
                ("pubspec.lock", lock),
                ("a/pubspec.yaml", member),
                ("a/analysis_options.yaml", lints),
                ("b/pubspec.yaml", other),
            ];
            let settings = rules_of(&files, "a/lib/a.dart");
            for file in damaged {
                let is_named = settings.notes.iter().any(|note| {
                    matches!(note, Note::DamagedProject { file: named } if named.ends_with(file))
                });
                assert!(is_named, "{file}");
            }
            assert_eq!(settings.notes.len(), damaged.len());
            let rule = "unnecessary_library_name";
            assert!(settings.uncertain_rules.contains(rule), "{damaged:?}");
        }
    }

    #[test]
    fn a_finding_has_the_lowest_severity_of_the_allowed_versions() {
        let severity = |constraint: &str| {
            let pubspec =
                format!("name: app\ndev_dependencies: {{leancode_lint: '{constraint}'}}\n");
            let options = "include: package:leancode_lint/analysis_options.yaml\n";
            let settings = rules_of(&[("pubspec.yaml", &pubspec), (OPTIONS, options)], "a.dart");
            assert!(settings.rules.is_enabled("empty_statements"));
            settings.rules.severity("empty_statements")
        };
        assert_eq!(severity(">=4.0.0 <5.0.0"), Severity::Info);
        assert_eq!(severity(">=5.0.0 <6.0.0"), Severity::Warning);
        assert_eq!(severity(">=4.0.0 <6.0.0"), Severity::Info);
    }

    #[test]
    fn a_file_that_only_some_versions_leave_out_is_uncertain() {
        let exclusion = |version: &str| {
            let dir = tempfile::tempdir().unwrap();
            let pubspec = format!("dev_dependencies: {{supabase_lints: {version}}}\n");
            write(
                dir.path(),
                &[
                    ("pubspec.yaml", &pubspec),
                    (
                        OPTIONS,
                        "include: package:supabase_lints/analysis_options.yaml\n",
                    ),
                ],
            );
            let settings = ConfigCache::default().settings(&dir.path().join("a.dart"));
            let settings = settings.unwrap();
            assert_eq!(
                settings.exclusion(&dir.path().join("a.dart")),
                Exclusion::No
            );
            settings.exclusion(&dir.path().join("build/a.dart"))
        };
        assert_eq!(exclusion("0.1.1"), Exclusion::No);
        assert_eq!(exclusion("0.1.2"), Exclusion::Yes);
        assert!(matches!(exclusion("^0.1.0"), Exclusion::Unknown(_)));
    }

    #[test]
    fn an_override_of_any_member_counts_for_the_whole_workspace() {
        let settings = rules_of(
            &[
                ("pubspec.yaml", "name: root\nworkspace: [a, b]\n"),
                (
                    "a/pubspec.yaml",
                    "name: a\nresolution: workspace\ndev_dependencies: {lints: ^5.0.0}\ndependencies: {log: {path: ../log1}}\n",
                ),
                (
                    "b/pubspec.yaml",
                    "name: b\nresolution: workspace\ndependency_overrides: {lints: 4.0.0, log: {path: ../log2}}\n",
                ),
                (
                    "a/analysis_options.yaml",
                    "include: package:lints/recommended.yaml\n",
                ),
            ],
            "a/lib/a.dart",
        );
        assert!(!settings.rules.is_enabled("unnecessary_library_name"));
        assert!(settings.uncertain_rules.is_empty());
        let log = settings.local().unwrap().get("log").unwrap().clone();
        assert!(log.unwrap().ends_with("log2"));
    }

    #[test]
    fn a_damaged_project_file_is_named() {
        let include = (OPTIONS, "include: package:lints/recommended.yaml\n");
        let damaged = "<<<<<<< HEAD\nname: app\n=======\n";
        for (pubspec, overrides, name) in [
            (damaged, "", "pubspec.yaml"),
            (
                "name: app\ndev_dependencies: {lints: ^5.0.0}\n",
                damaged,
                "pubspec_overrides.yaml",
            ),
        ] {
            let files = [
                ("pubspec.yaml", pubspec),
                ("pubspec_overrides.yaml", overrides),
                include,
            ];
            let settings = rules_of(&files, "a.dart");
            let is_named = settings
                .notes
                .iter()
                .any(|note| matches!(note, Note::DamagedProject { file } if file.ends_with(name)));
            assert!(is_named, "{name}");
            assert!(
                settings
                    .uncertain_rules
                    .contains("unnecessary_library_name")
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_pubspec_that_is_not_needed_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let config = r#"{"configVersion":2,"packages":[{"name":"app","rootUri":"../","languageVersion":"3.9"}]}"#;
        write(
            dir.path(),
            &[("app/.dart_tool/package_config.json", config)],
        );
        let looping = dir.path().join("pubspec.yaml");
        std::os::unix::fs::symlink(&looping, &looping).unwrap();
        let file = dir.path().join("app/a.dart");
        assert!(ConfigCache::default().settings(&file).is_ok());
    }

    #[test]
    fn a_package_from_somewhere_else_is_not_the_public_one() {
        let locked = "packages:\n  logger: {source: git, version: 1.0.0}\n";
        let mirror = "packages:\n  logger: {source: hosted, version: 1.0.0, description: {name: logger, url: 'https://pub.example.com'}}\n";
        let public = "packages:\n  logger: {source: hosted, version: 1.0.0, description: {name: logger, url: 'https://pub.dev'}}\n";
        for (source, lock, expected) in [
            ("^1.0.0", "", Place::Listed("")),
            ("^1.0.0", public, Place::Listed("")),
            (
                "{hosted: 'https://pub.dev', version: ^1.0.0}",
                "",
                Place::Listed(""),
            ),
            ("{path: ../logger_fork}", "", Place::Unknown),
            (
                "{git: 'https://example.com/logger.git'}",
                "",
                Place::Unknown,
            ),
            ("{hosted: 'https://pub.example.com'}", "", Place::Unknown),
            (
                "{hosted: {name: other, url: 'https://pub.dev'}}",
                "",
                Place::Unknown,
            ),
            ("^1.0.0", locked, Place::Listed("")),
            ("^1.0.0", mirror, Place::Unknown),
        ] {
            let pubspec = format!("name: app\ndependencies: {{logger: {source}}}\n");
            let files = [("pubspec.yaml", &*pubspec), ("pubspec.lock", lock)];
            let settings = rules_of(&files, "a.dart");
            let place = settings.place("package:logger/logger.dart", Path::new("/a.dart"));
            assert_eq!(place, expected, "{source} {lock}");
        }
    }

    #[test]
    fn includes_are_found_the_way_dart_finds_them() {
        let enabled = |include: &str, with_packages: bool| {
            let dir = tempfile::tempdir().unwrap();
            let folder = Url::from_directory_path(dir.path()).unwrap();
            let include = include.replace("ROOT/", folder.as_str());
            let options = format!("include: {include}\n");
            let config = r#"{"configVersion":2,"packages":[{"name":"app","rootUri":"../"}]}"#;
            write(
                dir.path(),
                &[
                    (
                        "pubspec.yaml",
                        "name: app\ndev_dependencies: {lints: 6.0.0, own: {path: own}}\n",
                    ),
                    (OPTIONS, &options),
                    (
                        "my opts.yaml",
                        "\u{feff}include: b.yaml\nlinter: {rules: [avoid_print]}\n",
                    ),
                    ("b.yaml", "include: my%20opts.yaml\n"),
                    ("lib/o.yaml", "linter: {rules: [avoid_print]}\n"),
                    ("own/pubspec.yaml", "name: own\n"),
                    ("own/lib/o.yaml", "linter: {rules: [avoid_print]}\n"),
                ],
            );
            if with_packages {
                write(dir.path(), &[(PACKAGE_CONFIG, config)]);
            }
            let settings = ConfigCache::default().settings(&dir.path().join("a.dart"));
            let settings = settings.unwrap();
            let count = RULES
                .iter()
                .filter(|rule| settings.rules.is_enabled(rule))
                .count();
            (count > 0, settings.notes.len())
        };
        for include in [
            "my opts.yaml",
            "my%20opts.yaml",
            "ROOT/my%20opts.yaml",
            "package:app/o.yaml",
            "package:own/o.yaml",
            "package:lints/recommended.yaml",
            "package:lints/./recommended.yaml",
            "package:lints/recom%6dended.yaml",
        ] {
            assert_eq!(enabled(include, false), (true, 0), "{include}");
        }
        assert_eq!(enabled("package:lints/recommended.yaml", true), (false, 1));
    }

    #[test]
    fn the_source_of_a_package_decides_where_its_libraries_are() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                (
                    "pubspec.yaml",
                    "name: root\nworkspace: [app]\ndependency_overrides: {crypto: {path: crypto}}\n",
                ),
                (
                    "app/pubspec.yaml",
                    "name: app\nresolution: workspace\ndependencies: {path: ^1.9.0, crypto: ^3.0.0, args: ^2.0.0, http: {git: 'https://example.com/http.git'}}\n",
                ),
                (
                    "app/pubspec_overrides.yaml",
                    "dependency_overrides: {path: {path: ../path}}\n",
                ),
                (
                    "app/analysis_options.yaml",
                    "linter: {rules: [avoid_print]}\n",
                ),
                ("path/lib/path.dart", ""),
                (
                    "crypto/pubspec.yaml",
                    "name: crypto\ndependencies: {deep: {path: ../deep}}\n",
                ),
                ("crypto/lib/crypto.dart", ""),
                (
                    "deep/pubspec.yaml",
                    "name: deep\ndependencies: {crypto: {path: ../crypto}}\n",
                ),
                ("deep/lib/deep.dart", ""),
            ],
        );
        let file = dir.path().join("app/lib/main.dart");
        let settings = ConfigCache::default().settings(&file).unwrap();
        let place = |uri| settings.place(uri, &file);
        for name in ["path", "crypto", "deep"] {
            let library = dir.path().join(format!("{name}/lib/{name}.dart"));
            let uri = format!("package:{name}/{name}.dart");
            assert_eq!(settings.place(&uri, &file), Place::File(library));
        }
        assert_eq!(place("package:http/http.dart"), Place::Unknown);
        assert_eq!(place("package:args/args.dart"), Place::Listed(""));
    }

    #[test]
    fn a_package_that_is_not_on_the_disk_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let config = r#"{"configVersion":2,"packages":[
            {"name":"app","rootUri":"../","packageUri":"lib/"},
            {"name":"gone","rootUri":"../../gone","packageUri":"lib/"}]}"#;
        write(
            dir.path(),
            &[
                (
                    "app/pubspec.yaml",
                    "name: app\ndependencies: {away: {path: ../away}}\n",
                ),
                ("app/.dart_tool/package_config.json", config),
                (
                    "app/analysis_options.yaml",
                    "linter: {rules: [avoid_print]}\n",
                ),
                ("app/lib/src/a b.dart", ""),
            ],
        );
        let file = dir.path().join("app/lib/src/main.dart");
        let settings = ConfigCache::default().settings(&file).unwrap();
        let place = |uri| settings.place(uri, &file);
        for uri in [
            "package:gone/a.dart",
            "package:away/a.dart",
            "package:never/a.dart",
        ] {
            assert_eq!(place(uri), Place::Unknown, "{uri}");
        }
        for uri in [
            "package:app/none.dart",
            "none.dart",
            "dart:io",
            "package:flutter/a.dart",
        ] {
            assert_eq!(place(uri), Place::Nowhere, "{uri}");
        }
        let found = Place::File(dir.path().join("app/lib/src/a b.dart"));
        for uri in [
            "a%20b.dart",
            "../src/a b.dart",
            "package:app/src/x/../a%20b.dart",
        ] {
            assert_eq!(place(uri), found, "{uri}");
        }
    }

    #[test]
    fn a_set_can_choose_the_style() {
        let settings = |constraint: &str| {
            let dir = tempfile::tempdir().unwrap();
            let pubspec = format!("dev_dependencies:\n  flame_lint: {constraint}\n");
            write(
                dir.path(),
                &[
                    ("pubspec.yaml", &pubspec),
                    (
                        OPTIONS,
                        "include: package:flame_lint/analysis_options.yaml\n",
                    ),
                ],
            );
            let settings = ConfigCache::default().settings(&dir.path().join("a.dart"));
            let settings = settings.unwrap();
            (settings.options.trailing_commas, settings.notes.len())
        };
        assert_eq!(settings("^1.4.0"), (TrailingCommas::Preserve, 0));
        assert_eq!(settings("1.2.0"), (TrailingCommas::Automate, 0));
        assert_eq!(settings("^1.2.0"), (TrailingCommas::Preserve, 1));
    }

    #[test]
    fn folders_share_the_settings_of_their_package() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[
                (
                    PACKAGE_CONFIG,
                    r#"{"configVersion":2,"packages":[
                        {"name":"app","rootUri":"../","languageVersion":"3.9"},
                        {"name":"bare","rootUri":"../lib/bare/","languageVersion":"3.1"}]}"#,
                ),
                (
                    "lib/own/analysis_options.yaml",
                    "formatter:\n  page_width: 99\n",
                ),
            ],
        );
        let cache = ConfigCache::default();
        let settings = |name: &str| cache.settings(&dir.path().join(name)).unwrap();
        assert!(Arc::ptr_eq(
            &settings("a.dart"),
            &settings("lib/src/deep/b.dart")
        ));
        assert_eq!(settings("lib/own/src/c.dart").options.page_width, 99);
        let bare = settings("lib/bare/src/d.dart").options.language_version;
        assert_eq!(bare, Version::new(3, 1));
        assert_eq!(
            settings("lib/d.dart").options.language_version,
            Version::new(3, 9)
        );
    }

    #[cfg(unix)]
    #[test]
    fn reports_a_config_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let looping = dir.path().join(".dart_tool");
        std::os::unix::fs::symlink(&looping, &looping).unwrap();
        assert!(
            ConfigCache::default()
                .settings(&dir.path().join("main.dart"))
                .is_err()
        );
    }

    #[test]
    fn rejects_broken_options() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &[("analysis_options.yaml", "a: [\n")]);
        assert!(
            ConfigCache::default()
                .settings(&dir.path().join("main.dart"))
                .is_err()
        );
    }
}
