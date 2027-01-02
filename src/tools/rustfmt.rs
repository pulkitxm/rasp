use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::hash::Hash;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use ignore::gitignore::GitignoreBuilder;
use rasp_rustfmt::{Channel, Config};
use rustc_hash::FxHashMap;

use super::rust::is_rust;
use super::rust_scope::{MODULES, Scope, normal};
use super::tool_key::Above;

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> Vec<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .collect()
}

fn listed(names: impl Iterator<Item = String>) -> Option<String> {
    let mut names: Vec<String> = names.collect();
    let last = names.pop()?;
    Some(if names.is_empty() {
        last
    } else {
        format!("{} and {last}", names.join(", "))
    })
}

fn note(settings: &Settings, config: &Config) {
    let mut found = Vec::new();
    if let Some(names) = listed(config.nightly_only().into_iter().map(str::to_owned)) {
        found.push(format!(
            "only nightly rustfmt reads {names} from rustfmt.toml, so Rust files were formatted without; name a nightly toolchain in rust-toolchain.toml to apply them"
        ));
    }
    if let Some((source, _)) = &settings.source {
        let source = crate::skipped::shown(source);
        let several = if config.unknown().count() > 1 {
            "s"
        } else {
            ""
        };
        if let Some(names) = listed(config.unknown().map(|name| format!("`{name}`"))) {
            found.push(format!(
                "unknown configuration option{several} {names} in {source}"
            ));
        }
        for (name, instead) in config.deprecated() {
            found.push(format!(
                "`{name}` in {source} is deprecated, use `{instead}` instead"
            ));
        }
        for name in config.too_wide() {
            found.push(format!(
                "`{name}` in {source} is larger than `max_width`, so it is set to `max_width`"
            ));
        }
    }
    if let Some(name) = &settings.toolchain.other_version {
        found.push(format!(
            "the Rust toolchain of this project is {name}, but rasp formats as rustfmt {RUSTFMT} of Rust {RUST}, so `cargo fmt` can give another result"
        ));
    }
    NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(found);
}

type Memo<K, V> = RefCell<FxHashMap<K, V>>;

fn once<K: Clone + Eq + Hash, V: Clone>(memo: &Memo<K, V>, key: &K, find: impl FnOnce() -> V) -> V {
    if let Some(known) = memo.borrow().get(key) {
        return known.clone();
    }
    let found = find();
    drop(memo.borrow_mut().insert(key.clone(), found.clone()));
    found
}

const MANIFEST: &[&str] = &["Cargo.toml"];
const TOOLCHAIN: &[&str] = &["rust-toolchain", "rust-toolchain.toml"];
const CONFIG: &[&str] = &[".rustfmt.toml", "rustfmt.toml"];
const RUSTFMT: &str = "1.11.0";
const RUST: &str = "1.100.1";

#[derive(Clone, Debug)]
struct Settings {
    source: Option<(PathBuf, String)>,
    edition: Option<String>,
    toolchain: Toolchain,
}

impl Settings {
    fn config(&self) -> Result<Config> {
        let (text, place) = match &self.source {
            Some((path, text)) => (text.as_str(), path.display().to_string()),
            None => ("", "the edition in Cargo.toml".to_owned()),
        };
        Config::from_toml(text, self.edition.as_deref(), self.toolchain.channel)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("cannot use {place}"))
    }
}

#[derive(Default)]
struct Rustup {
    default: Option<String>,
    overrides: BTreeMap<PathBuf, String>,
}

impl Rustup {
    fn places() -> impl Iterator<Item = PathBuf> {
        let home = set("RUSTUP_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".rustup")));
        home.map(|home| home.join("settings.toml"))
            .into_iter()
            .chain(cfg!(unix).then(|| PathBuf::from("/etc/rustup/settings.toml")))
    }

    fn load() -> Self {
        let mut found = Self::default();
        for (index, file) in Self::places().enumerate() {
            let Some(settings) = table(&file) else {
                continue;
            };
            if found.default.is_none() {
                found.default = settings
                    .get("default_toolchain")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned);
            }
            let overrides = settings.get("overrides").and_then(toml::Value::as_table);
            if let Some(overrides) = overrides.filter(|_| index == 0) {
                found.overrides = overrides
                    .iter()
                    .filter_map(|(dir, name)| {
                        let dir = dunce::simplified(Path::new(dir)).to_path_buf();
                        Some((dir, name.as_str()?.to_owned()))
                    })
                    .collect();
            }
        }
        found
    }
}

