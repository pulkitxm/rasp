use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use crate::engine::Problem;
use crate::style::{visible, visible_lines};

const MIB: u64 = 1024 * 1024;
pub(crate) const MAX_MIB: u64 = 10;
const OVER_THE_LIMIT: &str = "is over the 10 MiB limit";
pub(crate) const MAX_BYTES: u64 = MAX_MIB * MIB;

static ANY: AtomicBool = AtomicBool::new(false);
static WAITS: AtomicBool = AtomicBool::new(false);

pub(crate) fn unchecked(path: &Path, reason: &dyn std::fmt::Display) {
    _ = enter(&UNCHECKED, path, reason);
}

pub(crate) fn leaves_out_video(path: &Path) -> bool {
    let is_video = rasp_write::read(path).is_ok_and(|bytes| crate::engine::is_video(&bytes));
    if is_video {
        _ = leave_out(path, "binary");
    }
    is_video
}

pub(crate) fn text(path: &Path) -> Option<String> {
    or_named(path, crate::engine::read_text(path))
}

pub(crate) fn text_in_any_encoding(path: &Path) -> Option<String> {
    let bytes = or_named(path, rasp_write::read(path))?;
    let text = crate::engine::utf16(&bytes);
    Some(text.unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned()))
}

fn or_named<T>(path: &Path, read: std::io::Result<T>) -> Option<T> {
    named(path, read).ok()
}

pub(crate) fn named<T>(path: &Path, read: std::io::Result<T>) -> std::io::Result<T> {
    read.inspect_err(|error| match error.kind() {
        std::io::ErrorKind::InvalidData => unchecked(path, &"it is not UTF-8 text"),
        std::io::ErrorKind::NotFound if path.is_symlink() => unread(path, error),
        _ if rasp_write::is_absent(error) || path.is_dir() => {}
        _ => unread(path, error),
    })
}

pub(crate) fn parsed<T, E: std::fmt::Display>(
    path: &Path,
    text: &str,
    value: Result<T, E>,
) -> Option<T> {
    value
        .map_err(|error| {
            if !text.trim().is_empty() {
                unchecked(path, &format!("it does not parse: {error}"));
            }
        })
        .ok()
}

pub(crate) fn any() -> bool {
    ANY.load(Ordering::Relaxed)
}

type Ledger = Mutex<BTreeMap<PathBuf, String>>;

static REPORTED: Ledger = Mutex::new(BTreeMap::new());
static LEFT_OUT: Ledger = Mutex::new(BTreeMap::new());
static WALK: Ledger = Mutex::new(BTreeMap::new());
static UNREAD: Ledger = Mutex::new(BTreeMap::new());
static NEEDED: Ledger = Mutex::new(BTreeMap::new());
static UNCHECKED: Ledger = Mutex::new(BTreeMap::new());
static UNSAVED: Ledger = Mutex::new(BTreeMap::new());
static ASKED: Ledger = Mutex::new(BTreeMap::new());
type Excluded = BTreeMap<PathBuf, (PathBuf, globset::GlobSet)>;

static EXCLUDED: Mutex<Excluded> = Mutex::new(BTreeMap::new());
static RULES: Mutex<FxHashMap<OsString, Option<Rules>>> =
    Mutex::new(FxHashMap::with_hasher(FxBuildHasher));
static ONLY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
static UNSURE: Mutex<BTreeSet<(Lists, PathBuf)>> = Mutex::new(BTreeSet::new());

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct Skipped {
    pub(crate) path: String,
    pub(crate) reason: String,
    #[serde(skip)]
    pub(crate) said: bool,
    #[serde(skip)]
    pub(crate) was_named: bool,
    #[serde(
        default,
        rename = "byDesign",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub(crate) by_design: bool,
}

pub(crate) const POINTER: &str = "Git LFS pointer";

pub(crate) const REMOVED: &str = "removed while rasp was running";

pub(crate) const LEFT_OUT_BY_TYPOS: &str = "left out by typos' file policy";

pub(crate) const TURNED_OFF: &str = "turned off in the config";
pub(crate) const IGNORE_UNKNOWN: &str = "RASP_IGNORE_UNKNOWN";

pub(crate) const OWNED: &str = "belongs to ";
pub(crate) const STAGED: &str = "it is staged ";
pub(crate) const SPOTLESS_EXCLUDES: &str = "is under the Spotless `targetExclude` of ";
pub(crate) const SPOTLESS_LACKS: &str = "is outside the Spotless `target` of ";

pub(crate) const NOT_PARSED: &str = "could not be parsed";
pub(crate) const NOT_READ_WITH_CERTAINTY: &str = "could not be read with certainty";
pub(crate) const PARTLY_PARSED: &str = "holds code that does not parse";
pub(crate) const POSTCSS_ONLY: &str = "holds PostCSS that does not parse as CSS";
pub(crate) const UNSAFE: &str = "is not safe to format: ";
pub(crate) const UNREADABLE: &str = "cannot read it: ";

