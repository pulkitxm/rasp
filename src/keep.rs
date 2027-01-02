macro_rules! holds {
    ($text:expr, $needle:expr) => {{
        static NEEDLE: std::sync::LazyLock<memchr::memmem::Finder<'static>> =
            std::sync::LazyLock::new(|| memchr::memmem::Finder::new($needle));
        NEEDLE.find($text.as_ref()).is_some()
    }};
}

mod built;
mod generated;
mod include;
mod listed;
mod literals;
mod marks;
mod own_hash;
mod places;
mod scanner;
mod spans;
#[cfg(test)]
mod work;

use std::borrow::Cow;
use std::cell::{LazyCell, OnceCell};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock, RwLockReadGuard};

use anyhow::{Context, Result, bail};
use regex::Regex;

use crate::config::Tree;
use crate::diagnostic::{Finding, Fix};
use crate::engine::{absolute, relative, split};
use crate::lang::Lang;
pub(crate) use include::{FixConfig, Included};
#[cfg(unix)]
#[cfg(unix)]
pub(crate) use listed::often_ignored_in;
pub(crate) use listed::{Walked, beside, is_notable, looked_into, speaks_of_others, walked};
pub(crate) use literals::{Literals, is_a_word_list};
pub(crate) use places::{Places, yaml_blocks, yaml_values};
pub(crate) use rasp_write::Change;
pub(crate) use spans::{Spans, damaged};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Keep {
    Encrypted,
    Signed,
    Listed,
    Hashed,
    Checksums,
    Pointer,
    Key,
    Credentials,
    Lock,
    Migration,
    Patch,
    Recorded,
    Mail,
    Generated,
    Licence,
    TestData,
    Minified,
    Mapped,
    Foreign,
    Unsure,
}

impl Keep {
    const ALL: [Self; 20] = [
        Self::Encrypted,
        Self::Signed,
        Self::Listed,
        Self::Hashed,
        Self::Checksums,
        Self::Pointer,
        Self::Key,
        Self::Credentials,
        Self::Lock,
        Self::Migration,
        Self::Patch,
        Self::Recorded,
        Self::Mail,
        Self::Generated,
        Self::Licence,
        Self::TestData,
        Self::Minified,
        Self::Mapped,
        Self::Foreign,
        Self::Unsure,
    ];

    const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Encrypted => ("encrypted", "not fixed: an encrypted file"),
            Self::Signed => ("signed", "not fixed: a signed file"),
            Self::Listed => (
                "listed in a checksum file",
                "not fixed: a file listed in a checksum file",
            ),
            Self::Hashed => (
                "holding a hash of their own content",
                "not fixed: a file that holds a hash of its own content",
            ),
            Self::Checksums => ("checksum files", "not fixed: a checksum file"),
            Self::Pointer => ("Git LFS pointers", "not fixed: a Git LFS pointer"),
            Self::Key => ("keys or certificates", "not fixed: a key or certificate"),
            Self::Credentials => ("credentials", "not fixed: a file with credentials"),
            Self::Lock => ("lockfiles", "not fixed: a lockfile"),
            Self::Migration => (
                "database migrations, which are compared by checksum",
                "not fixed: a database migration, which is compared by checksum",
            ),
            Self::Patch => ("patches", "not fixed: a patch"),
            Self::Recorded => ("recorded output", "not fixed: recorded output"),
            Self::Mail => ("mail messages", "not fixed: a mail message"),
            Self::Generated => ("generated", "not fixed: a generated file"),
            Self::Licence => ("licence texts", "not fixed: a licence text"),
            Self::TestData => ("test data", "not fixed: test data"),
            Self::Minified => ("minified", "not fixed: a minified file"),
            Self::Mapped => (
                "source maps or tied to one",
                "not fixed: a source map or a file tied to one",
            ),
            Self::Foreign => (
                "in another encoding than UTF-8",
                "not fixed: a file in another encoding than UTF-8",
            ),
            Self::Unsure => (
                "below an ignore file that cannot be read",
                "not fixed: a file that an ignore file may list, which cannot be read",
            ),
        }
    }

    pub(crate) const fn why(self) -> &'static str {
        self.names().0
    }

    pub(crate) const fn allows_layout(self) -> bool {
        matches!(self, Self::Generated | Self::Licence | Self::TestData)
    }

    pub(crate) fn skips_layout(rel: &str, text: &str, included: Included) -> Option<Self> {
        built::by_content(Lang::detect(rel), text).filter(|keep| included.refuses(*keep))
    }

    pub(crate) const fn note(self) -> &'static str {
        self.names().1
    }

    pub(crate) fn one(self) -> &'static str {
        let note = self.note();
        note.strip_prefix("not fixed: ").unwrap_or(note)
    }
}

pub(crate) const NOT_CHANGED: &str = "not changed";
pub(crate) const VALUE: &str = "not fixed: part of a value";
pub(crate) const UNKNOWN: &str = "not fixed: rasp does not know this format";
pub(crate) const OPAQUE: &str = "not fixed: encoded text";

#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    above: String,
    included: Included,
}