fn table(path: &Path) -> Option<toml::Table> {
    toml::from_str(&rasp_write::own_text(path)?).ok()
}

fn set(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

fn excludes(root: &toml::Table, dir: &Path, member: &Path) -> bool {
    let names = |key: &str| {
        root.get("workspace")
            .and_then(|workspace| workspace.get(key))
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
            .any(|name| member.starts_with(normal(&dir.join(name))))
    };
    names("exclude") && !names("members")
}

#[derive(Clone, Debug)]
struct Toolchain {
    channel: Channel,
    other_version: Option<String>,
}

impl Toolchain {
    fn named(toolchain: &str) -> Self {
        let name = Path::new(toolchain)
            .file_name()
            .map_or_default(OsStr::to_string_lossy);
        Self {
            channel: if name.starts_with("nightly") {
                Channel::Nightly
            } else {
                Channel::Stable
            },
            other_version: other_version(&name),
        }
    }
}

fn is_number(text: &&str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn other_version(toolchain: &str) -> Option<String> {
    let mut parts = toolchain.split('-');
    let release = parts.next()?;
    if matches!(release, "stable" | "beta" | "nightly") {
        let date: Vec<&str> = parts.take(3).take_while(is_number).collect();
        return (date.len() == 3).then(|| format!("{release}-{}", date.join("-")));
    }
    let numbers: Vec<&str> = release.split('.').collect();
    let (2 | 3, true) = (numbers.len(), numbers.iter().all(is_number)) else {
        return None;
    };
    if let Some(beta) = parts.next().filter(|part| part.starts_with("beta")) {
        return Some(format!("{release}-{beta}"));
    }
    let ours = RUST.split('.').take(2);
    (!numbers.into_iter().take(2).eq(ours)).then(|| release.to_owned())
}

enum Pinned {
    Toolchain(Toolchain),
    Default,
}

fn pinned(file: &Path) -> Result<Option<Pinned>, String> {
    let text = crate::engine::read_text(file)
        .map_err(|error| format!("cannot read the toolchain from {}: {error}", file.display()))?;
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return Ok(Some(Pinned::Toolchain(Toolchain::named(text.trim()))));
    };
    Ok(table.get("toolchain").map(|toolchain| {
        toolchain
            .get("channel")
            .or_else(|| toolchain.get("path"))
            .map_or(Pinned::Default, |name| {
                Pinned::Toolchain(Toolchain::named(name.as_str().unwrap_or_default()))
            })
    }))
}

type Nearest = Result<Option<PathBuf>, String>;
type Table = Result<Option<Rc<toml::Table>>, String>;
type Edition = Result<Option<String>, String>;

#[derive(Default)]
struct Project {
    nearest: Memo<(OsString, &'static str), Nearest>,
    tables: Memo<PathBuf, Table>,
    texts: Memo<PathBuf, Result<String, String>>,
    editions: Memo<PathBuf, Edition>,
    toolchains: Memo<PathBuf, Result<Toolchain, String>>,
    rustup: OnceCell<Rustup>,
}

impl Project {
    fn nearest(&self, dir: &Path, names: &'static [&'static str]) -> Nearest {
        let mut passed = Vec::new();
        let mut found = Ok(None);
        for dir in dir.ancestors() {
            let key = (
                dir.as_os_str().to_owned(),
                names.first().copied().unwrap_or_default(),
            );
            if let Some(known) = self.nearest.borrow().get(&key) {
                found.clone_from(known);
                break;
            }
            passed.push(key);
            found = file_in(dir, names);
            if !matches!(found, Ok(None)) {
                break;
            }
        }
        self.nearest
            .borrow_mut()
            .extend(passed.into_iter().map(|key| (key, found.clone())));
        found
    }

    fn table(&self, path: &Path) -> Table {
        once(&self.tables, &path.to_path_buf(), || {
            let folder = path.parent().unwrap_or(path);
            if file_in(folder, MANIFEST)?.is_none() {
                return Ok(None);
            }
            crate::engine::read_text(path)
                .map_err(|error| error.to_string())
                .and_then(|text| toml::from_str(&text).map_err(|error| error.message().to_owned()))
                .map(|table| Some(Rc::new(table)))
                .map_err(|error| {
                    format!("cannot read the edition from {}: {error}", path.display())
                })
        })
    }

    fn edition(&self, dir: &Path) -> Edition {
        let Some(member) = self.nearest(dir, MANIFEST)? else {
            return Ok(None);
        };
        once(&self.editions, &member, || self.edition_in(&member))
    }

    fn edition_in(&self, member: &Path) -> Edition {
        let Some(table) = self.table(member)? else {
            return Ok(None);
        };
        let shared = |table: &toml::Table| {
            let package = table.get("workspace")?.get("package")?;
            Some(package.get("edition")?.as_str()?.to_owned())
        };
        let Some(package) = table.get("package").or_else(|| table.get("project")) else {
            return Ok(shared(&table));
        };
        match package.get("edition") {
            None => return Ok(Some("2015".to_owned())),
            Some(toml::Value::String(edition)) => return Ok(Some(edition.clone())),
            Some(_) => {}
        }
        let root = if table.contains_key("workspace") {
            Some(table)
        } else if let Some(root) = package.get("workspace").and_then(toml::Value::as_str) {
            self.table(&normal(&member.with_file_name(root)).join("Cargo.toml"))?
        } else {
            let mut found = None;
            for dir in member.ancestors().skip(2) {
                found = self.table(&dir.join("Cargo.toml"))?.filter(|table| {
                    table.contains_key("workspace") && !excludes(table, dir, member)
                });
                if found.is_some() {
                    break;
                }
            }
            found
        };
        root.and_then(|root| shared(&root))
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "cannot read the edition from {}: no workspace sets it",
                    member.display()
                )
            })
    }

    fn toolchain(&self, dir: &Path) -> Result<Toolchain, String> {
        if let Some(name) = set("RUSTUP_TOOLCHAIN") {
            return Ok(Toolchain::named(&name.to_string_lossy()));
        }
        once(&self.toolchains, &dir.to_path_buf(), || {
            let rustup = self.rustup.get_or_init(Rustup::load);
            for dir in dir.ancestors() {
                if let Some(name) = rustup.overrides.get(dir) {
                    return Ok(Toolchain::named(name));
                }
                let Some(file) = file_in(dir, TOOLCHAIN)? else {
                    continue;
                };
                match pinned(&file)? {
                    Some(Pinned::Toolchain(toolchain)) => return Ok(toolchain),
                    Some(Pinned::Default) => break,
                    None => {}
                }
            }
            Ok(Toolchain::named(
                rustup.default.as_deref().unwrap_or_default(),
            ))
        })
    }

    fn source(&self, dir: &Path) -> Result<Option<(PathBuf, String)>> {
        let mut found = self.nearest(dir, CONFIG);
        for dir in user_dirs() {
            if !matches!(found, Ok(None)) {
                break;
            }
            found = file_in(&dir, CONFIG);
        }
        let Some(path) = found.map_err(anyhow::Error::msg)? else {
            return Ok(None);
        };
        let path = crate::canonical::simple(&path).unwrap_or(path);
        let text = once(&self.texts, &path, || {
            crate::engine::read_text(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))
        });
        Ok(Some((path, text.map_err(anyhow::Error::msg)?)))
    }

    fn settings(&self, dir: &Path) -> Result<Settings> {
        let resolved = dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        Ok(Settings {
            source: self.source(&resolved)?,
            edition: self.edition(dir).map_err(anyhow::Error::msg)?,
            toolchain: self.toolchain(&resolved).map_err(anyhow::Error::msg)?,
        })
    }

    fn scope(&self, files: &[&PathBuf]) -> Result<Scope> {
        if rasp_crash::crashes_of(MODULES) > 0 {
            return Ok(Scope::default());
        }
        let folders: BTreeSet<&Path> = files.iter().filter_map(|file| file.parent()).collect();
        let packages: BTreeMap<PathBuf, Rc<toml::Table>> = folders
            .into_iter()
            .filter_map(|folder| {
                let manifest = self.nearest(folder, MANIFEST).ok()??;
                let table = self.table(&manifest).ok()??;
                Some((manifest.parent()?.to_path_buf(), table))
            })
            .collect();
        Scope::of(
            packages
                .iter()
                .map(|(package, manifest)| (package.as_path(), &**manifest)),
        )
    }
}

