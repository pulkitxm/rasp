mod listed;
mod literals;
mod scanner;
mod spans;

use std::borrow::Cow;
use std::cell::LazyCell;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::{Result, bail};
use regex::Regex;

use crate::diagnostic::Finding;
use crate::engine::relative;
use crate::lang::Lang;
pub(crate) use listed::{beside, is_notable, walked};
pub(crate) use literals::Literals;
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
}

impl Keep {
    const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Encrypted => ("encrypted", "an encrypted file"),
            Self::Signed => ("signed", "a signed file"),
            Self::Listed => (
                "listed in a checksum file",
                "a file listed in a checksum file",
            ),
            Self::Hashed => (
                "holding a hash of their own content",
                "a file that holds a hash of its own content",
            ),
            Self::Checksums => ("checksum files", "a checksum file"),
            Self::Pointer => ("Git LFS pointers", "a Git LFS pointer"),
            Self::Key => ("keys or certificates", "a key or certificate"),
            Self::Credentials => ("credentials", "a file with credentials"),
            Self::Lock => ("lockfiles", "a lockfile"),
            Self::Migration => (
                "database migrations, which are compared by checksum",
                "a database migration, which is compared by checksum",
            ),
            Self::Patch => ("patches", "a patch"),
            Self::Recorded => ("recorded output", "recorded output"),
            Self::Mail => ("mail messages", "a mail message"),
            Self::Generated => ("generated", "a generated file"),
            Self::Licence => ("licence texts", "a licence text"),
            Self::TestData => ("test data", "test data"),
        }
    }

    pub(crate) const fn why(self) -> &'static str {
        self.names().0
    }

    pub(crate) const fn allows_layout(self) -> bool {
        matches!(self, Self::Generated | Self::Licence | Self::TestData)
    }

    pub(crate) const fn one(self) -> &'static str {
        self.names().1
    }

    pub(crate) fn note(self) -> String {
        format!("not fixed: {}", self.one())
    }
}

pub(crate) const VALUE: &str = "not fixed: part of a value";
pub(crate) const UNKNOWN: &str = "not fixed: rasp does not know this format";
pub(crate) const OPAQUE: &str = "not fixed: encoded text";

pub(crate) fn by_itself(rel: &str, text: &str) -> Option<Keep> {
    named(rel)
        .or_else(|| marked(rel, text))
        .or_else(|| placed(rel))
}

pub(crate) fn whole(path: &Path, rel: &str, text: &str) -> Option<Keep> {
    match by_itself(rel, text) {
        Some(keep) if !keep.allows_layout() => Some(keep),
        other => beside(path).or(other),
    }
}

