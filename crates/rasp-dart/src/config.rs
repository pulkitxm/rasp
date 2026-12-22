use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde_yaml_ng::{Mapping, Value};
use url::Url;

use crate::options::{Options, TrailingCommas, Version};

const MAX_INCLUDE_DEPTH: usize = 64;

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
    pub analysis: Mapping,
}

type Cached<T> = Mutex<HashMap<PathBuf, T>>;

#[derive(Debug, Default)]
pub struct ConfigCache {
    packages: Cached<Option<Arc<Packages>>>,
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
        let packages = self.packages(directory);
        let language_version = packages
            .as_ref()
            .and_then(|packages| packages.containing(file)?.version)
            .unwrap_or(Version::LATEST);
        let analysis = match find_options(directory, packages.as_deref()) {
            Ok(analysis) => analysis,
            Err(OptionsError::Unresolved) => Mapping::new(),
            Err(OptionsError::Invalid(message)) => return Err(message),
        };
        let mut options = Options {
            language_version,
            ..Options::default()
        };
        apply(&analysis, &mut options);
        Ok(Settings { options, analysis })
    }

    fn packages(&self, directory: &Path) -> Option<Arc<Packages>> {
        cached(&self.packages, directory, || {
            let file = directory
                .ancestors()
                .map(|directory| directory.join(".dart_tool").join("package_config.json"))
                .find(|file| file.is_file())?;
            read_packages(&file).map(Arc::new)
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

fn read_packages(file: &Path) -> Option<Packages> {
    let base = Url::from_file_path(file).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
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

enum OptionsError {
    Unresolved,
    Invalid(String),
}

fn find_options(directory: &Path, packages: Option<&Packages>) -> Result<Mapping, OptionsError> {
    directory
        .ancestors()
        .map(|directory| directory.join("analysis_options.yaml"))
        .find(|file| file.is_file())
        .map_or_else(
            || Ok(Mapping::new()),
            |file| read_options(&file, packages, 0),
        )
}

fn read_options(
    file: &Path,
    packages: Option<&Packages>,
    depth: usize,
) -> Result<Mapping, OptionsError> {
    if depth > MAX_INCLUDE_DEPTH {
        return Err(OptionsError::Invalid(format!(
            "{} includes itself",
            file.display()
        )));
    }
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(Mapping::new());
    };
    let value: Value = serde_yaml_ng::from_str(&text)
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
            Ok(uri) if uri.scheme() == "package" => packages
                .and_then(|packages| packages.resolve(&uri))
                .ok_or(OptionsError::Unresolved)?,
            _ => file.parent().unwrap_or(file).join(&include),
        };
        merge_mapping(&mut merged, read_options(&path, packages, depth + 1)?);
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
        let rules = &settings.analysis["linter"]["rules"];
        assert_eq!(rules["a"], Value::Bool(true));
        assert_eq!(rules["b"], Value::Bool(false));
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