impl Scope {
    pub(crate) fn new(base: &Path, config: &FixConfig) -> Self {
        let base = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
        Self {
            above: above(&base),
            included: Included::from(config),
        }
    }

    fn of(path: &Path) -> Self {
        let project = current();
        let home = || project.tree.as_ref()?.home(split(path)?.0).ok();
        Self {
            above: project.above.clone(),
            included: home().map_or_default(|home| Included::from(&home.config.fix)),
        }
    }
}

fn above(root: &Path) -> String {
    let top = root.ancestors().find(|dir| dir.join(".git").exists());
    top.map_or_default(|top| relative(top, root))
}

type Finds = fn(&Scope, &str, &str, &OnceCell<bool>) -> Option<Keep>;

fn by_itself(scope: &Scope, rel: &str, text: &str) -> Option<Keep> {
    by_itself_or_marks(scope, rel, text, &OnceCell::new())
}

fn by_itself_or_marks(
    scope: &Scope,
    rel: &str,
    text: &str,
    has_a_mark: &OnceCell<bool>,
) -> Option<Keep> {
    let mut weak = None;
    let finds: [Finds; 3] = [
        |scope, rel, text, _| named(scope, rel, text),
        marked,
        |scope, rel, _, _| placed(scope, rel),
    ];
    for find in finds {
        match find(scope, rel, text, has_a_mark) {
            Some(keep) if !keep.allows_layout() => return Some(keep),
            found => weak = weak.or(found),
        }
    }
    weak
}

fn whole(scope: &Scope, path: &Path, rel: &str, text: &str) -> Option<Keep> {
    if crate::skipped::may_be_listed(path) {
        return Some(Keep::Unsure);
    }
    match by_itself(scope, rel, text) {
        Some(keep) if !keep.allows_layout() => Some(keep),
        other => beside(path).or(other),
    }
}

pub(crate) fn guard(scope: &Scope, rel: &str, text: &str, found: &mut [&mut Finding]) {
    let is_doubtful = |finding: &Finding| {
        [VALUE, UNKNOWN]
            .iter()
            .any(|reason| finding.message.ends_with(&format!(" ({reason})")))
    };
    if !found
        .iter()
        .any(|finding| finding.fix.is_some() || is_doubtful(finding))
    {
        return;
    }
    let has_a_mark = OnceCell::new();
    let whole = by_itself_or_marks(scope, rel, text, &has_a_mark).map(Keep::note);
    let spans = LazyCell::new(|| {
        Spans::among_marks(text, *has_a_mark.get_or_init(|| marks::may_be_in(text)))
    });
    for finding in found {
        let Some(fix) = &finding.fix else {
            if let Some(note) = whole.filter(|_| is_doubtful(finding)) {
                let end = finding.message.rfind(" (").unwrap_or(finding.message.len());
                finding.message.truncate(end);
                finding.lose_fix(note);
            }
            continue;
        };
        let reason = match whole {
            Some(note) => note,
            None if spans.opaque(text, fix.start, fix.end)
                && !only_ends_lines(text, fix, &spans) =>
            {
                OPAQUE
            }
            None => continue,
        };
        finding.lose_fix(reason);
    }
}

fn only_ends_lines(text: &str, fix: &Fix, spans: &Spans) -> bool {
    let cut = text.get(fix.start..fix.end).unwrap_or("");
    let ends = |cut: &str| cut.chars().all(|c| matches!(c, '\r' | '\n'));
    ends(cut)
        && ends(&fix.replacement)
        && cut.matches('\n').count() == fix.replacement.matches('\n').count()
        && !spans.signed(fix.start, fix.end)
}

#[derive(Debug, Default)]
struct Project {
    root: Option<PathBuf>,
    tree: Option<Arc<Tree>>,
    above: String,
    is_declared: bool,
}

static PROJECT: RwLock<Project> = RwLock::new(Project {
    root: None,
    tree: None,
    above: String::new(),
    is_declared: false,
});
static HUSHED: AtomicBool = AtomicBool::new(false);
static HAS_LEFT: AtomicBool = AtomicBool::new(false);
static IS_FORGIVEN: AtomicBool = AtomicBool::new(false);
static LEFT: Mutex<BTreeSet<(Keep, String)>> = Mutex::new(BTreeSet::new());

fn current() -> RwLockReadGuard<'static, Project> {
    PROJECT.read().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn start(root: &Path, explicit: Option<&Path>, is_declared: bool) {
    let tree = Tree::new(root, explicit).ok().map(Arc::new);
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let is_known = current().root.as_ref() == Some(&root);
    if !is_known {
        *PROJECT.write().unwrap_or_else(PoisonError::into_inner) = Project {
            is_declared: is_declared && std::env::home_dir().as_ref() != Some(&root),
            above: above(&root),
            root: Some(root),
            tree: None,
        };
    }
    PROJECT.write().unwrap_or_else(PoisonError::into_inner).tree = tree;
    rasp_write::keep_with(|attempt| {
        let rasp_write::Attempt {
            path,
            before,
            after,
            change,
            is_real,
        } = *attempt;
        let keep = after.map_or_else(
            || of(path, before, change).or_else(|| spans::holds_signed(before)),
            |after| refused(path, before, after, change),
        )?;
        if is_real {
            note_left(path, keep);
        }
        Some(keep.note())
    });
}