pub(crate) fn guard(rel: &str, text: &str, found: &mut [&mut Finding]) {
    if found.iter().all(|finding| finding.fix.is_none()) {
        return;
    }
    let whole = by_itself(rel, text).map(Keep::note);
    let spans = LazyCell::new(|| Spans::find(text));
    for finding in found {
        let Some(fix) = &finding.fix else { continue };
        let reason = match &whole {
            Some(note) => note,
            None if spans.opaque(text, fix.start, fix.end) => OPAQUE,
            None => continue,
        };
        **finding = std::mem::replace(*finding, Finding::new(0, 0, "")).without_fix(reason);
    }
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static ABOVE: OnceLock<String> = OnceLock::new();
static HUSHED: AtomicBool = AtomicBool::new(false);
static LEFT: Mutex<BTreeSet<(Keep, String)>> = Mutex::new(BTreeSet::new());

pub(crate) fn start(root: &Path) {
    if ROOT.set(root.to_path_buf()).is_ok() {
        let top = root.ancestors().find(|dir| dir.join(".git").exists());
        drop(ABOVE.set(top.map_or_default(|top| relative(top, root))));
    }
    rasp_write::keep_with(|path, before, after, change| {
        after.map_or_else(
            || leaves_alone(path, before, change) || note_if(path, spans::holds_signed(before)),
            |after| refuses(path, before, after, change),
        )
    });
}

pub(crate) fn hush() {
    HUSHED.store(true, Ordering::Relaxed);
}

pub(crate) fn forget_folders() {
    listed::forget();
}

pub(crate) fn forget() {
    listed::forget();
    drop(take_notes());
}

fn shown(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    ROOT.get().map_or_else(
        || crate::skipped::shown(&path),
        |root| relative(root, &path),
    )
}

pub(crate) fn of(path: &Path, text: &str, change: Change) -> Option<Keep> {
    let path = std::path::absolute(path).ok()?;
    whole(&path, &shown(&path), text)
        .filter(|keep| change == Change::Content || !keep.allows_layout())
}

fn note(keep: Keep, rel: String) {
    _ = LEFT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((keep, rel));
}

fn note_if(path: &Path, keep: Option<Keep>) -> bool {
    if let Some(keep) = keep {
        note(keep, shown(path));
    }
    keep.is_some()
}

pub(crate) fn leaves_alone(path: &Path, text: &str, change: Change) -> bool {
    note_if(path, of(path, text, change))
}

pub(crate) fn refuses(path: &Path, before: &str, after: &str, change: Change) -> bool {
    leaves_alone(path, before, change) || note_if(path, damaged(before, after))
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

pub(crate) fn say_what_was_left(out: &mut dyn Write) {
    let notes = take_notes();
    if !HUSHED.load(Ordering::Relaxed) {
        for note in notes {
            drop(writeln!(out, "note: {note}"));
        }
    }
}

pub(crate) fn take_notes() -> Vec<String> {
    let left = std::mem::take(&mut *LEFT.lock().unwrap_or_else(PoisonError::into_inner));
    summary(&left.into_iter().collect::<Vec<_>>())
}

const KEY_EXTENSIONS: &[&str] = &[
    "pem", "crt", "cer", "csr", "crl", "key", "pub", "ppk", "asc", "p7b", "p7m", "p8", "ovpn",
];
const SIGNATURE_EXTENSIONS: &[&str] = &["sig", "sign", "minisig", "p7s", "sigstore", "prov", "sf"];
const RECORDED_EXTENSIONS: &[&str] = &[
    "golden", "approved", "received", "verified", "expected", "expect", "stdout", "stderr", "snap",
    "ambr", "har", "cassette", "saz",
];
const RECORDED_FOLDERS: &[&str] = &[
    "__snapshots__",
    "__recordings__",
    "cassettes",
    "vcr_cassettes",
];
const GOLDEN_FOLDERS: &[&str] = &["golden", "goldens", "snapshots", "recordings", "expected"];
const TEST_FOLDERS: &[&str] = &["test", "tests", "spec", "specs", "testing", "__tests__"];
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
const LOCK_NAMES: &[&str] = &[
    "package.resolved",
    "cartfile.resolved",
    "packages.lock.json",
    "verification-metadata.xml",
    "cabal.project.freeze",
    "chart.lock",
    "stack.yaml.lock",
];

fn named(rel: &str) -> Option<Keep> {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    let inner = name
        .rsplit_once('.')
        .and_then(|(stem, _)| stem.rsplit_once('.'))
        .map_or("", |(_, inner)| inner);
    if crate::engine::is_encrypted(&name) {
        return Some(Keep::Encrypted);
    }
    if SIGNATURE_EXTENSIONS.contains(&ext) || name.ends_with(".sigstore.json") {
        return Some(Keep::Signed);
    }
    if KEY_EXTENSIONS.contains(&ext)
        || matches!(
            name.as_str(),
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
    {
        return Some(Keep::Key);
    }
    if listed::DIGESTS.contains(&ext) || listed::is_list(&name) {
        return Some(Keep::Checksums);
    }
    if ext == "lock" || ext == "lockfile" || LOCK_NAMES.contains(&name.as_str()) {
        return Some(Keep::Lock);
    }
    if matches!(
        name.as_str(),
        ".netrc" | "_netrc" | ".pgpass" | ".htpasswd" | ".htdigest" | ".my.cnf" | ".pypirc"
    ) || is_dotenv(&name)
    {
        return Some(Keep::Credentials);
    }
    if matches!(ext, "patch" | "diff" | "rej") {
        return Some(Keep::Patch);
    }
    if matches!(ext, "eml" | "mbox" | "mbx") {
        return Some(Keep::Mail);
    }
    if RECORDED_EXTENSIONS.contains(&ext)
        || inner == "golden"
        || matches!(inner, "approved" | "received" | "verified") && !Lang::detect(rel).is_code()
    {
        return Some(Keep::Recorded);
    }
    let loud = rel
        .rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with(|c: char| c.is_ascii_uppercase()));
    is_licence(&name, ext, loud).then_some(Keep::Licence)
}

fn is_dotenv(name: &str) -> bool {
    let shared = ["example", "sample", "template", "dist", "defaults"];
    name.strip_prefix(".env").is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix('.')
                .is_some_and(|kind| !shared.iter().any(|word| kind.ends_with(word)))
    })
}

fn is_licence(name: &str, ext: &str, loud: bool) -> bool {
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
    let stem = name.strip_suffix(ext).unwrap_or(name).trim_end_matches('.');
    let known = NAMES.iter().any(|known| {
        name.strip_prefix(known).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with('.') || loud && rest.starts_with(['-', '_'])
        }) || stem
            .strip_suffix(known)
            .is_some_and(|rest| rest.ends_with(['.', '-', '_']))
    });
    known && (Lang::detect(name) == Lang::Text || matches!(ext, "md" | "markdown" | "html" | "htm"))
}

