use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use ignore::gitignore::GitignoreBuilder;
use rasp_rustfmt::{Channel, Config, SkippedModules, skipped_modules};

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> Vec<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .collect()
}

fn note_nightly_options(config: &Config) {
    let mut names = config.nightly_only();
    let Some(last) = names.pop() else {
        return;
    };
    let names = if names.is_empty() {
        last.to_owned()
    } else {
        format!("{} and {last}", names.join(", "))
    };
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!(
            "only nightly rustfmt reads {names} from rustfmt.toml, so Rust files were formatted without; name a nightly toolchain in rust-toolchain.toml to apply them"
        ));
}

type Memo<K, V> = RefCell<HashMap<K, V>>;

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

#[derive(Clone, Debug)]
struct Settings {
    source: Option<(PathBuf, String)>,
    edition: Option<String>,
    channel: Channel,
}

impl Settings {
    fn config(&self) -> Result<Config> {
        let (text, place) = match &self.source {
            Some((path, text)) => (text.as_str(), path.display().to_string()),
            None => ("", "the edition in Cargo.toml".to_owned()),
        };
        Config::from_toml(text, self.edition.as_deref(), self.channel)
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
    fn load() -> Self {
        let mut found = Self::default();
        let home = std::env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".rustup")));
        let files = home
            .map(|home| home.join("settings.toml"))
            .into_iter()
            .chain(cfg!(unix).then(|| PathBuf::from("/etc/rustup/settings.toml")));
        for (index, file) in files.enumerate() {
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
    toml::from_str(&crate::engine::read_text(path).ok()?).ok()
}

fn channel_of(toolchain: &str) -> Channel {
    if toolchain.starts_with("nightly") {
        Channel::Nightly
    } else {
        Channel::Stable
    }
}

enum Pinned {
    Channel(Channel),
    Default,
}

fn pinned(file: &Path) -> Option<Pinned> {
    let text = crate::engine::read_text(file).ok()?;
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return Some(Pinned::Channel(channel_of(text.trim())));
    };
    let toolchain = table.get("toolchain")?;
    Some(match (toolchain.get("channel"), toolchain.get("path")) {
        (Some(channel), _) => Pinned::Channel(channel_of(channel.as_str().unwrap_or_default())),
        (None, Some(_)) => Pinned::Channel(Channel::Stable),
        (None, None) => Pinned::Default,
    })
}

type Nearest = Result<Option<PathBuf>, String>;