pub(crate) fn hush() {
    HUSHED.store(true, Ordering::Relaxed);
}

pub(crate) fn forget() {
    listed::forget();
    drop(take_notes());
}

fn shown(path: &Path) -> String {
    shown_whole(&absolute(path).unwrap_or(Cow::Borrowed(path)))
}

fn shown_whole(path: &Path) -> String {
    current()
        .root
        .as_ref()
        .map_or_else(|| crate::skipped::shown(path), |root| relative(root, path))
}

fn settled(path: &Path) -> Option<Cow<'_, Path>> {
    let path = absolute(path).ok()?;
    let climbs = |part| matches!(part, Component::ParentDir);
    if !holds!(path.as_os_str().as_encoded_bytes(), "..") || !path.components().any(climbs) {
        return Some(path);
    }
    let folder = path.parent()?.canonicalize().ok()?;
    Some(Cow::Owned(folder.join(path.file_name()?)))
}

pub(crate) fn of(path: &Path, text: &str, change: Change) -> Option<Keep> {
    let path = settled(path)?;
    let look = |path: &Path| whole(&Scope::of(path), path, &shown_whole(path), text);
    let through_link = || {
        let target = listed::elsewhere(&path)?;
        let target = dunce::simplified(&target);
        if target == path { None } else { look(target) }
    };
    let found = look(&path);
    let through_other_name = || {
        let names = other_names(&path);
        names.iter().find_map(|name| look(name))
    };
    let is_firm = found.is_some_and(|keep| !keep.allows_layout());
    let behind = if is_firm {
        None
    } else {
        through_link().or_else(through_other_name)
    };
    behind
        .filter(|keep| found.is_none() || !keep.allows_layout())
        .or(found)
        .filter(|keep| change == Change::Content || !keep.allows_layout())
}

fn other_names(path: &Path) -> Vec<PathBuf> {
    if !rasp_write::is_linked(path) {
        return Vec::new();
    }
    let beside = path.parent().map(rasp_write::own_folder);
    let beside: Vec<PathBuf> = beside
        .into_iter()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let same = rasp_write::names_of_linked(beside.iter().map(PathBuf::as_path));
    let mut same = same.into_iter().filter(|names| names.contains(&path));
    let names = same.next().unwrap_or_default().into_iter();
    names
        .filter(|name| *name != path)
        .map(Path::to_path_buf)
        .collect()
}

pub(crate) fn by_any_name(path: &Path) -> Option<Keep> {
    beside(path).or_else(|| {
        let names = other_names(path);
        let bytes = names.first().and_then(|name| rasp_write::read(name).ok())?;
        let text = String::from_utf8_lossy(&bytes);
        names
            .iter()
            .find_map(|name| whole(&Scope::of(name), name, &shown_whole(name), &text))
    })
}

pub(crate) fn named_in(message: &str) -> Option<Keep> {
    let reason = message.strip_suffix(')')?;
    let mut all = Keep::ALL.iter().copied();
    all.find(|keep| {
        let before = reason.strip_suffix(keep.note());
        before.is_some_and(|before| before.ends_with('('))
    })
}

pub(crate) fn note_findings(root: &Path, found: &[crate::diagnostic::Diagnostic], is_shown: bool) {
    for item in found {
        if let Some(keep) = named_in(&item.message) {
            if is_shown {
                HAS_LEFT.store(true, Ordering::Relaxed);
            } else {
                note_left(&root.join(&item.path), keep);
            }
        }
    }
}

fn note(keep: Keep, rel: String) {
    HAS_LEFT.store(true, Ordering::Relaxed);
    _ = LEFT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((keep, rel));
}

pub(crate) type Noted = (bool, Vec<(String, String)>);

pub(crate) fn noted() -> Noted {
    let left = LEFT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(keep, rel)| (keep.note().to_owned(), rel.clone()))
        .collect();
    (has_left(), left)
}

pub(crate) fn note_again((left_some, left): Noted) {
    if left_some {
        HAS_LEFT.store(true, Ordering::Relaxed);
    }
    for (reason, rel) in left {
        if let Some(keep) = Keep::ALL.into_iter().find(|keep| keep.note() == reason) {
            note(keep, rel);
        }
    }
}

pub(crate) fn note_left(path: &Path, keep: Keep) {
    note(keep, shown(path));
}

pub(crate) fn leaves_alone(path: &Path, text: &str, change: Change) -> bool {
    let keep = of(path, text, change);
    if let Some(keep) = keep {
        note_left(path, keep);
    }
    keep.is_some()
}

pub(crate) fn refused(path: &Path, before: &str, after: &str, change: Change) -> Option<Keep> {
    of(path, before, change).or_else(|| damaged(before, after))
}

pub(crate) fn refuse(path: &Path, bytes: &[u8]) -> Result<()> {
    match of(path, &String::from_utf8_lossy(bytes), Change::Layout) {
        Some(keep) => bail!(
            "{} is {}, so nothing was changed",
            path.display(),
            keep.one()
        ),
        None => Ok(()),
    }
}