pub(crate) const NO_PRAGMA: &str = "has no `@format` comment, which `requirePragma` asks for";
pub(crate) const XML: &str = "holds XML, not TypeScript";
pub(crate) const MACHINE_DESCRIPTION: &str = "is a GCC machine description, not Markdown";
pub(crate) const SHADER: &str = "is a shader, not a shell script";
pub(crate) const OTHER_LANGUAGE: &str =
    "is not a shell script, because its first line runs another program";
pub(crate) const DOCKERFILE: &str = "is a Dockerfile, which rasp does not format";
pub(crate) const EXCLUDED_BY_YAML: &str = "is left out by `exclude` under [lint.yaml] in rasp.toml";
pub(crate) const YAML_TEMPLATE: &str = "template, not plain YAML";
pub(crate) const EXCLUDED_BY_FMT: &str = "is left out by `exclude` under [fmt] in rasp.toml";
pub(crate) const OFF_BY_FMT: &str = "is left out by `off` under [fmt] in rasp.toml";
pub(crate) const TOO_LARGE_FOR_FMT: &str = "is left out by `max_size` in rasp.toml";
pub(crate) const RUSTFMT_IGNORE: &str = "is listed under `ignore` in the rustfmt config";
const RASPIGNORE: &str = "is listed in .raspignore";
const RUFF_SETTINGS: &str = "is left out by the settings of ruff";

const FOREIGN: &str = " does not format ";

pub(crate) const IGNORED: &str = "is listed in an ignore file";
pub(crate) const IGNORED_BY_SWIFT_FORMAT: &str = "is listed in .swift-format-ignore";
pub(crate) const LEFT_OUT_BY_SWIFTLINT: &str = "left out by .swiftlint.yml";

pub(crate) fn turned_off_by(table: &str) -> String {
    format!("is left out by `enabled = false` under {table} in rasp.toml")
}

pub(crate) fn foreign_to(config: &str) -> String {
    let config = if crate::config::FILE_NAMES.contains(&config) {
        "`style = \"biome\"`"
    } else {
        config
    };
    format!("is left out because {config}{FOREIGN}it")
}

pub(crate) fn is_left_out_by_a_table(file: &Skipped) -> bool {
    file.by_design && file.reason.ends_with("in rasp.toml")
}

pub(crate) fn is_left_out_by_project(file: &Skipped) -> bool {
    [RUSTFMT_IGNORE, IGNORED_BY_SWIFT_FORMAT].contains(&file.reason.as_str())
}

const BY_DESIGN: [&str; 24] = [
    "lock file",
    "minified",
    "generated",
    "encrypted",
    "binary",
    REMOVED,
    LEFT_OUT_BY_TYPOS,
    TURNED_OFF,
    NO_PRAGMA,
    XML,
    MACHINE_DESCRIPTION,
    SHADER,
    OTHER_LANGUAGE,
    DOCKERFILE,
    RUSTFMT_IGNORE,
    RASPIGNORE,
    RUFF_SETTINGS,
    NO_LINTER,
    EXCLUDED_FILE,
    EXCLUDED_FOLDER,
    EXCLUDED_PYTHON,
    IGNORED,
    IGNORED_BY_SWIFT_FORMAT,
    LEFT_OUT_BY_SWIFTLINT,
];

impl Skipped {
    pub(crate) fn new(path: &str, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        let by_design = BY_DESIGN.contains(&reason.as_str());
        Self {
            path: path.to_owned(),
            reason,
            said: false,
            was_named: false,
            by_design,
        }
    }

    pub(crate) fn passes_a_check(&self) -> bool {
        [OWNED, STAGED, SPOTLESS_EXCLUDES, SPOTLESS_LACKS]
            .iter()
            .any(|start| self.reason.starts_with(start))
    }

    pub(crate) fn is_unparsed(&self) -> bool {
        let unread = self.reason.strip_prefix(UNSAFE).and_then(|reason| {
            let (_, rest) = reason.split_once(' ')?;
            rest.strip_prefix(UNREADABLE)
        });
        unread.is_some()
            || [NOT_PARSED, NOT_READ_WITH_CERTAINTY, PARTLY_PARSED]
                .iter()
                .any(|start| self.reason.starts_with(start))
    }

    pub(crate) fn by_design(path: &str, reason: impl Into<String>) -> Self {
        Self {
            by_design: true,
            ..Self::new(path, reason)
        }
    }
}

fn enter(ledger: &Ledger, path: &Path, reason: &dyn std::fmt::Display) -> bool {
    ANY.store(true, Ordering::Relaxed);
    let mut entries = ledger.lock().unwrap_or_else(PoisonError::into_inner);
    let known = entries.len();
    _ = entries
        .entry(path.to_path_buf())
        .or_insert_with(|| reason.to_string());
    entries.len() > known
}

fn entries(ledger: &Ledger) -> Vec<(PathBuf, String)> {
    ledger
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(path, reason)| (path.clone(), reason.clone()))
        .collect()
}

