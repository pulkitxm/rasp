use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde_yaml_ng::{Mapping, Value};
use url::Url;

use crate::constraint::{Constraint, PackageVersion};
use crate::lint::RULES;
use crate::lint::sets::{self, LintSet};
use crate::lint::settings::{Excluded, Rules};
use crate::options::{Options, TrailingCommas, Version};

const MAX_INCLUDE_DEPTH: usize = 64;
const PACKAGE_CONFIG: &str = ".dart_tool/package_config.json";
const FLUTTER: [&str; 6] = [
    "flutter",
    "flutter_driver",
    "flutter_localizations",
    "flutter_test",
    "flutter_web_plugins",
    "integration_test",
];
const WITHOUT_PRINT: &str = include_str!("lint/without_print.txt");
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
struct Packages(Vec<Package>);

impl Packages {
    fn has_root(&self, directory: &Path) -> bool {
        Url::from_directory_path(directory)
            .is_ok_and(|directory| self.0.iter().any(|package| package.root == directory))
    }

    fn containing(&self, directory: &Path) -> Option<&Package> {
        let file = Url::from_directory_path(directory).ok()?;
        self.0
            .iter()
            .filter(|package| file.as_str().starts_with(package.root.as_str()))
            .max_by_key(|package| package.root.as_str().len())
    }