pub(crate) fn refuse_now<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>) -> Result<()> {
    for path in paths {
        let path = path.as_ref();
        match rasp_write::read_disk(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            read => refuse(
                path,
                &read.with_context(|| format!("cannot read {}", path.display()))?,
            )?,
        }
    }
    Ok(())
}

pub(crate) fn has_left() -> bool {
    HAS_LEFT.load(Ordering::Relaxed)
}

pub(crate) fn forgive() {
    IS_FORGIVEN.store(true, Ordering::Relaxed);
}

pub(crate) fn settle(out: &mut dyn Write, code: ExitCode) -> ExitCode {
    let has_left = HAS_LEFT.load(Ordering::Relaxed) && !IS_FORGIVEN.load(Ordering::Relaxed);
    let left = take_left();
    let mut notes = summary(NOT_CHANGED, &left);
    if has_left && !left.is_empty() {
        notes.push(include::advice(left.iter().map(|(keep, _)| *keep)));
    }
    if !HUSHED.load(Ordering::Relaxed) {
        for note in notes {
            drop(writeln!(out, "note: {note}"));
        }
    }
    if has_left && code == ExitCode::SUCCESS {
        ExitCode::from(1)
    } else {
        code
    }
}

pub(crate) fn take_notes() -> Vec<String> {
    summary(NOT_CHANGED, &take_left())
}

fn take_left() -> Vec<(Keep, String)> {
    HAS_LEFT.store(false, Ordering::Relaxed);
    let left = std::mem::take(&mut *LEFT.lock().unwrap_or_else(PoisonError::into_inner));
    left.into_iter().collect()
}

const KEY_EXTENSIONS: &[&str] = &[
    "pem", "crt", "cer", "csr", "crl", "key", "pub", "ppk", "asc", "p7b", "p7m", "p8", "ovpn",
];
const SIGNATURE_EXTENSIONS: &[&str] = &["sig", "sign", "minisig", "p7s", "sigstore", "prov", "sf"];
const RECORDED_EXTENSIONS: &[&str] = &[
    "golden", "approved", "received", "verified", "expected", "stdout", "stderr", "snap", "ambr",
    "har", "cassette", "saz",
];
const RECORDED_FOLDERS: &[&str] = &[
    "__snapshots__",
    "__recordings__",
    "cassettes",
    "vcr_cassettes",
    "__image_snapshots__",
];
const GOLDEN_FOLDERS: &[&str] = &[
    "golden",
    "goldens",
    "golden_files",
    "snapshots",
    "recordings",
    "expected",
    "expected_output",
    "expected-output",
    "sample_data",
    "sample-data",
    "sampledata",
    "baselines",
    "vcr",
];
const TEMPLATES: &[&str] = &[
    "ejs",
    "erb",
    "haml",
    "handlebars",
    "hbs",
    "cshtml",
    "j2",
    "jinja",
    "jinja2",
    "liquid",
    "mustache",
    "njk",
    "pug",
    "razor",
    "slim",
    "tmpl",
    "tpl",
    "twig",
];
const TEST_FOLDERS: &[&str] = &[
    "test",
    "tests",
    "spec",
    "specs",
    "testing",
    "__tests__",
    "e2e",
];
const DATA_FOLDERS: &[&str] = &[
    "testdata",
    "test-data",
    "test_data",
    "testfiles",
    "test-files",
    "test_files",
    "fixtures",
    "fixture",
    "__fixtures__",
    "test-fixtures",
    "test_fixtures",
];
const CASE_FOLDERS: &[&str] = &["valid", "invalid", "corpus", "files"];
const CASE_ENDS: &[&str] = &["cases", "data", "files", "fixtures", "samples"];
const INPUT_FOLDERS: &[&str] = &[
    "good",
    "bad",
    "pass",
    "passing",
    "fail",
    "failing",
    "cases",
    "testcases",
    "test-cases",
    "test_cases",
    "data",
    "input",
    "inputs",
    "output",
    "outputs",
    "resources",
    "samples",
];
const LOCK_NAMES: &[&str] = &[
    "package.resolved",
    "cartfile.resolved",
    "packages.lock.json",
    "verification-metadata.xml",
    "cabal.project.freeze",
    "conda-lock.yml",
    "conda-lock.yaml",
    "vcpkg-lock.json",
    "brewfile.lock.json",
    "dub.selections.json",
    "maven_install.json",
    ".package-lock.json",
    ".pnp.cjs",
    ".pnp.loader.mjs",
];

pub(crate) fn is_a_lockfile(rel: &str) -> bool {
    if is_plain_source(rel_name(rel)) {
        return false;
    }
    let name = rel_name(rel).to_ascii_lowercase();
    matches!(name.rsplit_once('.'), Some((_, "lock" | "lockfile"))) || is_lock(&name)
}

fn is_lock(name: &str) -> bool {
    let mut known = crate::engine::SKIPPED_NAMES.iter().chain(LOCK_NAMES);
    let is_pylock = || {
        name.strip_prefix("pylock.")
            .is_some_and(|rest| rest.rsplit('.').next() == Some("toml"))
    };
    known.any(|known| known.eq_ignore_ascii_case(name)) || is_pylock()
}