fn file_in(dir: &Path, names: &[&str]) -> Nearest {
    for name in names {
        let path = dir.join(name);
        match rasp_write::metadata(&path) {
            Ok(meta) if meta.is_file() => return Ok(Some(path)),
            Err(error)
                if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                return Err(format!("cannot read {}: {error}", path.display()));
            }
            _ => {}
        }
    }
    Ok(None)
}

fn user_dirs() -> Vec<PathBuf> {
    let home = std::env::home_dir();
    let config = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home.as_ref()
            .map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .or_else(|| home.as_ref().map(|home| home.join(".config")))
    };
    home.into_iter()
        .chain(config.map(|dir| dir.join("rustfmt")))
        .collect()
}

fn folder_of(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    Ok(path
        .ancestors()
        .skip(1)
        .find(|dir| dir.is_dir())
        .unwrap_or(&path)
        .to_path_buf())
}

#[derive(Default)]
pub(crate) struct Read {
    folders: Vec<PathBuf>,
    manifests: Vec<PathBuf>,
}

pub(crate) fn places(read: &Read) -> Vec<PathBuf> {
    let mut folders = Above::default();
    for folder in &read.folders {
        folders.add(folder);
        if let Ok(resolved) = dunce::canonicalize(folder) {
            folders.add(&resolved);
        }
    }
    let mut places: Vec<PathBuf> = folders
        .dirs
        .iter()
        .flat_map(|dir| {
            let names = CONFIG.iter().chain(TOOLCHAIN).chain(MANIFEST);
            names.map(|name| dir.join(name))
        })
        .chain(
            user_dirs()
                .iter()
                .flat_map(|dir| CONFIG.iter().map(|name| dir.join(name))),
        )
        .chain(Rustup::places())
        .collect();
    places.extend(read.manifests.iter().cloned());
    places
}

