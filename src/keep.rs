mod listed;
mod literals;
mod spans;

use std::cell::LazyCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use regex::Regex;

use crate::diagnostic::Finding;
use crate::engine::relative;
use crate::lang::Lang;
pub(crate) use listed::beside;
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
    pub(crate) const fn why(self) -> &'static str {
        match self {
            Self::Encrypted => "encrypted",
            Self::Signed => "signed",
            Self::Listed => "listed in a checksum file",
            Self::Hashed => "holding a hash of their own content",
            Self::Checksums => "checksum files",
            Self::Pointer => "Git LFS pointers",
            Self::Key => "keys or certificates",
            Self::Credentials => "credentials",
            Self::Lock => "lockfiles",
            Self::Migration => "database migrations, which are compared by checksum",
            Self::Patch => "patches",
            Self::Recorded => "recorded output",
            Self::Mail => "mail messages",
            Self::Generated => "generated",
            Self::Licence => "licence texts",
            Self::TestData => "test data",
        }
    }

    pub(crate) const fn allows_layout(self) -> bool {
        matches!(self, Self::Generated | Self::Licence | Self::TestData)
    }

    const fn one(self) -> &'static str {
        match self {
            Self::Encrypted => "an encrypted file",
            Self::Signed => "a signed file",
            Self::Listed => "a file listed in a checksum file",
            Self::Hashed => "a file that holds a hash of its own content",
            Self::Checksums => "a checksum file",
            Self::Pointer => "a Git LFS pointer",
            Self::Key => "a key or certificate",
            Self::Credentials => "a file with credentials",
            Self::Lock => "a lockfile",
            Self::Migration => "a database migration, which is compared by checksum",
            Self::Patch => "a patch",
            Self::Recorded => "recorded output",
            Self::Mail => "a mail message",
            Self::Generated => "a generated file",
            Self::Licence => "a licence text",
            Self::TestData => "test data",
        }
    }

    pub(crate) fn note(self) -> String {
        format!("not fixed: {}", self.one())
    }
}

pub(crate) const VALUE: &str = "not fixed: part of a value";
pub(crate) const OPAQUE: &str = "not fixed: encoded text";

pub(crate) fn by_itself(rel: &str, text: &str) -> Option<Keep> {
    named(rel)
        .or_else(|| marked(rel, text))
        .or_else(|| placed(rel))
}

pub(crate) fn whole(path: &Path, rel: &str, text: &str) -> Option<Keep> {
    by_itself(rel, text)
        .filter(|keep| !keep.allows_layout())
        .or_else(|| beside(path))
        .or_else(|| by_itself(rel, text))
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
            None if spans.opaque(fix.start, fix.end) => OPAQUE,
            None => continue,
        };
        **finding = std::mem::replace(*finding, Finding::new(0, 0, "")).without_fix(reason);
    }
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static LEFT: Mutex<BTreeSet<(Keep, String)>> = Mutex::new(BTreeSet::new());

pub(crate) fn start(root: &Path) {
    drop(ROOT.set(root.to_path_buf()));
    rasp_write::keep_with(leaves_alone);
}

pub(crate) fn leaves_alone(path: &Path, text: &str, change: Change) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let rel = ROOT.get().map_or_else(
        || crate::skipped::shown(&path),
        |root| relative(root, &path),
    );
    let keep =
        whole(&path, &rel, text).filter(|keep| change == Change::Content || !keep.allows_layout());
    if let Some(keep) = keep {
        _ = LEFT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((keep, rel));
    }
    keep.is_some()
}

pub(crate) fn take_notes() -> Vec<String> {
    let left = std::mem::take(&mut *LEFT.lock().unwrap_or_else(PoisonError::into_inner));
    summary(&left.into_iter().collect::<Vec<_>>())
}

const KEY_EXTENSIONS: &[&str] = &[
    "pem", "crt", "cer", "csr", "crl", "key", "pub", "ppk", "asc", "p7b", "p7m", "p8", "ovpn",
];
const SIGNATURE_EXTENSIONS: &[&str] = &["sig", "sign", "minisig", "p7s", "sigstore", "prov", "sf"];
const CHECKSUM_EXTENSIONS: &[&str] = &[
    "md5",
    "md5sum",
    "sha1",
    "sha1sum",
    "sha224",
    "sha256",
    "sha256sum",
    "sha384",
    "sha512",
    "sha512sum",
    "b2sum",
    "b3sum",
    "blake3",
    "sum",
    "hash",
];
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
    if CHECKSUM_EXTENSIONS.contains(&ext) || listed::is_list(&name) {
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
        || matches!(inner, "golden" | "approved" | "received" | "verified")
    {
        return Some(Keep::Recorded);
    }
    is_licence(&name, ext).then_some(Keep::Licence)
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

fn is_licence(name: &str, ext: &str) -> bool {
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
        name.strip_prefix(known)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-', '_']))
            || stem
                .strip_suffix(known)
                .is_some_and(|rest| rest.ends_with(['.', '-', '_']))
    });
    known && Lang::detect(name) == Lang::Text
        || known && matches!(ext, "md" | "markdown" | "html" | "htm")
}

fn placed(rel: &str) -> Option<Keep> {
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
static OWN_HASH: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?im)^\s*(?://|/?\*|#|--|;|<!--|%|').*(?:SignedSource<<|\b(?:sha-?(?:1|256|512)|md5|checksum|hash|signature|digest)\b\W{1,6}(?:sha\d+[:-])?[0-9a-f]{32,128}\b)",
    )
    .ok()
});
static GENERATED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)@generated\b|\bdo not (?:edit|modify)\b.{0,40}(?:generated|manually|by hand|directly)|\b(?:code|file|automatically|auto-?) ?generated\b.{0,120}\bdo not (?:edit|modify)\b|\b(?:this file (?:is|was) (?:auto(?:matically)?[- ]?)?generated|code generated by|autogenerated by)\b",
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
    if start.starts_with("$ANSIBLE_VAULT;")
        || start.starts_with("age-encryption.org/")
        || start.starts_with("-----BEGIN AGE ENCRYPTED FILE-----")
        || start.starts_with("-----BEGIN PGP MESSAGE-----")
    {
        return Some(Keep::Encrypted);
    }
    if start.starts_with("version https://git-lfs.github.com/spec/") {
        return Some(Keep::Pointer);
    }
    if start.starts_with("-----BEGIN PGP SIGNED MESSAGE-----") {
        return Some(Keep::Signed);
    }
    let lang = Lang::detect(rel);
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
    if matches(&OWN_HASH, head) {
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
        if matches(&PATCH, text) {
            return Some(Keep::Patch);
        }
        if matches(&MAIL, head) {
            return Some(Keep::Mail);
        }
    }
    let names_a_generator = head.lines().any(|line| {
        !line.contains(['"', '`']) && GENERATED.as_ref().is_some_and(|re| re.is_match(line))
    });
    (!prose && names_a_generator).then_some(Keep::Generated)
}

pub(crate) fn has_prose_extension(rel: &str) -> bool {
    Path::new(rel).extension().is_some_and(|ext| {
        ["txt", "rst", "adoc", "asciidoc", "org", "tex"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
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
