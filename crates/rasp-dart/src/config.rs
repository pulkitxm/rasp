use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde_yaml_ng::{Mapping, Value};
use url::Url;

use crate::lint::settings::{Excluded, Rules, shipped};
use crate::options::{Options, TrailingCommas, Version};

const MAX_INCLUDE_DEPTH: usize = 64;
const PACKAGE_CONFIG: &str = ".dart_tool/package_config.json";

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
    fn containing(&self, file: &Path) -> Option<&Package> {
        let file = Url::from_file_path(file).ok()?;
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

#[derive(Debug)]
pub struct Settings {
    pub options: Options,
    pub rules: Rules,
    excluded: Vec<Excluded>,
}

impl Settings {
    pub fn is_excluded(&self, file: &Path) -> bool {
        std::path::absolute(file).is_ok_and(|file| {
            self.excluded
                .iter()
                .any(|excluded| excluded.contains(&file))
        })
    }
}

type Cached<T> = Mutex<HashMap<PathBuf, T>>;

#[derive(Debug, Default)]
pub struct ConfigCache {
    packages: Cached<Result<Option<Arc<Packages>>, String>>,
    settings: Cached<Result<Arc<Settings>, String>>,
}

fn cached<T: Clone>(cache: &Cached<T>, key: &Path, compute: impl FnOnce() -> T) -> T {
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
        let directory = file.parent().unwrap_or(&file).to_path_buf();
        cached(&self.settings, &directory, || {
            self.load(&file, &directory).map(Arc::new)
        })
    }

    fn load(&self, file: &Path, directory: &Path) -> Result<Settings, String> {
        let packages = self.packages(directory)?;
        let language_version = match &packages {
            Some(packages) => packages
                .containing(file)
                .and_then(|package| package.version),
            None if nearest(directory, PACKAGE_CONFIG)?.is_none() => pubspec_version(directory)?,
            None => None,
        }
        .unwrap_or(Version::LATEST);
        let formatter = match find_options(directory, packages.as_deref()) {
            Ok(options) => options,
            Err(OptionsError::Unresolved) => Mapping::new(),
            Err(OptionsError::Invalid(message)) => return Err(message),
        };
        let lint = lint_options(directory, packages.as_deref())?;
        let mut options = Options {
            language_version,
            ..Options::default()
        };
        apply(&formatter, &mut options);
        let rules = lint
            .first()
            .map_or_else(Rules::default, |(_, options)| Rules::new(options));
        Ok(Settings {
            options,
            rules,
            excluded: lint
                .iter()
                .map(|(directory, options)| Excluded::new(directory, options))
                .collect(),
        })
    }

    fn packages(&self, directory: &Path) -> Result<Option<Arc<Packages>>, String> {
        cached(&self.packages, directory, || {
            let nearest = nearest(directory, PACKAGE_CONFIG)?;
            Ok(nearest
                .and_then(|(file, content)| read_packages(&file, &content))
                .map(Arc::new))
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

fn nearest(directory: &Path, name: &str) -> Result<Option<(PathBuf, Vec<u8>)>, String> {
    for directory in directory.ancestors() {
        let file = directory.join(name);
        if let Some(content) = read(&file)? {
            return Ok(Some((file, content)));
        }
    }
    Ok(None)
}

fn read_packages(file: &Path, content: &[u8]) -> Option<Packages> {
    let base = Url::from_file_path(file).ok()?;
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
        let named = read(&directory.join("pubspec.yaml"))?.and_then(|content| {
            let pubspec: Value = serde_yaml_ng::from_slice(&content).ok()?;
            lower_bound(pubspec.get("environment")?.get("sdk")?.as_str()?)
        });
        if named.is_some() {
            return Ok(named);
        }
    }
    Ok(None)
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

#[derive(Clone, Copy)]
enum Unknown {
    Fails,
    IsSkipped,
}

enum OptionsError {
    Unresolved,
    Invalid(String),
}

fn find_options(directory: &Path, packages: Option<&Packages>) -> Result<Mapping, OptionsError> {
    match nearest(directory, "analysis_options.yaml").map_err(OptionsError::Invalid)? {
        Some((file, _)) => read_options(&file, packages, Unknown::Fails, 0),
        None => Ok(Mapping::new()),
    }
}

fn lint_options(
    directory: &Path,
    packages: Option<&Packages>,
) -> Result<Vec<(PathBuf, Mapping)>, String> {
    let mut found = Vec::new();
    for directory in directory.ancestors() {
        let file = directory.join("analysis_options.yaml");
        if file.is_file() {
            match read_options(&file, packages, Unknown::IsSkipped, 0) {
                Ok(options) => found.push((directory.to_path_buf(), options)),
                Err(OptionsError::Unresolved) => {}
                Err(OptionsError::Invalid(message)) => return Err(message),
            }
        }
        if !found.is_empty() && directory.join("pubspec.yaml").is_file() {
            break;
        }
    }
    Ok(found)
}

fn read_options(
    file: &Path,
    packages: Option<&Packages>,
    unknown: Unknown,
    depth: usize,
) -> Result<Mapping, OptionsError> {
    if depth > MAX_INCLUDE_DEPTH {
        return Err(OptionsError::Invalid(format!(
            "{} includes itself",
            file.display()
        )));
    }
    let Some(content) = read(file).map_err(OptionsError::Invalid)? else {
        return Ok(Mapping::new());
    };
    let value: Value = serde_yaml_ng::from_slice(&content)
        .map_err(|error| OptionsError::Invalid(format!("{}: {error}", file.display())))?;
    let Value::Mapping(mut options) = value else {
        return Ok(Mapping::new());
    };
    let includes = match options.shift_remove("include") {
        None | Some(Value::Null) => return Ok(options),
        Some(Value::String(include)) => vec![include],
        Some(Value::Sequence(includes)) => includes
            .into_iter()
            .map(|include| match include {
                Value::String(include) => Ok(include),
                _ => Err(OptionsError::Unresolved),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(OptionsError::Unresolved),
    };
    let mut merged = Mapping::new();
    for include in includes {
        let path = match Url::parse(&include) {
            Ok(uri) if uri.scheme() == "package" => {
                let path = packages.and_then(|packages| packages.resolve(&uri));
                match (path, unknown) {
                    (Some(path), _) => path,
                    (None, Unknown::Fails) => return Err(OptionsError::Unresolved),
                    (None, Unknown::IsSkipped) => {
                        merge_mapping(&mut merged, shipped(&include).unwrap_or_default());
                        continue;
                    }
                }
            }
            _ => file.parent().unwrap_or(file).join(&include),
        };
        merge_mapping(
            &mut merged,
            read_options(&path, packages, unknown, depth + 1)?,
        );
    }
    merge_mapping(&mut merged, options);
    Ok(merged)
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
    use std::collections::BTreeSet;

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
        assert_eq!(settings.rules.enabled(), BTreeSet::from(["a".to_owned()]));
    }

    #[test]
    fn the_language_version_is_the_lower_bound_of_the_sdk_constraint() {
        for (constraint, version) in [
            ("^3.5.0", Some((3, 5))),
            (">=2.12.0 <4.0.0", Some((2, 12))),
            ("<4.0.0 >=2.17.6", Some((2, 17))),
            (">=3.0.0-0 <4.0.0", Some((3, 0))),
            (">3.1.0", Some((3, 1))),
            (">= 3.0.0", Some((3, 0))),
            ("< 4.0.0 >= 2.17.6", Some((2, 17))),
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
        write(dir.path(), &[("lib/pubspec.yaml", "name: stub\n")]);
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
    fn uses_defaults_when_an_include_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            &[(
                "analysis_options.yaml",
                "include: package:missing/base.yaml\nformatter:\n  page_width: 100\n",
            )],
        );
        let settings = ConfigCache::default()
            .settings(&dir.path().join("main.dart"))
            .unwrap();
        assert_eq!(settings.options.page_width, 80);
        assert_eq!(settings.options.language_version, Version::LATEST);
        assert!(settings.rules.enabled().is_empty());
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
        let enabled = settings.rules.enabled();
        assert!(enabled.contains("empty_catches") && enabled.contains("unnecessary_new"));
        assert!(!enabled.contains("file_names") && !enabled.contains("unnecessary_late"));
        assert!(settings.is_excluded(&file));
        assert!(!settings.is_excluded(&dir.path().join("test/main.dart")));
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