pub(crate) fn identity(files: &[PathBuf]) -> Option<(String, Read)> {
    let project = Project::default();
    let folders: BTreeSet<PathBuf> = files
        .iter()
        .map(|file| folder_of(file))
        .collect::<Result<_>>()
        .ok()?;
    let mut read = Read {
        folders: folders.iter().cloned().collect(),
        manifests: Vec::new(),
    };
    let mut groups: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for folder in folders {
        let _reading = rasp_crash::reading(super::Formatter::Rustfmt.name(), &folder);
        let settings = match project.settings(&folder) {
            Ok(settings) => {
                if let Ok(config) = settings.config() {
                    note(&settings, &config);
                }
                format!("{settings:?}")
            }
            Err(error) => format!("{error:#}"),
        };
        groups.entry(settings).or_default().push(folder);
    }
    read.manifests = project.tables.into_inner().into_keys().collect();
    let identity = match groups.len() {
        1 => format!("{:?}", groups.keys()),
        _ => format!("{groups:?}"),
    };
    Some((identity, read))
}

pub(crate) fn leaves_out(path: &Path) -> Result<bool> {
    let Ok(path) = std::path::absolute(path) else {
        return Ok(false);
    };
    Ok(Project::default().scope(&[&path])?.leaves_out(&path))
}