fn is_source(rel: &str) -> bool {
    let lang = Lang::detect(rel);
    lang.is_code() && lang != Lang::Html
}

fn is_plain_source(name: &str) -> bool {
    let name = name.as_bytes();
    let dot = name.iter().rposition(|byte| *byte == b'.');
    let ext = dot.and_then(|dot| name.get(dot + 1..));
    !name.starts_with(b".") && ext.is_some_and(|ext| listed::is_common_code(ext) && ext != b"html")
}

fn named(scope: &Scope, rel: &str, text: &str) -> Option<Keep> {
    if is_plain_source(rel_name(rel)) {
        return None;
    }
    named_with_care(scope, rel, text)
}

fn named_with_care(scope: &Scope, rel: &str, text: &str) -> Option<Keep> {
    let name = rel_name(rel).to_ascii_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    let inner = name
        .rsplit_once('.')
        .and_then(|(stem, _)| stem.rsplit_once('.'))
        .map_or("", |(_, inner)| inner);
    if crate::engine::is_encrypted(&name) {
        return Some(Keep::Encrypted);
    }
    let is_signature = SIGNATURE_EXTENSIONS.contains(&ext) && !(ext == "sig" && is_ml(text));
    if is_signature || name.ends_with(".sigstore.json") {
        return Some(Keep::Signed);
    }
    if is_key(&name, ext, text) {
        return Some(Keep::Key);
    }
    if listed::is_digest_file(ext, text)
        || !name.ends_with(".spdx.json")
            && (listed::is_list(rel_name(rel)) || listed::is_index(rel_name(rel)))
            && listed::holds_a_list(text)
            && (rel_name(rel) != "entry.json" || listed::is_an_entry(text))
    {
        return Some(Keep::Checksums);
    }
    if ext == "lock" || ext == "lockfile" || is_lock(&name) {
        return Some(Keep::Lock);
    }
    if holds_credentials(&name, text) {
        return Some(Keep::Credentials);
    }
    if matches!(ext, "patch" | "diff" | "rej") {
        return Some(Keep::Patch);
    }
    if matches!(ext, "eml" | "mbox" | "mbx") {
        return Some(Keep::Mail);
    }
    if scope.included.refuses(Keep::Recorded)
        && (RECORDED_EXTENSIONS.contains(&ext) || is_result(rel, inner) && !is_source(rel))
    {
        return Some(Keep::Recorded);
    }
    (is_licence(rel, text) && scope.included.refuses(Keep::Licence)).then_some(Keep::Licence)
}

fn is_key(name: &str, ext: &str, text: &str) -> bool {
    KEY_EXTENSIONS.contains(&ext) && (ext != "asc" || holds(text, "-----BEGIN "))
        || matches!(
            name,
            "known_hosts"
                | "ssh_known_hosts"
                | "authorized_keys"
                | "allowed_signers"
                | "master.key"
                | "id_rsa"
                | "id_dsa"
                | "id_ecdsa"
                | "id_ed25519"
        )
}

fn holds_credentials(name: &str, text: &str) -> bool {
    matches!(
        name,
        "credentials"
            | ".netrc"
            | "_netrc"
            | ".pgpass"
            | ".htpasswd"
            | ".htdigest"
            | ".my.cnf"
            | ".pypirc"
    ) || is_dotenv(name, text)
        || name == ".npmrc" && ["_auth", "_password"].iter().any(|key| holds(text, key))
}

pub(crate) fn holds_secrets(rel: &str, text: &str) -> bool {
    let name = rel_name(rel).to_ascii_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    !is_plain_source(rel_name(rel)) && (holds_credentials(&name, text) || is_key(&name, ext, text))
}

fn names_a_secret(text: &str) -> bool {
    let words = ["KEY", "TOKEN", "SECRET", "PASS", "CREDENTIAL", "AUTH"];
    let mut names = text.lines().filter_map(|line| line.split_once('='));
    names.any(|(name, value)| {
        let name = name.to_ascii_uppercase();
        !value.trim().is_empty() && words.iter().any(|word| name.contains(word))
    })
}

fn is_dotenv(name: &str, text: &str) -> bool {
    let shared = ["example", "sample", "template", "dist", "defaults"];
    let is_own = |kind: &str| !shared.iter().any(|word| kind.ends_with(word));
    let is_named_first = || name.strip_suffix(".env").is_some_and(is_own) && names_a_secret(text);
    (is_named_first()
        || name
            .strip_prefix(".env")
            .is_some_and(|rest| rest.is_empty() || rest.strip_prefix('.').is_some_and(is_own)))
        && !is_source(name)
}

fn is_ml(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim_start);
    lines.any(|line| line.starts_with("signature ") && line.contains('='))
}