pub(crate) fn reported(root: &Path) -> Vec<Skipped> {
    let named = |path: &Path| crate::engine::relative(root, path);
    let said = entries(&REPORTED)
        .into_iter()
        .map(|(path, reason)| Skipped {
            said: true,
            ..Skipped::new(&named(&path), reason)
        });
    let left_out = entries(&LEFT_OUT)
        .into_iter()
        .map(|(path, reason)| Skipped {
            said: true,
            ..Skipped::by_design(&named(&path), reason)
        });
    let asked = entries(&ASKED).into_iter().map(|(path, reason)| Skipped {
        was_named: true,
        ..Skipped::new(&named(&path), reason)
    });
    said.chain(left_out).chain(asked).collect()
}

pub(crate) fn leave_out(path: &Path, reason: &str) -> bool {
    enter(&LEFT_OUT, path, &reason)
}

pub(crate) const NO_LINTER: &str = "has no linter in rasp";
pub(crate) const EXCLUDED_FILE: &str = "is left out by `files.exclude`";
pub(crate) const EXCLUDED_FOLDER: &str = "is a folder left out by `files.exclude`";
pub(crate) const EXCLUDED_PYTHON: &str =
    "is a folder whose Python files are left out by `files.exclude`";

pub(crate) const NOT_BY_BIOME: &str = "is not checked by the biome/ rules";

pub(crate) fn of_linted(skipped: &[Skipped]) -> usize {
    let is_left = |file: &&Skipped| !file.was_named && !file.reason.starts_with(NOT_BY_BIOME);
    skipped.iter().filter(is_left).count()
}

pub(crate) fn asked(path: &Path, reason: &str) {
    _ = enter(&ASKED, path, &reason);
}

pub(crate) fn start_afresh() {
    crate::left_out::start_afresh();
    crate::tools::project_formatter::forget_builds();
    RULES.lock().unwrap_or_else(PoisonError::into_inner).clear();
    for ledger in [
        &REPORTED, &LEFT_OUT, &WALK, &UNREAD, &NEEDED, &UNCHECKED, &UNSAVED, &ASKED,
    ] {
        ledger
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = None;
    unsure().clear();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Lists {
    Everything,
    Sql,
}

impl Lists {
    fn of(name: &str) -> Option<Self> {
        match name {
            ".gitignore" | ".ignore" | ".raspignore" => Some(Self::Everything),
            ".sqruffignore" | ".sqlfluffignore" => Some(Self::Sql),
            _ => None,
        }
    }

    fn may_hold(self, path: &Path) -> bool {
        let is_sql = |end: &std::ffi::OsStr| end.eq_ignore_ascii_case("sql");
        self == Self::Everything || path.extension().is_some_and(is_sql)
    }
}

fn unsure() -> MutexGuard<'static, BTreeSet<(Lists, PathBuf)>> {
    UNSURE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn listed_by(path: &Path) -> Option<(Lists, PathBuf)> {
    let name = path.file_name()?.to_str()?;
    if let Some(lists) = Lists::of(name) {
        let folder = path.parent()?;
        let folder = if folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            folder
        };
        let folder = folder
            .canonicalize()
            .unwrap_or_else(|_| folder.to_path_buf());
        return Some((lists, folder));
    }
    let is_named =
        |variable: &&str| std::env::var_os(variable).is_some_and(|named| named == path.as_os_str());
    let is_everywhere = name == ".gitconfig"
        || ["GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"]
            .iter()
            .any(is_named)
        || ["info/exclude", "git/config", "etc/gitconfig"]
            .iter()
            .any(|end| path.ends_with(end))
        || rasp_grep::ignore::gitignore::gitconfig_excludes_path().is_some_and(|list| list == path);
    is_everywhere.then(|| (Lists::Everything, PathBuf::new()))
}

pub(crate) fn may_be_listed(path: &Path) -> bool {
    if !any() || unsure().is_empty() {
        return false;
    }
    let whole = path.canonicalize();
    let whole = whole.as_deref().unwrap_or(path);
    unsure()
        .iter()
        .any(|(lists, folder)| lists.may_hold(path) && whole.starts_with(folder))
}

fn why(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        "permission denied".to_owned()
    } else {
        error.to_string()
    }
}

pub(crate) fn unread(path: &Path, error: &std::io::Error) {
    note_list(path);
    _ = enter(&UNREAD, path, &why(error));
}

fn note_list(path: &Path) {
    if let Some(folder) = listed_by(path) {
        _ = unsure().insert(folder);
    }
}

pub(crate) fn unread_config(path: &Path, error: &std::io::Error) {
    needed(path, &why(error));
}

pub(crate) fn needed(path: &Path, reason: &str) {
    note_list(path);
    _ = enter(&NEEDED, path, &reason);
    _ = enter(&UNREAD, path, &reason);
}