pub(crate) fn unknown_modules(root: &Path) -> Option<String> {
    let crash = rasp_crash::crashes()
        .iter()
        .find(|crash| crash.engine == MODULES)?;
    rasp_crash::tell(MODULES, &crash.path);
    Some(format!(
        "rasp cannot tell which Rust files to leave alone, because {MODULES} crashed on {}: {}",
        crate::engine::relative(root, &crash.path),
        crash.reason
    ))
}

pub(crate) fn is_left_out(path: &Path) -> Result<bool> {
    Ok(is_rust(&path.to_string_lossy()) && (leaves_out(path)? || is_opted_out(path)))
}

pub(crate) fn in_scope(files: Vec<PathBuf>) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let rust: BTreeMap<PathBuf, PathBuf> = files
        .iter()
        .filter(|file| is_rust(&file.to_string_lossy()))
        .filter_map(|file| Some((file.clone(), std::path::absolute(file).ok()?)))
        .collect();
    let scope = Project::default().scope(&rust.values().collect::<Vec<_>>())?;
    Ok(files
        .into_iter()
        .partition(|file| !rust.get(file).is_some_and(|file| scope.leaves_out(file))))
}

fn ignored(config: &Config, source: &Path, path: &Path) -> Result<bool> {
    if config.ignored().is_empty() {
        return Ok(false);
    }
    let resolve =
        |path: &Path| crate::canonical::simple(path).unwrap_or_else(|_| path.to_path_buf());
    let mut rules = GitignoreBuilder::new(resolve(source.parent().unwrap_or(source)));
    for rule in config.ignored() {
        _ = rules.add_line(None, &rule.to_string_lossy())?;
    }
    let path = resolve(path);
    let rules = rules.build()?;
    Ok(path.starts_with(rules.path())
        && rules.matched_path_or_any_parents(&path, false).is_ignore())
}

pub(crate) fn is_opted_out(path: &Path) -> bool {
    let is_opted_out = || {
        let settings = Project::default().settings(&folder_of(path)?)?;
        let config = settings.config()?;
        let is_ignored = match &settings.source {
            Some((source, _)) => ignored(&config, source, path)?,
            None => false,
        };
        anyhow::Ok(is_ignored || config.formats_nothing())
    };
    is_opted_out().unwrap_or(false)
}

pub(crate) fn keeps_code(path: &Path, before: &str, after: &str) -> Result<bool> {
    let config = Project::default().settings(&folder_of(path)?)?.config()?;
    Ok(rasp_rustfmt::keeps_code(before, after, &config))
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let settings = Project::default().settings(&folder_of(path)?)?;
    let config = settings.config()?;
    note(&settings, &config);
    if let Some((source, _)) = &settings.source
        && ignored(&config, source, path)?
    {
        return crate::fmt::LeftAlone::because(crate::skipped::RUSTFMT_IGNORE);
    }
    let formatted = rasp_rustfmt::format(text, &config).map_err(anyhow::Error::msg)?;
    let unmarked = text.strip_prefix('\u{feff}').unwrap_or(text);
    let is_tidy = config.keeps_line_endings()
        && (unmarked == formatted
            || unmarked.contains('\r')
                && unmarked.replace("\r\n", "\n") == formatted.replace("\r\n", "\n"));
    Ok(if is_tidy { text.to_owned() } else { formatted })
}

#[cfg(test)]
mod tests {
    use super::identity;

    #[test]
    fn only_a_changed_value_in_a_manifest_formats_the_files_again() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        let files = [dir.path().join("lib.rs")];
        let with = |text: &str| {
            std::fs::write(&manifest, text).unwrap();
            identity(&files).unwrap().0
        };
        let untidy = with("[package]\nname=\"a\"\nedition   =   \"2021\"\n");
        assert_eq!(
            with("[package]\nname = \"a\"\nedition = \"2021\"\n"),
            untidy
        );
        assert_ne!(
            with("[package]\nname = \"a\"\nedition = \"2024\"\n"),
            untidy
        );
    }
}