pub(crate) fn is_licence(rel: &str, text: &str) -> bool {
    const NAMES: &[&str] = &[
        "license",
        "licenses",
        "licence",
        "licences",
        "copying",
        "copyright",
        "notice",
        "notices",
        "patents",
        "unlicense",
        "unlicence",
        "thirdpartynotices",
    ];
    let loud = rel_name(rel).starts_with(|c: char| c.is_ascii_uppercase());
    let name = rel_name(rel).to_ascii_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    let stem = name
        .strip_suffix(ext)
        .unwrap_or(&name)
        .trim_end_matches('.');
    let (first, last) = (name.as_bytes().first(), stem.as_bytes().last());
    let known = NAMES.iter().any(|known| {
        let begins = || name.strip_prefix(known);
        let ends = || stem.strip_suffix(known);
        first == known.as_bytes().first()
            && begins().is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-', '_']))
            || last == known.as_bytes().last()
                && ends().is_some_and(|rest| rest.ends_with(['.', '-', '_']))
    });
    let is_exact = loud && (NAMES.contains(&stem) || !name.contains('.'));
    known
        && match ext {
            "html" | "htm" => loud && says_licence(text),
            "md" | "markdown" => is_exact || grants(text),
            _ if TEMPLATES.contains(&ext) => is_exact || template_grants(text),
            _ => {
                Lang::detect(&name) == Lang::Text
                    && !literals::is_code(ext)
                    && (is_exact || says_licence(text))
            }
        }
}

fn grants(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let words = [
        "hereby granted",
        "terms and conditions",
        "redistribution and use",
        "without warrant",
    ];
    words.iter().any(|words| holds(&text, words))
}

fn template_grants(text: &str) -> bool {
    let known = text.to_ascii_lowercase();
    let words = [
        "without any warrant",
        "you can redistribute",
        "licensed under the apache",
        "licensed under the gnu",
        "licensed under the mit",
        "licensed under the mozilla",
    ];
    grants(text) || words.iter().any(|words| holds(&known, words))
}

fn says_licence(text: &str) -> bool {
    LICENCE.as_ref().is_some_and(|re| re.is_match(head(text)))
}

fn inside_project(rel: &str) -> &str {
    let path = Path::new(rel);
    if !path.has_root() {
        return rel;
    }
    path.ancestors()
        .skip(1)
        .find(|dir| dir.join(".git").exists())
        .and_then(Path::to_str)
        .and_then(|dir| rel.strip_prefix(dir))
        .map_or_else(|| rel_name(rel), |rel| rel.trim_start_matches('/'))
}

pub(crate) fn is_in_test_data(folder: &Path) -> bool {
    folder.iter().any(|part| {
        let mut names = DATA_FOLDERS.iter();
        names.any(|name| part.eq_ignore_ascii_case(name))
    })
}

fn placed(scope: &Scope, rel: &str) -> Option<Keep> {
    let above = &scope.above;
    let rel = match inside_project(rel) {
        inside if above.is_empty() || Path::new(rel).has_root() => Cow::Borrowed(inside),
        inside => Cow::Owned(format!("{above}/{inside}")),
    };
    let (folders, name) = rel.rsplit_once('/').unwrap_or(("", &rel));
    let folders: Vec<&str> = folders.split('/').collect();
    let within = |names: &[&str]| {
        folders
            .iter()
            .any(|folder| names.iter().any(|name| folder.eq_ignore_ascii_case(name)))
    };
    let data = within(DATA_FOLDERS);
    let is_recorded = || {
        let is_tested = || data || within(TEST_FOLDERS);
        let is_named = within(RECORDED_FOLDERS) || within(GOLDEN_FOLDERS) && is_tested();
        if !is_named {
            return false;
        }
        let is_page = is_readme(name)
            || within(&["docs", "doc"])
                && matches!(Lang::detect(name), Lang::Text | Lang::Markdown);
        !is_page && !is_source(name)
    };
    let is_text = || matches!(Lang::detect(name), Lang::Text | Lang::Markdown | Lang::Html);
    let is = |keep: Keep, holds: bool| (holds && scope.included.refuses(keep)).then_some(keep);
    is(Keep::Migration, is_migration(&folders, name))
        .or_else(|| is(Keep::Recorded, is_recorded()))
        .or_else(|| {
            let licences = folders.last() == Some(&"LICENSES");
            is(Keep::Licence, licences && is_text())
        })
        .or_else(|| is(Keep::TestData, data || is_test_case(&folders, name)))
}

fn is_test_case(folders: &[&str], name: &str) -> bool {
    let is_one_of = |names: &[&str], folder: &str| {
        let mut names = names.iter();
        names.any(|name| folder.eq_ignore_ascii_case(name))
    };
    let is_page = || matches!(Lang::detect(name), Lang::Text | Lang::Markdown | Lang::Html);
    let is_in_tests = |folder: &&str| is_one_of(&["test", "tests", "__tests__"], folder);
    if folders.iter().any(is_in_tests) && !is_readme(name) && is_page() {
        return true;
    }
    let mut below = folders.iter();
    if !below.any(|folder| is_one_of(TEST_FOLDERS, folder)) {
        return false;
    }
    let is_input = || {
        let is_program = is_source(name) && Lang::detect(name) != Lang::Sql;
        !is_program && !is_readme(name)
    };
    let ends_as_cases = |folder: &str| {
        let (_, end) = folder.rsplit_once(['_', '-']).unwrap_or_default();
        is_one_of(CASE_ENDS, end)
    };
    below.any(|folder| {
        is_one_of(CASE_FOLDERS, folder)
            || ends_as_cases(folder)
            || is_one_of(INPUT_FOLDERS, folder) && is_input()
    })
}