#[cfg(feature = "sql")]
pub(crate) fn take_needed() -> BTreeMap<PathBuf, String> {
    std::mem::take(&mut *NEEDED.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn is_needed(path: &Path) -> bool {
    is_in(&NEEDED, path)
}

pub(crate) fn needed_above(folder: &Path, decides: impl Fn(&str) -> bool) -> Option<PathBuf> {
    if !any() {
        return None;
    }
    let is_above = |path: &&PathBuf| {
        let name = path.file_name().and_then(|name| name.to_str());
        name.is_some_and(&decides) && path.parent().is_some_and(|above| folder.starts_with(above))
    };
    let needed = NEEDED.lock().unwrap_or_else(PoisonError::into_inner);
    needed.keys().find(is_above).cloned()
}

pub(crate) fn unsaved(path: &Path, error: &std::io::Error) {
    _ = enter(&UNSAVED, path, error);
}

pub(crate) fn is_unsaved(path: &Path) -> bool {
    is_in(&UNSAVED, path)
}

pub(crate) type Noted = [Vec<(serde_json::Value, String)>; 6];

const NOTED: [&Ledger; 6] = [&REPORTED, &LEFT_OUT, &UNREAD, &UNCHECKED, &UNSAVED, &ASKED];

pub(crate) fn noted() -> Noted {
    NOTED.map(|ledger| {
        entries(ledger)
            .into_iter()
            .map(|(path, reason)| (rasp_crash::exact::to_json(&path), reason))
            .collect()
    })
}

pub(crate) fn note_again(noted: Noted) {
    for (ledger, noted) in NOTED.into_iter().zip(noted) {
        for (path, reason) in noted {
            if let Some(path) = rasp_crash::exact::from_json(&path) {
                _ = enter(ledger, &path, &reason);
            }
        }
    }
}

pub(crate) fn is_closed(path: &Path, error: &std::io::Error) -> bool {
    let closed = error.kind() == std::io::ErrorKind::PermissionDenied;
    if closed {
        unread(path, error);
    }
    closed
}

pub(crate) fn take_unread() -> Vec<(PathBuf, String)> {
    std::mem::take(&mut *UNREAD.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .filter(|(path, _)| is_wanted(path))
        .collect()
}

pub(crate) fn unread_so_far() -> Vec<String> {
    let unread = entries(&UNREAD).into_iter();
    let mut found = unread_messages(unread.filter(|(path, _)| is_wanted(path)));
    found.extend(unchecked_so_far());
    found
}

pub(crate) fn all_unread() -> Vec<(PathBuf, String)> {
    let mut found = entries(&UNREAD);
    found.extend(entries(&UNCHECKED));
    found.retain(|(path, _)| is_wanted(path));
    found
}

fn unchecked_so_far() -> Vec<String> {
    let unchecked = entries(&UNCHECKED)
        .into_iter()
        .filter(|(path, _)| is_wanted(path) && !is_in(&UNREAD, path));
    gathered(unchecked, "check", &|path, reason| {
        format!("cannot check {}: {reason}", shown(path))
    })
}

pub(crate) fn exclude(folder: &Path, base: &Path, globs: globset::GlobSet) {
    let real = |dir: &Path| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    drop(
        EXCLUDED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(real(folder), (real(base), globs)),
    );
}

pub(crate) fn limit_to(files: &HashSet<PathBuf>) {
    *ONLY.lock().unwrap_or_else(PoisonError::into_inner) = Some(files.clone());
}

fn is_wanted(path: &Path) -> bool {
    if !path.is_dir() || is_needed(path) {
        return true;
    }
    let selected = ONLY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_none_or(|only| {
            only.iter()
                .any(|picked| picked.starts_with(path) || path.starts_with(picked))
        });
    selected && !is_excluded(path)
}

pub(crate) fn passed_over_by_ruff(path: &Path) -> &'static str {
    if is_in_raspignore(path) {
        RASPIGNORE
    } else if is_excluded(path) {
        EXCLUDED_FILE
    } else {
        RUFF_SETTINGS
    }
}

pub(crate) fn is_excluded(path: &Path) -> bool {
    is_excluded_by_config(path) || is_in_raspignore(path)
}

pub(crate) fn is_excluded_by_config(path: &Path) -> bool {
    let configs = EXCLUDED.lock().unwrap_or_else(PoisonError::into_inner);
    if configs.values().all(|(_, globs)| globs.is_empty()) {
        return false;
    }
    let nearest = path.ancestors().find_map(|folder| configs.get(folder));
    let is_excluded = nearest
        .or_else(|| {
            configs
                .iter()
                .filter(|(folder, _)| crate::engine::below(folder, path).is_some())
                .max_by_key(|(folder, _)| folder.components().count())
                .map(|(_, config)| config)
        })
        .is_some_and(|(root, globs)| {
            let rel = crate::engine::relative(root, path);
            let above = path.parent();
            let above = above.filter(|dir| crate::engine::below(root, dir).is_some());
            globs.is_match(&rel)
                || above.is_some_and(|dir| {
                    crate::config::covers_folder(globs, &crate::engine::relative(root, dir))
                })
                || (path.is_dir() && crate::config::covers_folder(globs, &rel))
        });
    drop(configs);
    is_excluded
}

type Rules = Arc<rasp_grep::ignore::gitignore::Gitignore>;

struct Folder {
    is_ignored: bool,
    rules: Vec<Rules>,
}

pub(crate) struct Ignored<'a> {
    starts: &'a FxHashSet<&'a Path>,
    folders: FxHashMap<OsString, Rc<Folder>>,
    last: Option<(PathBuf, Rc<Folder>)>,
    excluded: BTreeSet<&'a Path>,
}

impl<'a> Ignored<'a> {
    pub(crate) fn below(starts: &'a FxHashSet<&'a Path>) -> Self {
        Self {
            starts,
            folders: FxHashMap::default(),
            last: None,
            excluded: BTreeSet::new(),
        }
    }

    pub(crate) fn leaves_out(&mut self, file: &Path) -> bool {
        let folder = file.parent().map(|folder| self.folder_of_a_file(folder));
        let ignored =
            folder.is_some_and(|above| above.is_ignored || is_ignored(&above.rules, file, false));
        let excluded = !ignored && is_excluded_by_config(file);
        if !(ignored || excluded) || self.starts.contains(file) {
            return false;
        }
        if excluded {
            let above = self.starts.iter().filter(|start| file.starts_with(start));
            self.excluded.extend(above);
        }
        true
    }

    pub(crate) fn tell(&self) {
        for folder in &self.excluded {
            if is_excluded_by_config(folder) {
                asked(folder, EXCLUDED_FOLDER);
            }
        }
    }

    fn folder_of_a_file(&mut self, path: &Path) -> Rc<Folder> {
        if let Some((last, folder)) = &self.last
            && last.as_os_str() == path.as_os_str()
        {
            return Rc::clone(folder);
        }
        let folder = self.folder(path);
        self.last = Some((path.to_path_buf(), Rc::clone(&folder)));
        folder
    }

    fn folder(&mut self, path: &Path) -> Rc<Folder> {
        if let Some(known) = self.folders.get(path.as_os_str()) {
            return Rc::clone(known);
        }
        let above = path.parent().map(|above| self.folder(above));
        let own = rules_of(path);
        let folder = match above {
            Some(above) => {
                let is_start = self.starts.contains(path);
                let is_ignored =
                    !is_start && (above.is_ignored || is_ignored(&above.rules, path, true));
                if own.is_none() && is_ignored == above.is_ignored {
                    above
                } else {
                    let rules = own.into_iter().chain(above.rules.iter().cloned()).collect();
                    Rc::new(Folder { is_ignored, rules })
                }
            }
            None => Rc::new(Folder {
                is_ignored: false,
                rules: own.into_iter().collect(),
            }),
        };
        drop(self.folders.insert(path.into(), Rc::clone(&folder)));
        folder
    }
}

fn is_ignored(rules: &[Rules], path: &Path, is_dir: bool) -> bool {
    rules
        .iter()
        .find_map(|rules| {
            let matched = rules.matched(path, is_dir);
            (!matched.is_none()).then(|| matched.is_ignore())
        })
        .unwrap_or(false)
}

fn rules_of(dir: &Path) -> Option<Rules> {
    let mut known = RULES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(rules) = known.get(dir.as_os_str()) {
        return rules.clone();
    }
    let file = dir.join(".raspignore");
    let rules = file
        .is_file()
        .then(|| Arc::new(rasp_grep::ignore::gitignore::Gitignore::new(file).0));
    drop(known.insert(dir.into(), rules.clone()));
    rules
}

fn is_in_raspignore(path: &Path) -> bool {
    let is_dir = path.is_dir();
    path.ancestors()
        .skip(1)
        .filter_map(rules_of)
        .map(|rules| {
            let matched = rules.matched_path_or_any_parents(path, is_dir);
            (!matched.is_none()).then(|| matched.is_ignore())
        })
        .find_map(std::convert::identity)
        .unwrap_or(false)
}

fn unread_messages(unread: impl IntoIterator<Item = (PathBuf, String)>) -> Vec<String> {
    gathered(unread, "read", &unread_message)
}

fn gathered(
    entries: impl IntoIterator<Item = (PathBuf, String)>,
    act: &str,
    message: &dyn Fn(&Path, &str) -> String,
) -> Vec<String> {
    let is_for_space = |(_, reason): &(PathBuf, String)| rasp_write::is_lack_of_space(reason);
    let (large, others): (Vec<_>, Vec<_>) = entries.into_iter().partition(is_for_space);
    let mut messages: Vec<String> = others
        .iter()
        .map(|(path, reason)| message(path, reason))
        .collect();
    if let Some((path, reason)) = large.first() {
        drop(rasp_write::take_lack_of_space());
        let more = match large.len() - 1 {
            0 => String::new(),
            more => format!(" and {}", crate::style::plural(more, "other file")),
        };
        messages.push(format!("cannot {act} {}{more}: {reason}", shown(path)));
    }
    messages
}

pub(crate) fn unread_message(path: &Path, reason: &str) -> String {
    format!(
        "cannot read {}: {reason}; {}",
        shown(path),
        advice(path, reason)
    )
}

pub(crate) const NAME_NOT_UTF8: &str = "a path that is not valid UTF-8";

pub(crate) fn advice(path: &Path, reason: &str) -> &'static str {
    if reason.ends_with(NAME_NOT_UTF8) {
        "rename it, or exclude it"
    } else if path.is_dir() {
        "make the folder readable, or add it to .gitignore"
    } else {
        "make it readable, or exclude it"
    }
}