fn inside_project(rel: &str) -> &str {
    let path = Path::new(rel);
    if !path.is_absolute() {
        return rel;
    }
    path.ancestors()
        .skip(1)
        .find(|dir| dir.join(".git").exists())
        .and_then(Path::to_str)
        .and_then(|dir| rel.strip_prefix(dir))
        .map_or_else(
            || rel.rsplit('/').next().unwrap_or(rel),
            |rel| rel.trim_start_matches('/'),
        )
}

fn placed(rel: &str) -> Option<Keep> {
    let above = ABOVE.get().map_or("", String::as_str);
    let rel = match inside_project(rel) {
        inside if above.is_empty() || Path::new(rel).is_absolute() => Cow::Borrowed(inside),
        inside => Cow::Owned(format!("{above}/{inside}")),
    };
    let (folders, name) = rel.rsplit_once('/')?;
    let folders: Vec<&str> = folders.split('/').collect();
    let within = |names: &[&str]| {
        folders
            .iter()
            .any(|folder| names.iter().any(|name| folder.eq_ignore_ascii_case(name)))
    };
    if within(RECORDED_FOLDERS) {
        return Some(Keep::Recorded);
    }
    if folders.last() == Some(&"LICENSES") {
        return Some(Keep::Licence);
    }
    if is_migration(&folders, name) {
        return Some(Keep::Migration);
    }
    let data = within(DATA_FOLDERS);
    let tested = data || within(TEST_FOLDERS);
    if tested && within(GOLDEN_FOLDERS) {
        return Some(Keep::Recorded);
    }
    data.then_some(Keep::TestData)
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
        folder.contains("migration") || folder == "migrate" || folder == "drizzle"
    });
    versioned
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
    Regex::new(r#"(?m)^[ \t]*"?(?:sops_)?(?:lastmodified|mac)"?[ \t]*[:=][ \t]*"?ENC\[AES256_GCM,"#)
        .ok()
});
const SHORTEST_DIGEST: usize = 32;