fn is_migration(folders: &[&str], name: &str) -> bool {
    let Some(stem) = name
        .len()
        .checked_sub(4)
        .and_then(|at| name.split_at_checked(at))
        .filter(|(_, ext)| ext.eq_ignore_ascii_case(".sql"))
        .map(|(stem, _)| stem)
    else {
        return false;
    };
    let versioned = stem
        .strip_prefix(['V', 'U', 'B'])
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .is_some_and(|rest| rest.contains("__"));
    let below = folders.iter().any(|folder| {
        let folder = folder.to_ascii_lowercase();
        let version = |c: char| c.is_ascii_digit() || matches!(c, 'v' | '_' | '-' | '.');
        let folder = folder.trim_end_matches(version);
        let last = folder.rsplit(['_', '-', '.', ' ']).next();
        matches!(
            last,
            Some("migration" | "migrations" | "migrate" | "evolutions" | "drizzle")
        ) || folder.ends_with("dbmigrations")
    });
    versioned
        || stem.starts_with("R__")
        || below
            && (stem.starts_with(|c: char| c.is_ascii_digit())
                || stem == "migration"
                    && folders
                        .last()
                        .is_some_and(|last| last.starts_with(|c: char| c.is_ascii_digit())))
}

const HEAD: usize = 2048;
const HEAD_LINES: usize = 20;

static SOPS_MAC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?m)(?:^|[\s{,"'])(?:sops_)?(?:lastmodified|mac)["']?[ \t]*[:=]\s*(?:[>|][+-]?\s+)?["']?ENC\[AES256_GCM,"#)
        .ok()
});
static LICENCE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)permission is hereby granted|licensed under|(?:apache|mozilla public|gnu [a-z ]*general public|boost software|bsd [0-9a-z-]*|mit|isc) licen[cs]e|copyright (?:\(c\)|\u{a9}|[0-9]{4})|redistribution and use|all rights reserved",
    )
    .ok()
});
static LIQUIBASE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?mi)^--[ \t]*liquibase formatted").ok());
static CHANGE_LOG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)^\s*(?:<(?:\w+:)?databaseChangeLog\b|databaseChangeLog:|\{?\s*"databaseChangeLog")"#,
    )
    .ok()
});
static PATCH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^--- \S.*\r?\n\+\+\+ \S.*\r?\n@@ -\d+(?:,\d+)? \+\d").ok());
static MAIL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)\A(?:From \S+ .*\d{4}\r?\n)?(?:[A-Za-z][A-Za-z-]*: .*\r?\n(?:[ \t].*\r?\n)*)*(?:Message-ID|MIME-Version|Received): ").ok()
});

fn matches(regex: &LazyLock<Option<Regex>>, text: &str) -> bool {
    regex.as_ref().is_some_and(|regex| regex.is_match(text))
}

fn search(bytes: &[u8], from: usize, needle: &str) -> Option<usize> {
    let rest = bytes.get(from..)?;
    let found = memchr::memmem::find(rest, needle.as_bytes());
    #[cfg(test)]
    work::add(found.unwrap_or(rest.len()));
    found.map(|at| from + at)
}

pub(crate) fn holds(text: &str, needle: &str) -> bool {
    memchr::memmem::find(text.as_bytes(), needle.as_bytes()).is_some()
}

fn is_result(rel: &str, inner: &str) -> bool {
    match inner {
        "golden" | "snap" => true,
        "approved" | "received" | "verified" | "expected" => {
            let rel = rel.to_ascii_lowercase();
            ["test", "spec", "snapshot"]
                .iter()
                .any(|word| rel.contains(word))
        }
        _ => false,
    }
}

fn is_signed_json(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let signatures = value
        .get("signatures")
        .and_then(serde_json::Value::as_array);
    let has = |key: &str| value.get(key).is_some_and(|value| !value.is_null());
    let every = |key: &str| {
        signatures
            .is_some_and(|all| !all.is_empty() && all.iter().all(|one| one.get(key).is_some()))
    };
    every("sig") && (has("signed") && every("keyid") || has("payload") && has("payloadType"))
}

fn ends_with_a_signature(text: &str) -> bool {
    let has_block = |line: &str| {
        let words = line.trim_end().split_once(" Begin signature block");
        words.is_some_and(|(mark, rest)| {
            mark.len() <= 12 && mark.contains("SIG") && matches!(rest, "" | " -->" | " */")
        })
    };
    let mut lines = text.lines().skip_while(|line| !has_block(line)).peekable();
    let Some(mark) = lines.peek().and_then(|line| line.get(..1)) else {
        return false;
    };
    lines.all(|line| line.trim().is_empty() || line.starts_with(mark))
}

const POINTER: &str = "version https://git-lfs.github.com/spec/";

const LONGEST_POINTER: u64 = 1024;

pub(crate) fn is_pointer(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|found| found.is_file() && found.len() < LONGEST_POINTER)
        && rasp_write::read(path).is_ok_and(|bytes| bytes.starts_with(POINTER.as_bytes()))
}