pub(crate) const WAITS_FILE: &str = "RASP_WAITS_FILE";

impl Skipped {
    pub(crate) fn waits(&self) -> bool {
        self.reason.starts_with("waiting for ")
    }
}

#[cfg(unix)]
pub(crate) fn has_told_that_it_waits() -> bool {
    WAITS.load(Ordering::Relaxed)
}

pub(crate) fn tell_that_it_waits() {
    WAITS.store(true, Ordering::Relaxed);
    if let Some(file) = std::env::var_os(WAITS_FILE) {
        drop(std::fs::write(file, "waits"));
    }
}

pub(crate) fn line(skipped: &[Skipped]) -> String {
    format!("Skipped {}: {}", count(skipped), by_reason(skipped))
}

pub(crate) fn count(skipped: &[Skipped]) -> String {
    let folders = skipped
        .iter()
        .filter(|entry| [EXCLUDED_FOLDER, EXCLUDED_PYTHON].contains(&entry.reason.as_str()))
        .count();
    let files = skipped.len() - folders;
    let said: Vec<String> = [(files, "file"), (folders, "folder")]
        .into_iter()
        .filter(|(number, _)| *number > 0)
        .map(|(number, noun)| crate::style::plural(number, noun))
        .collect();
    said.join(" and ")
}