#[derive(Default)]
struct Project {
    nearest: Memo<(PathBuf, &'static str), Nearest>,
    tables: Memo<PathBuf, Option<Rc<toml::Table>>>,
    texts: Memo<PathBuf, Result<String, String>>,
    editions: Memo<PathBuf, Option<String>>,
    channels: Memo<PathBuf, Channel>,
    folders: Memo<PathBuf, Rc<Folder>>,
    left_out: Memo<PathBuf, bool>,
    rustup: OnceCell<Rustup>,
}

impl Project {
    fn nearest(&self, dir: &Path, names: &'static [&'static str]) -> Nearest {
        let mut passed = Vec::new();
        let mut found = Ok(None);
        for dir in dir.ancestors() {
            let key = (
                dir.to_path_buf(),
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

    fn table(&self, path: &Path) -> Option<Rc<toml::Table>> {
        once(&self.tables, &path.to_path_buf(), || {
            table(path).map(Rc::new)
        })
    }

    fn edition(&self, dir: &Path) -> Option<String> {
        let member = self.nearest(dir, MANIFEST).ok()??;
        once(&self.editions, &member, || self.edition_in(&member))
    }

    fn edition_in(&self, member: &Path) -> Option<String> {
        let table = self.table(member)?;
        let shared = |table: &toml::Table| {
            let package = table.get("workspace")?.get("package")?;
            Some(package.get("edition")?.as_str()?.to_owned())
        };
        let Some(package) = table.get("package").or_else(|| table.get("project")) else {
            return shared(&table);
        };
        match package.get("edition") {
            None => return Some("2015".to_owned()),
            Some(toml::Value::String(edition)) => return Some(edition.clone()),
            Some(_) => {}
        }
        if table.contains_key("workspace") {
            return shared(&table);
        }
        if let Some(root) = package.get("workspace").and_then(toml::Value::as_str) {
            return shared(&*self.table(&member.with_file_name(root).join("Cargo.toml"))?);
        }
        member
            .ancestors()
            .skip(2)
            .filter_map(|dir| self.table(&dir.join("Cargo.toml")))
            .find(|table| table.contains_key("workspace"))
            .and_then(|table| shared(&table))
    }

    fn channel(&self, dir: &Path) -> Channel {
        if let Some(name) = std::env::var_os("RUSTUP_TOOLCHAIN") {
            return channel_of(&name.to_string_lossy());
        }
        once(&self.channels, &dir.to_path_buf(), || {
            let rustup = self.rustup.get_or_init(Rustup::load);
            for dir in dir.ancestors() {
                if let Some(name) = rustup.overrides.get(dir) {
                    return channel_of(name);
                }
                let Ok(Some(file)) = file_in(dir, TOOLCHAIN) else {
                    continue;
                };
                match pinned(&file) {
                    Some(Pinned::Channel(channel)) => return channel,
                    Some(Pinned::Default) => break,
                    None => {}
                }
            }
            channel_of(rustup.default.as_deref().unwrap_or_default())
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
        let path = dunce::canonicalize(&path).unwrap_or(path);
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
            edition: self.edition(dir),
            channel: self.channel(&resolved),
        })
    }

    fn folder(&self, dir: &Path) -> Rc<Folder> {
        once(&self.folders, &dir.to_path_buf(), || {
            Rc::new(Folder::read(dir))
        })
    }

    fn leaves_out(&self, file: &Path) -> bool {
        let is_folder_module = file.file_name().is_some_and(|name| name == "mod.rs");
        let mut dirs = file
            .ancestors()
            .skip(1 + usize::from(is_folder_module))
            .take(1 + MAX_INLINE_MODULES);
        let Some(dir) = dirs.clone().next() else {
            return false;
        };
        dirs.any(|dir| self.folder(dir).skipped.contains(file)) || self.leaves_out_folder(dir)
    }

    fn leaves_out_folder(&self, dir: &Path) -> bool {
        for dir in dir.ancestors() {
            let folder = self.folder(dir);
            if let Some(module) = &folder.module {
                return folder.is_skipped
                    || once(&self.left_out, module, || self.leaves_out(module));
            }
            if folder.has_root {
                return false;
            }
        }
        false
    }
}

const MAX_INLINE_MODULES: usize = 3;

#[derive(Default)]
struct Folder {
    module: Option<PathBuf>,
    is_skipped: bool,
    has_root: bool,
    skipped: BTreeSet<PathBuf>,
}

impl Folder {
    fn read(dir: &Path) -> Self {
        let mut folder = Self::default();
        let modules = [dir.with_added_extension("rs"), dir.join("mod.rs")];
        for file in modules {
            if let Some(found) = folder.add(dir, &file) {
                folder.is_skipped |= found.whole_file;
                folder.module = Some(file);
            }
        }
        for name in ["lib.rs", "main.rs"] {
            folder.has_root |= folder.add(dir, &dir.join(name)).is_some();
        }
        if dir.join("Cargo.toml").is_file() {
            folder.has_root = true;
        }
        if folder.module.is_none() && !folder.has_root && holds_roots(dir) {
            folder.has_root = true;
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let file = entry.path();
                if is_rust(&file) {
                    drop(folder.add(dir, &file));
                }
            }
        }
        folder
    }

    fn add(&mut self, dir: &Path, file: &Path) -> Option<SkippedModules> {
        let text = crate::engine::read_text(file).ok()?;
        let found = skipped_modules(&text);
        for module in &found.by_name {
            let module = dir.join(module);
            _ = self.skipped.insert(module.with_added_extension("rs"));
            _ = self.skipped.insert(module.join("mod.rs"));
        }
        let beside = file.parent().unwrap_or(dir);
        self.skipped.extend(
            found
                .by_path
                .iter()
                .map(|module| normal(&beside.join(module))),
        );
        Some(found)
    }
}

fn holds_roots(dir: &Path) -> bool {
    dir.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| matches!(name, "tests" | "benches" | "examples" | "bin"))
}

fn normal(path: &Path) -> PathBuf {
    let mut parts = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = parts.pop(),
            part => parts.push(part),
        }
    }
    parts
}

fn file_in(dir: &Path, names: &[&str]) -> Nearest {
    for name in names {
        let path = dir.join(name);
        match std::fs::metadata(&path) {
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

pub(crate) fn identity(files: &[PathBuf]) -> Option<String> {
    let project = Project::default();
    let folders: BTreeSet<PathBuf> = files
        .iter()
        .map(|file| folder_of(file))
        .collect::<Result<_>>()
        .ok()?;
    let mut groups: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for folder in folders {
        let settings = match project.settings(&folder) {
            Ok(settings) => {
                if let Ok(config) = settings.config() {
                    note_nightly_options(&config);
                }
                format!("{settings:?}")
            }
            Err(error) => format!("{error:#}"),
        };
        groups.entry(settings).or_default().push(folder);
    }
    Some(match groups.len() {
        1 => format!("{:?}", groups.keys()),
        _ => format!("{groups:?}"),
    })
}

fn is_rust(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "rs")
}

pub(crate) fn leaves_out(path: &Path) -> bool {
    std::path::absolute(path).is_ok_and(|path| Project::default().leaves_out(&path))
}

pub(crate) fn in_scope(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let project = Project::default();
    files
        .into_iter()
        .filter(|file| {
            !is_rust(file) || !std::path::absolute(file).is_ok_and(|file| project.leaves_out(&file))
        })
        .collect()
}

fn ignored(config: &Config, source: &Path, path: &Path) -> Result<bool> {
    if config.ignored().is_empty() {
        return Ok(false);
    }
    let resolve = |path: &Path| dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut rules = GitignoreBuilder::new(resolve(source.parent().unwrap_or(source)));
    for rule in config.ignored() {
        _ = rules.add_line(None, &rule.to_string_lossy())?;
    }
    let path = resolve(path);
    let rules = rules.build()?;
    Ok(path.starts_with(rules.path())
        && rules.matched_path_or_any_parents(&path, false).is_ignore())
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let settings = Project::default().settings(&folder_of(path)?)?;
    let config = settings.config()?;
    if let Some((source, _)) = &settings.source
        && ignored(&config, source, path)?
    {
        return Ok(text.to_owned());
    }
    note_nightly_options(&config);
    rasp_rustfmt::format(text, &config).map_err(anyhow::Error::msg)
}