static OWN_HASH: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?im)^\s*(?://|/?\*|#|--|;|<!--|%).*(?:SignedSource<<|\b(?:sha-?(?:1|256|512)|md5|checksum|hash|signature|digest)\b[\t -/:-@\[-^`{-~]{1,6}(?:sha[0-9]+[:-])?[0-9a-f]{32,}\b)",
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

fn holds(text: &str, needle: &str) -> bool {
    memchr::memmem::find(text.as_bytes(), needle.as_bytes()).is_some()
}

fn marked(rel: &str, text: &str) -> Option<Keep> {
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
    if start.starts_with("version https://git-lfs.github.com/spec/") {
        return Some(Keep::Pointer);
    }
    let lang = Lang::detect(rel);
    let may_be_signed = matches!(lang, Lang::PowerShell | Lang::JavaScript) || !lang.is_code();
    let has_block = |line: &str| {
        let line = line.trim();
        let words = line.split_once(" Begin signature block");
        words.is_some_and(|(mark, rest)| {
            mark.len() <= 12 && mark.contains("SIG") && matches!(rest, "" | " -->" | " */")
        })
    };
    if start.starts_with("-----BEGIN PGP SIGNED MESSAGE-----")
        || may_be_signed && holds(text, "Begin signature block") && text.lines().any(has_block)
    {
        return Some(Keep::Signed);
    }
    let prose = lang == Lang::Markdown || has_prose_extension(rel);
    if !prose && holds(text, "ENC[AES256_GCM,") && matches(&SOPS_MAC, text) {
        return Some(Keep::Encrypted);
    }
    if matches!(lang, Lang::Html | Lang::Text)
        && holds(text, "http://www.w3.org/2000/09/xmldsig#")
        && holds(text, "SignatureValue")
        || lang == Lang::Json
            && holds(text, "\"signatures\"")
            && holds(text, "\"signed\"")
            && holds(text, "\"keyid\"")
    {
        return Some(Keep::Signed);
    }
    let head = head(text);
    if holds_own_hash(head, lang, rel) {
        return Some(Keep::Hashed);
    }
    if lang == Lang::Text && !prose && listed::is_checksum_list(text) {
        return Some(Keep::Checksums);
    }
    if lang == Lang::Sql && holds(head, "--liquibase formatted") || {
        matches!(lang, Lang::Yaml | Lang::Json | Lang::Html) && holds(head, "databaseChangeLog")
    } {
        return Some(Keep::Migration);
    }
    if lang == Lang::Text && !prose {
        if holds(text, "\n+++ ") && matches(&PATCH, text) {
            return Some(Keep::Patch);
        }
        let has_header = ["Message-ID: ", "MIME-Version: ", "Received: "];
        if has_header.iter().any(|name| holds(head, name)) && matches(&MAIL, head) {
            return Some(Keep::Mail);
        }
    }
    let lower = head.to_ascii_lowercase();
    let may_name_one = holds(&lower, "generated") || holds(&lower, "do not");
    let names_a_generator = may_name_one
        && lower
            .lines()
            .any(|line| !line.contains(['"', '`']) && says_generated(line));
    (!prose && names_a_generator).then_some(Keep::Generated)
}

fn phrase(line: &str, words: &str) -> Option<(usize, usize)> {
    let at = line.find(words)?;
    let end = at + words.len();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let before = line.get(..at).unwrap_or("");
    let after = line.get(end..).unwrap_or("");
    (!before.ends_with(is_word) && !after.starts_with(is_word)).then_some((at, end))
}

fn says_generated(line: &str) -> bool {
    const PHRASES: &[&str] = &["@generated", "code generated by", "autogenerated by"];
    const HOW: &[&str] = &["generated", "manually", "by hand", "directly"];
    const WHAT: &[&str] = &["code", "file", "automatically", "auto", "auto-"];
    let warning = ["do not edit", "do not modify"]
        .iter()
        .find_map(|words| phrase(line, words));
    let Some((_, made)) = line
        .find("generated")
        .map(|at| (at, at + "generated".len()))
    else {
        return warning.is_some_and(|(_, end)| {
            let rest = line.get(end..).unwrap_or("");
            HOW.iter()
                .any(|how| rest.find(how).is_some_and(|at| at <= 40))
        });
    };
    let maker = line.get(..made - "generated".len()).unwrap_or("");
    let maker = maker.strip_suffix(' ').unwrap_or(maker);
    let is_made = WHAT.iter().any(|what| maker.ends_with(what));
    let subject = ["automatically", "auto"]
        .iter()
        .find_map(|word| maker.trim_end_matches('-').strip_suffix(word))
        .unwrap_or(maker)
        .trim_end();
    PHRASES.iter().any(|words| phrase(line, words).is_some())
        || warning.is_some_and(|(at, end)| {
            let rest = line.get(end..).unwrap_or("");
            is_made && made <= at
                || HOW
                    .iter()
                    .any(|how| rest.find(how).is_some_and(|at| at <= 40))
        })
        || ["this file is", "this file was"]
            .iter()
            .any(|words| subject.ends_with(words))
}

pub(crate) fn has_prose_extension(rel: &str) -> bool {
    Path::new(rel).extension().is_some_and(|ext| {
        ["txt", "rst", "adoc", "asciidoc", "org", "tex"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

fn holds_long_hex(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_hex = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_hexdigit);
    (SHORTEST_DIGEST - 1..bytes.len())
        .step_by(SHORTEST_DIGEST)
        .any(|at| {
            let before = (0..=at).rev().take_while(|at| is_hex(*at)).count();
            let after = (at + 1..bytes.len()).take_while(|at| is_hex(*at));
            before > 0 && before + after.take(SHORTEST_DIGEST).count() >= SHORTEST_DIGEST
        })
}

fn holds_own_hash(head: &str, lang: Lang, rel: &str) -> bool {
    if !holds_long_hex(head) && !holds(head, "SignedSource<<") {
        return false;
    }
    let dashes = lang == Lang::Sql
        || Path::new(rel)
            .extension()
            .is_some_and(|ext| ext == "lua" || ext == "hs");
    OWN_HASH
        .iter()
        .flat_map(|re| re.find_iter(head))
        .any(|found| {
            let line = found.as_str().trim_start().to_ascii_lowercase();
            let about_git = ["commit", "revision", "upstream", "git"]
                .iter()
                .any(|word| line.contains(word));
            !about_git && (dashes || !line.starts_with("--"))
        })
}

fn head(text: &str) -> &str {
    let mut end = text.len().min(HEAD);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let cut = text.get(..end).unwrap_or(text);
    memchr::memchr_iter(b'\n', cut.as_bytes())
        .nth(HEAD_LINES)
        .and_then(|at| cut.get(..at))
        .unwrap_or(cut)
}

fn summary(kept: &[(Keep, String)]) -> Vec<String> {
    const SHOWN: usize = 3;
    kept.chunk_by(|a, b| a.0 == b.0)
        .filter_map(|group| {
            let (keep, _) = group.first()?;
            let names: Vec<&str> = group
                .iter()
                .take(SHOWN)
                .map(|(_, path)| path.as_str())
                .collect();
            let more = group.len().saturating_sub(SHOWN);
            let more = if more == 0 {
                String::new()
            } else {
                format!(" and {more} more")
            };
            Some(format!(
                "not changed, because they are {}: {}{more}",
                keep.why(),
                names.join(", ")
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests;