fn marked(scope: &Scope, rel: &str, text: &str, has_a_mark: &OnceCell<bool>) -> Option<Keep> {
    let start = text.trim_start_matches(['\u{feff}', '\n', '\r', ' ']);
    let first = start
        .lines()
        .find(|line| !matches!(line.trim(), "" | "---") && !line.starts_with('#'))
        .unwrap_or("");
    if first.starts_with("$ANSIBLE_VAULT;")
        || start.starts_with("age-encryption.org/")
        || start.starts_with("-----BEGIN AGE ENCRYPTED FILE-----")
        || start.starts_with("-----BEGIN PGP MESSAGE-----")
    {
        return Some(Keep::Encrypted);
    }
    if start.starts_with(POINTER) {
        return Some(Keep::Pointer);
    }
    let lang = Lang::detect(rel);
    let may_be_signed = matches!(lang, Lang::PowerShell | Lang::JavaScript) || !lang.is_code();
    let has_a_mark = *has_a_mark.get_or_init(|| marks::may_be_in(text));
    if start.starts_with("-----BEGIN PGP SIGNED MESSAGE-----")
        || has_a_mark
            && may_be_signed
            && holds!(text, "Begin signature block")
            && ends_with_a_signature(text)
    {
        return Some(Keep::Signed);
    }
    let prose =
        LazyCell::new(|| lang == Lang::Markdown || has_prose_extension(rel) || is_readme(rel));
    let is_wrapped = || start.starts_with('{') && start.trim_end().ends_with('}');
    if has_a_mark
        && holds!(text, "ENC[AES256_GCM,")
        && (!*prose || is_wrapped())
        && matches(&SOPS_MAC, text)
    {
        return Some(Keep::Encrypted);
    }
    if has_a_mark
        && matches!(lang, Lang::Html | Lang::Text)
        && !*prose
        && holds!(text, "http://www.w3.org/2000/09/xmldsig#")
        && holds!(text, "SignatureValue>")
        || has_a_mark
            && lang == Lang::Json
            && holds!(text, "\"signatures\"")
            && is_signed_json(start)
    {
        return Some(Keep::Signed);
    }
    if has_a_mark && own_hash::holds_a_cog_block(text)
        || own_hash::holds_own(text, has_a_mark) && !*prose
    {
        return Some(Keep::Hashed);
    }
    if lang == Lang::Text && !*prose && listed::is_checksum_list(text) {
        return Some(Keep::Checksums);
    }
    let is_change_log = lang == Lang::Sql && matches(&LIQUIBASE, text)
        || has_a_mark
            && matches!(lang, Lang::Yaml | Lang::Json | Lang::Html)
            && holds!(text, "databaseChangeLog")
            && matches(&CHANGE_LOG, text);
    if is_change_log && scope.included.refuses(Keep::Migration) {
        return Some(Keep::Migration);
    }
    if lang == Lang::Text && !*prose {
        if has_a_mark && holds!(text, "\n+++ ") && matches(&PATCH, text) {
            return Some(Keep::Patch);
        }
        let head = head(text);
        let has_header = ["Message-ID: ", "MIME-Version: ", "Received: "];
        if has_header.iter().any(|name| holds(head, name)) && matches(&MAIL, head) {
            return Some(Keep::Mail);
        }
    }
    let built = built::by_content(lang, text).filter(|keep| scope.included.refuses(*keep));
    if built.is_some() {
        return built;
    }
    (scope.included.refuses(Keep::Generated) && generated::says_so(rel, text, lang))
        .then_some(Keep::Generated)
}

fn rel_name(rel: &str) -> &str {
    crate::lang::name_of(rel)
}

fn is_readme(rel: &str) -> bool {
    let start = rel_name(rel).get(.."readme".len());
    start.is_some_and(|start| start.eq_ignore_ascii_case("readme"))
}

pub(crate) fn has_prose_extension(rel: &str) -> bool {
    Path::new(rel).extension().is_some_and(|ext| {
        ["txt", "rst", "adoc", "asciidoc", "org", "tex"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

fn start_of(text: &str) -> &str {
    let mut end = text.len().min(HEAD);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or(text)
}

fn head(text: &str) -> &str {
    let cut = start_of(text);
    memchr::memchr_iter(b'\n', cut.as_bytes())
        .nth(HEAD_LINES)
        .and_then(|at| cut.get(..at))
        .unwrap_or(cut)
}

pub(crate) fn summary(lead: &str, kept: &[(Keep, String)]) -> Vec<String> {
    const SHOWN: usize = 20;
    kept.chunk_by(|a, b| a.0 == b.0)
        .filter_map(|group| {
            let (keep, _) = group.first()?;
            let names: Vec<_> = group
                .iter()
                .take(SHOWN)
                .map(|(_, path)| crate::style::visible(path))
                .collect();
            let more = group.len().saturating_sub(SHOWN);
            let more = if more == 0 {
                String::new()
            } else {
                format!(" and {more} more")
            };
            Some(format!(
                "{lead}, because they are {}: {}{more}",
                keep.why(),
                names.join(", ")
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests;