pub(crate) fn kind(reason: &str) -> &str {
    let reason = reason.strip_prefix("is ").unwrap_or(reason);
    let end = [" (", "; ", ": ", " at line "]
        .iter()
        .filter_map(|sign| reason.find(sign))
        .min();
    end.and_then(|end| reason.get(..end)).unwrap_or(reason)
}

pub(crate) fn by_reason(skipped: &[Skipped]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in skipped {
        let reason = if file.said && !file.by_design {
            "named in a warning"
        } else {
            let reason = match file.reason.as_str() {
                NO_LINTER => "without a linter in rasp",
                EXCLUDED_FOLDER => "left out by `files.exclude`",
                EXCLUDED_PYTHON => "with Python files left out by `files.exclude`",
                whole => whole,
            };
            kind(reason)
        };
        *counts.entry(reason).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(reason, count)| {
            if count > 1
                && let Some(reason) = reason.strip_suffix("it")
                && reason.ends_with(FOREIGN)
            {
                return format!("{count} {reason}them");
            }
            let plural = if count > 1 && reason.ends_with(" file") {
                "s"
            } else {
                ""
            };
            format!("{count} {reason}{plural}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn unread_files(root: &Path, besides: &[Skipped]) -> usize {
    let besides: HashSet<&str> = besides.iter().map(|file| file.path.as_str()).collect();
    let mut paths: Vec<PathBuf> = [&UNREAD, &UNCHECKED]
        .into_iter()
        .flat_map(entries)
        .map(|(path, _)| path)
        .filter(|path| path.is_file())
        .filter(|path| !besides.contains(crate::engine::relative(root, path).as_str()))
        .collect();
    paths.sort();
    paths.dedup();
    paths.len()
}

fn is_in(ledger: &Ledger, path: &Path) -> bool {
    ledger
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(path)
}

pub(crate) fn failures(tool: &str) -> Vec<crate::engine::ToolFailure> {
    let unchecked = unchecked_so_far();
    let unread = unread_messages(take_unread());
    UNCHECKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    let unread = unread
        .into_iter()
        .chain(unchecked)
        .map(|message| (Problem::Unread, message));
    let unsaved = std::mem::take(&mut *UNSAVED.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .map(|(path, reason)| {
            let message = format!("cannot write {}: {reason}", shown(&path));
            (Problem::Unsaved, message)
        });
    unread
        .chain(unsaved)
        .map(|(problem, message)| crate::engine::ToolFailure {
            tool: tool.to_owned(),
            problem,
            message: visible_lines(&message).into_owned(),
        })
        .collect()
}

pub(crate) fn report(path: &Path, reason: &dyn std::fmt::Display) {
    rasp_crash::wait_if_stopped();
    if enter(&REPORTED, path, reason) && crate::crash::first_time("skipped", path) {
        let note = format!("skipped {}: {reason}", shown(path));
        drop(writeln!(
            rasp_write::stderr().lock(),
            "warning: {}",
            visible_lines(&note)
        ));
        crate::lsp::details::unchecked(note, true);
    }
}

const NAMED_TOGETHER: usize = 3;

pub(crate) fn report_together(paths: &[PathBuf], reason: &str) {
    rasp_crash::wait_if_stopped();
    let mut news: Vec<String> = paths
        .iter()
        .filter(|path| enter(&REPORTED, path, &reason) && crate::crash::first_time("skipped", path))
        .map(|path| shown(path))
        .collect();
    news.sort();
    if news.is_empty() {
        return;
    }
    let named = news.iter().take(NAMED_TOGETHER);
    let named: Vec<&str> = named.map(String::as_str).collect();
    let mut named = named.join(", ");
    if news.len() > NAMED_TOGETHER {
        named = format!("{named} and {} more", news.len() - NAMED_TOGETHER);
    }
    let note = format!("skipped {named}: {reason}");
    drop(writeln!(
        rasp_write::stderr().lock(),
        "warning: {}",
        visible_lines(&note)
    ));
    crate::lsp::details::unchecked(note, true);
}

pub(crate) fn or_walk_error<T>(entry: Result<T, ignore::Error>) -> Option<T> {
    entry.map_err(|error| walk_error(&error)).ok()
}

pub(crate) fn walked(walk: &rasp_grep::ignore::WalkBuilder) -> Vec<rasp_grep::ignore::DirEntry> {
    walked_but(walk, |_| false)
}

pub(crate) fn walked_but(
    walk: &rasp_grep::ignore::WalkBuilder,
    may_miss: impl Fn(&Path) -> bool,
) -> Vec<rasp_grep::ignore::DirEntry> {
    walked_with(walk, |error| {
        if !crate::workspaces::failed_at(&error).is_some_and(&may_miss) {
            walk_error(&error);
        }
    })
}

pub(crate) fn walked_with(
    walk: &rasp_grep::ignore::WalkBuilder,
    failed: impl FnMut(ignore::Error),
) -> Vec<rasp_grep::ignore::DirEntry> {
    let (found, errors) = walk.found();
    errors.into_iter().map(of_our_walk).for_each(failed);
    found
}

pub(crate) fn every(
    walk: &rasp_grep::ignore::WalkBuilder,
) -> anyhow::Result<Vec<rasp_grep::ignore::DirEntry>> {
    let (found, errors) = walk.found();
    let refused = errors.into_iter().find(|error| error.refusal().is_some());
    refused.map_or(Ok(found), |error| {
        Err(anyhow::Error::from(of_our_walk(error)).context("cannot list every file"))
    })
}

pub(crate) fn of_our_walk(error: rasp_grep::ignore::Error) -> ignore::Error {
    use rasp_grep::ignore::Error;

    let boxed = |error: Box<Error>| Box::new(of_our_walk(*error));
    match error {
        Error::Partial(errors) => {
            ignore::Error::Partial(errors.into_iter().map(of_our_walk).collect())
        }
        Error::WithLineNumber { line, err } => ignore::Error::WithLineNumber {
            line,
            err: boxed(err),
        },
        Error::WithPath { path, err } => ignore::Error::WithPath {
            path,
            err: boxed(err),
        },
        Error::WithDepth { depth, err } => ignore::Error::WithDepth {
            depth,
            err: boxed(err),
        },
        Error::Loop { ancestor, child } => ignore::Error::Loop { ancestor, child },
        Error::Io(error) => ignore::Error::Io(error),
        Error::Glob { glob, err } => ignore::Error::Glob { glob, err },
        Error::UnrecognizedFileType(name) => ignore::Error::UnrecognizedFileType(name),
        Error::InvalidDefinition => ignore::Error::InvalidDefinition,
    }
}

pub(crate) fn warn(path: &Path, text: &str) {
    if enter(&WALK, path, &text) {
        drop(writeln!(
            rasp_write::stderr().lock(),
            "warning: {}",
            visible_lines(text)
        ));
    }
}

pub(crate) fn walk_error(error: &ignore::Error) {
    ANY.store(true, Ordering::Relaxed);
    match error {
        ignore::Error::WithPath { path, err } => match err.io_error() {
            Some(error) => read_error(path, error),
            None => walk_warning(path, &reason(err)),
        },
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            walk_error(err);
        }
        ignore::Error::Partial(errors) => errors.iter().for_each(walk_error),
        ignore::Error::Loop { child, .. } => walk_warning(child, &"it is a symlink loop"),
        other => {
            rasp_crash::wait_if_stopped();
            crate::crash::say_once(&format!("warning: {}", visible_lines(&other.to_string())));
        }
    }
}

fn walk_warning(path: &Path, reason: &dyn std::fmt::Display) {
    if enter(&WALK, path, reason) && crate::crash::first_time("not walked", path) {
        drop(writeln!(
            rasp_write::stderr().lock(),
            "warning: {}: {}",
            visible(&shown(path)),
            visible_lines(&reason.to_string())
        ));
    }
}

pub(crate) fn was_removed(path: &Path, error: &std::io::Error) -> bool {
    let missing = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
    missing(error) && path.symlink_metadata().is_err_and(|error| missing(&error))
}

pub(crate) fn read_error(path: &Path, error: &std::io::Error) {
    if error.kind() != std::io::ErrorKind::NotFound {
        unread(path, error);
    }
}

pub(crate) fn too_large(path: &Path, len: u64) -> bool {
    let large = len > MAX_BYTES;
    if large {
        report(path, &format!("{} MiB {OVER_THE_LIMIT}", len.div_ceil(MIB)));
    }
    large
}

pub(crate) fn is_over_the_limit(reason: &str) -> bool {
    reason.ends_with(OVER_THE_LIMIT)
}

fn reason(error: &ignore::Error) -> String {
    match error {
        ignore::Error::Io(error) => error.to_string(),
        ignore::Error::WithDepth { err, .. }
        | ignore::Error::WithLineNumber { err, .. }
        | ignore::Error::WithPath { err, .. } => reason(err),
        other => other.to_string(),
    }
}

pub(crate) fn shown(path: &Path) -> String {
    let relative = std::env::current_dir().ok().and_then(|cwd| {
        let canonical = cwd.canonicalize().ok();
        [Some(cwd), canonical]
            .into_iter()
            .flatten()
            .find_map(|base| path.strip_prefix(base).ok().map(Path::to_path_buf))
    });
    let shown = relative
        .as_deref()
        .unwrap_or_else(|| dunce::simplified(path));
    let text = crate::slash::path(shown);
    if text.is_empty() {
        ".".to_owned()
    } else {
        text.trim_start_matches("./").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_error_names_the_innermost_reason() {
        let error = ignore::Error::WithDepth {
            depth: 1,
            err: Box::new(ignore::Error::Io(std::io::Error::from(
                std::io::ErrorKind::PermissionDenied,
            ))),
        };
        assert_eq!(reason(&error), "permission denied");
    }

    fn is_reported(path: &Path) -> bool {
        [&REPORTED, &UNREAD, &WALK]
            .into_iter()
            .any(|ledger| ledger.lock().unwrap().contains_key(path))
    }

    fn walk_that_removes_what_comes_next(dir: &Path, at_once: bool) -> Vec<ignore::Error> {
        let folders = ["one", "two"].map(|name| dir.join(name));
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        let errors = Mutex::new(Vec::new());
        let visit = |entry: Result<ignore::DirEntry, ignore::Error>| match entry {
            Err(error) => errors.lock().unwrap().push(error),
            Ok(entry) if entry.depth() == 1 => folders
                .iter()
                .filter(|folder| *folder != entry.path())
                .for_each(|folder| std::fs::remove_dir(folder).unwrap()),
            Ok(_) => {}
        };
        let mut walk = ignore::WalkBuilder::new(dir);
        _ = walk.threads(1).sort_by_file_name(Ord::cmp);
        if at_once {
            walk.build_parallel().run(|| {
                Box::new(|entry| {
                    visit(entry);
                    ignore::WalkState::Continue
                })
            });
        } else {
            walk.build().for_each(visit);
        }
        errors.into_inner().unwrap()
    }

    #[test]
    fn a_folder_removed_during_a_walk_is_passed_over() {
        for at_once in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let errors = walk_that_removes_what_comes_next(dir.path(), at_once);
            assert_eq!(errors.len(), 1, "{errors:?}");
            errors.iter().for_each(walk_error);
            for folder in ["one", "two"] {
                assert!(!is_reported(&dir.path().join(folder)), "{errors:?}");
            }
        }
    }

    #[test]
    fn what_is_still_there_was_not_removed() {
        let dir = tempfile::tempdir().unwrap();
        let missing = std::io::ErrorKind::NotFound.into();
        let refused = std::io::ErrorKind::PermissionDenied.into();
        assert!(!was_removed(dir.path(), &missing));
        assert!(!was_removed(&dir.path().join("gone"), &refused));
        assert!(was_removed(&dir.path().join("gone"), &missing));
    }

    #[test]
    fn reasons_that_differ_in_their_details_are_of_one_kind() {
        for (reason, kind) in [
            (
                "could not be parsed as ansi SQL at line 3: set the dialect",
                "could not be parsed as ansi SQL",
            ),
            (
                "is not safe to format: formatting it would change what MDX reads",
                "not safe to format",
            ),
            ("is over the limit (11 MiB)", "over the limit"),
            ("contains a NUL byte", "contains a NUL byte"),
        ] {
            assert_eq!(super::kind(reason), kind);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_noted_file_keeps_a_name_that_is_not_utf_8() {
        use std::os::unix::ffi::OsStrExt as _;
        let odd = Path::new(std::ffi::OsStr::from_bytes(b"/noted/\xe9.py"));
        unread(odd, &std::io::ErrorKind::PermissionDenied.into());
        note_again(noted());
        let paths = entries(&UNREAD).into_iter().map(|(path, _)| path);
        let found: Vec<PathBuf> = paths.filter(|path| path.starts_with("/noted")).collect();
        assert_eq!(found, [odd]);
    }

    #[test]
    fn sizes_over_the_limit_are_reported_in_mebibytes() {
        assert!(!too_large(Path::new("small.js"), MAX_BYTES));
        assert!(too_large(Path::new("big.js"), MAX_BYTES + 1));
    }
}