    fn resolve(&self, uri: &Url) -> Option<PathBuf> {
        let (name, rest) = uri.path().split_once('/')?;
        let package = self.0.iter().find(|package| package.name == name)?;
        package.library.join(rest).ok()?.to_file_path().ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Note {
    MissingInclude { include: String, file: PathBuf },
    DamagedPackages { file: PathBuf },
    UncertainStyle { file: PathBuf },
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
    pub uncertain_rules: BTreeSet<&'static str>,
    excluded: Vec<Excluded>,
    packages: Arc<Resolved>,
    local: HashMap<String, PathBuf>,
    scope: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Place {
    File(PathBuf),
    Nowhere,
    Unknown,
}

impl Settings {
    pub(crate) fn scope(&self) -> &Path {
        &self.scope
    }

    pub(crate) fn place(&self, uri: &str, from: &Path) -> Place {
        let file = |path: PathBuf| {
            if path.is_file() {
                Place::File(path)
            } else {
                Place::Nowhere
            }
        };
        let Some((scheme, path)) = uri.split_once(':') else {
            return file(from.with_file_name("").join(uri));
        };
        let Some((name, rest)) = path.split_once('/').filter(|_| scheme == "package") else {
            return Place::Nowhere;
        };
        if FLUTTER.contains(&name) {
            return Place::Nowhere;
        }
        let known = Url::parse(uri)
            .ok()
            .and_then(|uri| self.packages.packages()?.resolve(&uri))
            .or_else(|| Some(self.local.get(name)?.join(rest)));
        match known {
            Some(path) => file(path),
            None if WITHOUT_PRINT.lines().any(|known| known == name) => Place::Nowhere,
            None => Place::Unknown,
        }
    }

    pub fn is_excluded(&self, file: &Path) -> bool {
        std::path::absolute(file).is_ok_and(|file| {
            self.excluded
                .iter()
                .any(|excluded| excluded.contains(&file))
        })
    }
}

pub(crate) type Cached<T> = Mutex<HashMap<PathBuf, T>>;

#[derive(Debug, Default)]
pub struct ConfigCache {
    packages: Cached<Result<Arc<Resolved>, String>>,
    settings: Cached<Result<Arc<Settings>, String>>,
}

pub(crate) fn cached<T: Clone>(cache: &Cached<T>, key: &Path, compute: impl FnOnce() -> T) -> T {
    let known = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(key)
        .cloned();
    known.unwrap_or_else(|| {
        let value = compute();
        _ = cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_path_buf(), value.clone());
        value
    })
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
                _ => load(directory, resolved).map(Arc::new),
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

fn load(directory: &Path, resolved: Arc<Resolved>) -> Result<Settings, String> {
    let mut notes = BTreeSet::new();
    let language_version = match resolved.packages().map(|found| found.containing(directory)) {
        Some(Some(package)) => package.version,
        _ => pubspec_version(directory)?,
    };
    if let Resolved::Damaged(file) = &*resolved {
        if language_version.is_none() {
            return Err(format!("{} is damaged", file.display()));
        }
        _ = notes.insert(Note::DamagedPackages { file: file.clone() });
    }
    let pins = Pins::of(directory)?;
    let mut search = Search {
        resolved: &resolved,
        pins,
        notes,
        choice: 0,
        choices: 1,
    };
    let language_version = language_version.unwrap_or(Version::LATEST);
    let mut settings = search.settings(directory, language_version)?;
    let certain = settings.rules.clone();
    for choice in 1..search.choices {
        search.choice = choice;
        let other = search.settings(directory, language_version)?;
        if other.options.style() != settings.options.style()
            && let Some((folder, _)) = search.options(directory)?.first()
        {
            _ = search.notes.insert(Note::UncertainStyle {
                file: folder.join(OPTIONS),
            });
        }
        for &rule in RULES {
            if other.rules.is_enabled(rule) != certain.is_enabled(rule) {
                settings.rules.disable(rule);
                _ = settings.uncertain_rules.insert(rule);
            }
        }
    }
    settings.notes = search.notes;
    settings.local = search.pins.local;
    settings.scope = search.pins.scope;
    settings.packages = resolved;
    Ok(settings)
}

#[derive(Debug, Default)]
struct Pins {
    constraints: HashMap<String, Option<Constraint>>,
    local: HashMap<String, PathBuf>,
    scope: PathBuf,
}

impl Pins {
    fn of(directory: &Path) -> Result<Self, String> {
        let mut pins = Self::default();
        let mut locked = None;
        for directory in directory.ancestors() {
            if locked.is_none() {
                locked = read_yaml(&directory.join("pubspec.lock"))?;
            }
            let Some(pubspec) = read_yaml(&directory.join("pubspec.yaml"))? else {
                continue;
            };
            pins.scope = directory.to_path_buf();
            pins.add_local(directory, &pubspec)?;
            for section in ["dependency_overrides", "dependencies", "dev_dependencies"] {
                let Some(Value::Mapping(packages)) = pubspec.get(section) else {
                    continue;
                };
                for (name, source) in packages {
                    if let (Some(name), Some(path)) =
                        (name.as_str(), source.get("path").and_then(Value::as_str))
                    {
                        pins.add_library(name, &directory.join(path));
                    }
                    let Some(name) = name.as_str().filter(|name| sets::is_known(name)) else {
                        continue;
                    };
                    _ = pins
                        .constraints
                        .entry(name.to_owned())
                        .or_insert_with(|| constraint(source));
                }
            }
        }
        if let Some(Value::Mapping(packages)) =
            locked.as_ref().and_then(|lock| lock.get("packages"))
        {
            for (name, package) in packages {
                let Some(name) = name.as_str().filter(|name| sets::is_known(name)) else {
                    continue;
                };
                let is_hosted = package.get("source").and_then(Value::as_str) == Some("hosted");
                let version = package
                    .get("version")
                    .and_then(Value::as_str)
                    .filter(|_| is_hosted)
                    .and_then(PackageVersion::parse);
                _ = pins
                    .constraints
                    .insert(name.to_owned(), version.map(Constraint::exactly));
            }
        }
        Ok(pins)
    }
}

impl Pins {
    fn add_library(&mut self, name: &str, root: &Path) {
        _ = self
            .local
            .entry(name.to_owned())
            .or_insert_with(|| root.join("lib"));
    }

    fn add_local(&mut self, directory: &Path, pubspec: &Value) -> Result<(), String> {
        if let Some(name) = pubspec.get("name").and_then(Value::as_str) {
            self.add_library(name, directory);
        }
        let members = pubspec.get("workspace").and_then(Value::as_sequence);
        for member in members.into_iter().flatten().filter_map(Value::as_str) {
            let root = directory.join(member);
            let pubspec = read_yaml(&root.join("pubspec.yaml"))?;
            if let Some(name) = pubspec
                .as_ref()
                .and_then(|pubspec| pubspec.get("name")?.as_str())
            {
                self.add_library(name, &root);
            }
        }
        Ok(())
    }
}

fn constraint(source: &Value) -> Option<Constraint> {
    match source {
        Value::Null => Constraint::parse("any"),
        Value::Mapping(source) if source.contains_key("hosted") || source.len() == 1 => {
            Constraint::parse(source.get("version")?.as_str()?)
        }
        _ => Constraint::parse(source.as_str()?),
    }
}

fn read_yaml(file: &Path) -> Result<Option<Value>, String> {
    Ok(read(file)?.and_then(|content| serde_yaml_ng::from_slice(&content).ok()))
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

fn read(file: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(file) {
        Ok(content) => Ok(Some(content)),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::IsADirectory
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
    Some(Packages(packages))
}

fn directory_url(url: &Url) -> Option<Url> {
    if url.path().ends_with('/') {
        Some(url.clone())
    } else {
        Url::parse(&format!("{url}/")).ok()
    }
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

fn pubspec_version(directory: &Path) -> Result<Option<Version>, String> {
    for directory in directory.ancestors() {
        let content = read(&directory.join("pubspec.yaml"))?;
        let version = content.as_deref().and_then(sdk_version);
        if version.is_some() {
            return Ok(version);
        }
    }
    Ok(None)
}

fn sdk_version(pubspec: &[u8]) -> Option<Version> {
    let pubspec: Value = serde_yaml_ng::from_slice(pubspec).ok()?;
    lower_bound(pubspec.get("environment")?.get("sdk")?.as_str()?)
}

fn lower_bound(constraint: &str) -> Option<Version> {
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

struct Search<'a> {
    resolved: &'a Resolved,
    pins: Pins,
    notes: BTreeSet<Note>,
    choice: usize,
    choices: usize,
}

#[derive(Clone, Copy)]
enum Origin<'a> {
    File(&'a Path),
    Set(LintSet),
}

impl Search<'_> {
    fn settings(
        &mut self,
        directory: &Path,
        language_version: Version,
    ) -> Result<Settings, String> {
        let found = self.options(directory)?;
        let nearest = found.first().map(|(_, options)| options);
        let mut options = Options {
            language_version,
            ..Options::default()
        };
        if let Some(analysis) = nearest {
            apply(analysis, &mut options);
        }
        Ok(Settings {
            options,
            rules: nearest.map_or_else(Rules::default, Rules::new),
            notes: BTreeSet::new(),
            uncertain_rules: BTreeSet::new(),
            packages: Arc::new(Resolved::Missing),
            local: HashMap::new(),
            scope: PathBuf::new(),
            excluded: found
                .iter()
                .map(|(directory, options)| Excluded::new(directory, options))
                .collect(),
        })
    }

    fn options(&mut self, directory: &Path) -> Result<Vec<(PathBuf, Mapping)>, String> {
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

    fn read(&mut self, file: &Path, depth: usize) -> Result<Option<Mapping>, String> {
        if depth > MAX_INCLUDE_DEPTH {
            return Err(format!("{} includes itself", file.display()));
        }
        let Some(content) = read(file)? else {
            return Ok(None);
        };
        let value: Value = serde_yaml_ng::from_slice(&content)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let Value::Mapping(options) = value else {
            return Ok(Some(Mapping::new()));
        };
        self.merged(options, Origin::File(file), depth).map(Some)
    }

    fn merged(
        &mut self,
        mut options: Mapping,
        origin: Origin<'_>,
        depth: usize,
    ) -> Result<Mapping, String> {
        let includes = match options.shift_remove("include") {
            Some(Value::Sequence(includes)) => includes,
            Some(include) => vec![include],
            None => Vec::new(),
        };
        let mut merged = Mapping::new();
        for include in includes.iter().filter_map(Value::as_str) {
            if let Some(options) = self.included(include, origin, depth + 1)? {
                merge_mapping(&mut merged, options);
            } else if let Origin::File(file) = origin {
                _ = self.notes.insert(Note::MissingInclude {
                    include: include.to_owned(),
                    file: file.to_path_buf(),
                });
            }
        }
        merge_mapping(&mut merged, options);
        Ok(merged)
    }

    fn included(
        &mut self,
        include: &str,
        origin: Origin<'_>,
        depth: usize,
    ) -> Result<Option<Mapping>, String> {
        let uri = Url::parse(include)
            .ok()
            .filter(|uri| uri.scheme() == "package");
        let path = match (&uri, origin) {
            (Some(uri), _) => self
                .resolved
                .packages()
                .and_then(|packages| packages.resolve(uri)),
            (None, Origin::File(file)) => Some(file.parent().unwrap_or(file).join(include)),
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
        let found = match origin {
            Origin::Set(set) if set.is_from(package) => set.beside(file).into_iter().collect(),
            _ => {
                let needed = match origin {
                    Origin::Set(set) => set.needs(package),
                    Origin::File(_) => None,
                };
                match self.pins.constraints.get(package) {
                    Some(None) => Vec::new(),
                    Some(Some(constraint)) => sets::find(package, file, constraint),
                    None => sets::find(package, file, &needed.unwrap_or_default()),
                }
            }
        };
        self.choices = self.choices.max(found.len());
        match found.get(self.choice).or(found.last()) {
            Some(&set) => {
                if depth > MAX_INCLUDE_DEPTH {
                    return Ok(None);
                }
                self.merged(set.options(), Origin::Set(set), depth)
                    .map(Some)
            }
            None => Ok(None),
        }
    }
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
            for value in overrides {
                if !defaults.contains(&value) {
                    defaults.push(value);
                }
            }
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

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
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
                ("pubspec.yaml", "name: app\n"),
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
        assert!(settings.is_excluded(&file));
        assert!(!settings.is_excluded(&dir.path().join("test/main.dart")));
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
        assert_eq!(check(">=4.0.0 <6.0.0", ""), (false, true, 0));
        assert_eq!(check(">=4.0.0 <6.0.0", &hosted("5.0.0")), (true, false, 0));
        assert_eq!(check(">=4.0.0 <6.0.0", &hosted("4.0.0")), (false, false, 0));
        assert_eq!(check("^5.0.0", &lock("git", "5.0.0")), (false, false, 1));
        assert_eq!(check("{path: ../rules}", ""), (false, false, 1));
        assert_eq!(check("^5.0.0", &hosted("99.0.0")), (false, false, 1));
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
