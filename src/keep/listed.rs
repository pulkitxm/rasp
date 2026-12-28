use std::borrow::Cow;
use std::cell::LazyCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use regex::Regex;
use rustc_hash::FxHashMap;
use serde_json::Value;

use super::Keep;
use crate::engine::{absolute, split};

const LARGEST_LIST: u64 = 256 << 20;
const DEPTH_WITHOUT_GIT: usize = 4;
const SIGNATURES: &[&str] = &[
    "asc",
    "sig",
    "sign",
    "signature",
    "minisig",
    "p7",
    "p7s",
    "sigstore",
    "gpg",
    "jws",
    "tsr",
];
const OFTEN_IGNORED: &[&str] = &[
    "dist",
    "build",
    "out",
    "target",
    "release",
    "releases",
    "checksums",
    "artifacts",
];
const SFV: &str = "sfv";
const DIGEST_LENGTHS: &[usize] = &[32, 40, 56, 64, 96, 128];
const NAME_KEYS: &[&str] = &["name", "path", "file", "filename", "fileName", "file_name"];
const VAGUE_DIGESTS: &[&str] = &["digest", "digests", "hash", "sum"];
const SIGSTORE: &[&str] = &[
    ".sigstore.json",
    ".SIGSTORE.JSON",
    ".cosign.bundle",
    ".intoto.jsonl",
];
pub(super) const DIGESTS: &[&str] = &[
    "md5",
    "md5sum",
    "sha1",
    "sha1sum",
    "sha224",
    "sha224sum",
    "sha256",
    "sha256sum",
    "sha384",
    "sha384sum",
    "sha512",
    "sha512sum",
    "b2",
    "b2sum",
    "b3",
    "b3sum",
    "blake2",
    "blake3",
    "digest",
    "digests",
    "hash",
    "sum",
];

static SOURCES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*source\w*\+?=(?:\([^)]*\)|"[^"]*"|'[^']*'|\S+)"#).ok());

type Notable = (PathBuf, Vec<String>);
type ByFolder<T> = FxHashMap<OsString, T>;

#[derive(Debug, Default)]
pub(crate) struct Walked {
    pub(crate) folders: Vec<Notable>,
    pub(crate) is_whole: bool,
}

#[derive(Debug)]
struct Digests {
    known: HashMap<usize, HashSet<String>>,
    is_foreign: bool,
}

#[derive(Debug, Default)]
struct Names {
    here: HashSet<String>,
    elsewhere: HashSet<String>,
}

#[derive(Debug)]
struct List {
    path: PathBuf,
    dir: PathBuf,
    names: Names,
    nearby: Names,
    digests: OnceLock<Digests>,
}

#[derive(Debug, Default)]
struct Lists {
    lists: Vec<List>,
    by_path: Vec<(u64, usize)>,
}

#[derive(Debug, Default)]
struct Folder {
    lists: Lists,
    signed: HashSet<String>,
    summed: HashSet<String>,
    top: bool,
}

#[derive(Debug)]
struct Node {
    dir: PathBuf,
    own: Folder,
    up: Option<Arc<Self>>,
    in_git: bool,
    above: usize,
    project: OnceLock<Option<Arc<Lists>>>,
}

#[derive(Debug, Default)]
struct Known {
    fresh: Vec<Vec<Notable>>,
    walked: ByFolder<Vec<String>>,
    whole: HashSet<PathBuf>,
    real: ByFolder<Option<PathBuf>>,
    nodes: ByFolder<Arc<Node>>,
}

type Projects = HashMap<PathBuf, Arc<Lists>>;

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
static PROJECTS: LazyLock<Mutex<Projects>> = LazyLock::new(Mutex::default);

impl Known {
    fn walked(&mut self, dir: &Path) -> Option<&Vec<String>> {
        let fresh = std::mem::take(&mut self.fresh);
        self.walked.reserve(fresh.iter().map(Vec::len).sum());
        let fresh = fresh.into_iter().flatten();
        self.walked
            .extend(fresh.map(|(dir, notable)| (dir.into_os_string(), notable)));
        self.walked.get(dir.as_os_str())
    }
}

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn projects() -> MutexGuard<'static, Projects> {
    PROJECTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn walked(walked: Walked) {
    let start = |folders: &Vec<Notable>| folders.first().map(|(dir, _)| dir.clone());
    let new = start(&walked.folders);
    let mut known = known();
    if walked.is_whole {
        known.whole.extend(new.clone());
    }
    let is_known_whole = new
        .as_ref()
        .is_some_and(|start| known.whole.contains(start));
    if walked.is_whole || !is_known_whole {
        known.fresh.retain(|folders| start(folders) != new);
    }
    known.fresh.push(walked.folders);
}

pub(crate) fn looked_into() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let folders: Vec<PathBuf> = {
        let mut known = known();
        _ = known.walked(Path::new(""));
        let ignored = |name: &&String| is_often_ignored(name.as_bytes());
        known
            .walked
            .iter()
            .flat_map(|(dir, names)| {
                let below = names.iter().filter(ignored);
                below.map(|name| Path::new(dir).join(name))
            })
            .filter(|dir| dir.is_dir())
            .collect()
    };
    let lists = folders
        .iter()
        .flat_map(|dir| {
            entries_of(dir)
                .filter(|name| may_list_files(name))
                .map(|name| dir.join(name))
        })
        .collect();
    (folders, lists)
}

pub(super) fn forget() {
    *known() = Known::default();
    projects().clear();
}

impl List {
    fn has(&self, file: &Path) -> bool {
        self.names(&self.names, file, false) || self.names(&self.nearby, file, true)
    }

    fn names(&self, names: &Names, file: &Path, is_guess: bool) -> bool {
        if names.elsewhere.contains(&slashed(file)) {
            return !is_guess || self.may_describe(file);
        }
        let anchors = self.dir.ancestors().take(DEPTH_WITHOUT_GIT);
        anchors.enumerate().any(|(above, anchor)| {
            let Ok(rel) = file.strip_prefix(anchor) else {
                return false;
            };
            let nearer = || self.dir.ancestors().take(above);
            names.here.contains(&slashed(rel))
                && !nearer().any(|dir| dir.join(rel).exists())
                && (above == 0 && !is_guess || self.may_describe(file))
        })
    }

    fn may_describe(&self, file: &Path) -> bool {
        let name = self.path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().to_ascii_lowercase();
        let name = name.replace("sha384", "");
        if ["b2", "b3", "blake", "sha3"]
            .iter()
            .any(|kind| name.contains(kind))
        {
            return true;
        }
        let digests = self.digests.get_or_init(|| digests_in(&self.path));
        if digests.is_foreign || digests.known.is_empty() {
            return true;
        }
        let Ok(file) = rasp_write::read_disk(file) else {
            return true;
        };
        let unix = String::from_utf8_lossy(&file).replace("\r\n", "\n");
        digests.known.iter().any(|(length, known)| {
            let holds =
                |bytes: &[u8]| known.contains(super::own_hash::sum(*length, bytes).as_str());
            holds(&file) || holds(unix.as_bytes())
        })
    }

    fn hashes(&self, at: usize) -> impl Iterator<Item = (u64, usize)> {
        let anchors = self.dir.ancestors().take(DEPTH_WITHOUT_GIT);
        let below = anchors.flat_map(|anchor| {
            let anchor = slashed(anchor).trim_end_matches('/').to_owned();
            let here = self.names.here.iter().chain(&self.nearby.here);
            here.map(move |name| hash_of(&anchor, name))
        });
        let elsewhere = self.names.elsewhere.iter();
        let elsewhere = elsewhere.chain(&self.nearby.elsewhere);
        let elsewhere = elsewhere.map(|name| twox_hash::XxHash3_64::oneshot(name.as_bytes()));
        below.chain(elsewhere).map(move |hash| (hash, at))
    }
}

fn names_a_foreign_hash(text: &str) -> bool {
    FOREIGN.as_ref().is_some_and(|kinds| kinds.is_match(text))
}

fn digests_in(list: &Path) -> Digests {
    let text = contents(list).map_or_default(|bytes| text_of(&bytes).into_owned());
    let mut known: HashMap<usize, HashSet<String>> = HashMap::new();
    let mut add = |digest: String| {
        if DIGEST_LENGTHS.contains(&digest.len()) {
            _ = known.entry(digest.len()).or_default().insert(digest);
        }
    };
    if let Some(encoded) = ENCODED.as_ref() {
        for found in encoded
            .captures_iter(&text)
            .filter_map(|found| found.get(1))
        {
            let digest = found.as_str().replace('-', "+").replace('_', "/");
            if let Ok(bytes) = STANDARD_NO_PAD.decode(digest) {
                add(crate::output::hex(&bytes));
            }
        }
    }
    let text = text.to_ascii_lowercase();
    for word in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if is_hex(word) {
            add(word.to_owned());
        }
    }
    let is_foreign = names_a_foreign_hash(&text);
    Digests { known, is_foreign }
}

fn is_signature(path: &Path) -> bool {
    let mut start = Vec::new();
    if path.is_file() {
        drop(rasp_write::once_let_go(path, || {
            start.clear();
            std::fs::File::open(path)?
                .take(4096)
                .read_to_end(&mut start)
        }));
    }
    let holds = |words: &[u8]| memchr::memmem::find(&start, words).is_some();
    let is_encrypted = matches!(start.first(), Some(0x84..=0x87 | 0x8c..=0x8f | 0xc1 | 0xc3));
    !is_encrypted
        && !holds(b"-----BEGIN PGP MESSAGE")
        && !holds(b"-----BEGIN PGP PUBLIC KEY")
        && !holds(b"-----BEGIN PGP PRIVATE KEY")
}

fn plain(path: &Path) -> Option<PathBuf> {
    let path = absolute(path).ok()?;
    Some(dunce::simplified(&path).to_path_buf())
}

fn slashed(path: &Path) -> String {
    crate::slash::path(path)
}

fn from_list(dir: &Path, name: &str) -> String {
    let mut path = PathBuf::new();
    for part in dir.join(name).components() {
        match part {
            Component::ParentDir => drop(path.pop()),
            Component::CurDir => {}
            part => path.push(part),
        }
    }
    slashed(&path)
}

impl Folder {
    fn add(&mut self, dir: &Path, name: &str) {
        self.top |= name == ".git";
        if is_of_go(name) {
            return;
        }
        let Some((stem, ext)) = name.rsplit_once('.') else {
            return;
        };
        let is_one =
            |known: &&str| ext == *known || ext.len() == known.len() && ext == known.to_uppercase();
        if DIGESTS.iter().any(is_one) {
            if !VAGUE_DIGESTS.iter().any(is_one) || holds_a_digest(&dir.join(name)) {
                _ = self.summed.insert(stem.to_owned());
            }
        } else if SIGNATURES.iter().any(is_one) {
            let may_encrypt = ["asc", "gpg"].iter().any(is_one);
            if !may_encrypt || is_signature(&dir.join(name)) {
                _ = self.signed.insert(stem.to_owned());
            }
        } else if let Some(stem) = SIGSTORE.iter().find_map(|end| name.strip_suffix(end)) {
            _ = self.signed.insert(stem.to_owned());
        }
    }
}

static VARIABLE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?m)^([A-Za-z_]\w*)=["']?([^"'\s()$`]+)["']?[ \t]*$"#).ok());

static LIST_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^(?:
            .*(?:md5|sha[0-9]*|b2|b3|blake[23]|ck)sums?[0-9]*(?:[._-].*)?(?:\.txt|\.asc)?
            | .*checksums?(?:[._-].*)?(?:\.(?:txt|json|ya?ml|toml|xml|csv|sha256|md5))?
            | (?:sha[0-9]+|md5|hashes)\.txt
            | (?:tag)?manifest-(?:md5|sha[0-9]+)\.txt
            | manifest\.(?:md5|sha[0-9]+|txt)
            | (?-i:FILES|MANIFEST)\.json
            | .*\.spdx\.json
        )$",
    )
    .ok()
});

static FOREIGN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        "(?:^|[^0-9a-z])(?:blake[23]?[bs]?|b[23](?:sum)?|sha3|ripemd|rmd|whirlpool|streebog|sm3)(?:[-_]?[0-9]+)?[\"']?[ \t]*[:=>][ \t]*[\"']?[0-9a-f]{40}|(?:^|[^0-9a-z])h1:[0-9a-z+/]{43}=|(?:blake|sha3|ripemd|rmd|whirlpool|streebog|sm3)[0-9a-z/_-]*[ \t]*\\([^\n]*\\)[ \t]*=[ \t]*[0-9a-f]{40}|(?:blake|b[23]sum|sha3-|sha3_)[0-9a-z_-]*[-:=(> \t]+[\"']?[0-9a-f]{40}",
    )
    .ok()
});

static ENCODED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("sha(?:256|384|512)[=-]([0-9A-Za-z+/_-]{43,86})").ok());

static DIGEST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("(?:^|[^0-9A-Za-z])(?:[0-9a-f]{128}|[0-9a-f]{96}|[0-9a-f]{64}|[0-9a-f]{56}|[0-9a-f]{40}|[0-9a-f]{32}|[0-9A-F]{128}|[0-9A-F]{96}|[0-9A-F]{64}|[0-9A-F]{56}|[0-9A-F]{40}|[0-9A-F]{32}|h1:[0-9A-Za-z+/]{43}=|sha256[=-][0-9A-Za-z+/_-]{43}|sha384[=-][0-9A-Za-z+/_-]{64}|sha512[=-][0-9A-Za-z+/_-]{86})(?:$|[^0-9A-Za-z])|\\) = [0-9A-Za-z+/]{27,86}=").ok()
});

pub(super) fn is_index(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    is_an_index(name.as_bytes(), ext.as_bytes())
}

const fn is_an_index(name: &[u8], ext: &[u8]) -> bool {
    match ext {
        b"dsc" | b"changes" | b"buildinfo" => true,
        b"json" => matches!(
            name,
            b"hashes.json" | b"integrity.json" | b".signatures.json" | b"entry.json"
        ),
        b"" => matches!(
            name,
            b"MD5" | b"SHA1" | b"SHA256" | b"SHA512" | b"SIGNATURE" | b"MANIFEST"
        ),
        _ => false,
    }
}

pub(super) fn is_list(name: &str) -> bool {
    may_be_a_list(name.as_bytes())
        && LIST_NAME.as_ref().is_some_and(|re| re.is_match(name))
        && !has_code_extension(name)
}

fn may_be_a_list(name: &[u8]) -> bool {
    let after = |word: &[u8]| {
        let (start, rest) = name.split_at_checked(word.len())?;
        start.eq_ignore_ascii_case(word).then_some(rest)
    };
    let starts = |word: &[u8]| after(word).is_some();
    let names_a_kind = |word: &[u8]| {
        let kind = after(word);
        kind.is_some_and(|kind| {
            matches!(
                kind,
                [b'.' | b'-', b'm' | b'M' | b's' | b'S' | b't' | b'T', ..]
            )
        })
    };
    let is_sum = |at: usize| {
        let around = at.checked_sub(2).and_then(|from| name.get(from..from + 4));
        around.is_some_and(|word| {
            matches!(word, [b'0'..=b'9' | b'a' | b'A' | b'k' | b'K', sum @ ..] if sum.eq_ignore_ascii_case(b"sum"))
        })
    };
    let is_named = match name {
        b"FILES.json" | b"MANIFEST.json" => true,
        [b'm' | b'M', ..] if names_a_kind(b"manifest") => true,
        [b't' | b'T', ..] if names_a_kind(b"tagmanifest") => true,
        [
            b's' | b'S' | b'h' | b'H' | b'm' | b'M',
            ..,
            b'.',
            b't' | b'T',
            b'x' | b'X',
            b't' | b'T',
        ] => starts(b"sha") || starts(b"hashes.") || starts(b"md5."),
        _ => name.ends_with(b".spdx.json"),
    };
    let mut bytes = name.iter().enumerate();
    is_named || bytes.any(|(at, byte)| matches!(byte, b'u' | b'U') && is_sum(at))
}

pub(super) const fn is_common_code(ext: &[u8]) -> bool {
    matches!(
        ext,
        b"ts"
            | b"tsx"
            | b"js"
            | b"jsx"
            | b"mjs"
            | b"cjs"
            | b"py"
            | b"rs"
            | b"go"
            | b"java"
            | b"kt"
            | b"rb"
            | b"php"
            | b"c"
            | b"h"
            | b"cc"
            | b"cpp"
            | b"hpp"
            | b"cs"
            | b"swift"
            | b"css"
            | b"html"
            | b"vue"
    )
}

fn is_often_ignored(name: &[u8]) -> bool {
    OFTEN_IGNORED
        .iter()
        .any(|known| known.as_bytes().eq_ignore_ascii_case(name))
}

pub(crate) fn speaks_of_others(name: &[u8]) -> bool {
    is_notable(name) && !is_often_ignored(name) && name != b".git"
}

#[cfg(unix)]
pub(crate) fn often_ignored_in(dir: &Path, name: &[u8]) -> Option<(PathBuf, Vec<PathBuf>)> {
    if !is_often_ignored(name) {
        return None;
    }
    let below = dir.join(str::from_utf8(name).ok()?);
    let lists = entries_of(&below)
        .filter(|name| may_list_files(name))
        .map(|name| below.join(name))
        .collect();
    below.is_dir().then_some((below, lists))
}

pub(crate) fn is_notable(name: &[u8]) -> bool {
    let dot = name.iter().rposition(|byte| *byte == b'.');
    let ext = dot.and_then(|dot| name.get(dot + 1..)).unwrap_or(&[]);
    if is_common_code(ext) {
        return false;
    }
    let is_sigstore = || {
        let mut ends = SIGSTORE.iter();
        ends.any(|end| name.ends_with(end.as_bytes()))
    };
    let known = match ext {
        [] => {
            matches!(name, b"PKGBUILD" | b"APKBUILD" | b"Manifest" | b"RECORD")
                || is_often_ignored(name)
        }
        b"git" => name == b".git",
        b"json" | b"JSON" => name == b".cargo-checksum.json" || is_sigstore(),
        b"dist-info" => true,
        b"bundle" | b"jsonl" => is_sigstore(),
        _ => is_a_digest_or_signature(ext),
    };
    known
        || is_an_index(name, ext)
        || may_be_a_list(name) && str::from_utf8(name).is_ok_and(is_list)
}

fn is_a_digest_or_signature(ext: &[u8]) -> bool {
    let mut lower = [0; 9];
    let Some(lower) = lower.get_mut(..ext.len()) else {
        return false;
    };
    lower.copy_from_slice(ext);
    lower.make_ascii_lowercase();
    matches!(
        &*lower,
        b"asc"
            | b"sig"
            | b"sign"
            | b"signature"
            | b"minisig"
            | b"p7"
            | b"p7s"
            | b"sigstore"
            | b"gpg"
            | b"jws"
            | b"tsr"
            | b"md5"
            | b"md5sum"
            | b"sha1"
            | b"sha1sum"
            | b"sha224"
            | b"sha224sum"
            | b"sha256"
            | b"sha256sum"
            | b"sha384"
            | b"sha384sum"
            | b"sha512"
            | b"sha512sum"
            | b"b2"
            | b"b2sum"
            | b"b3"
            | b"b3sum"
            | b"blake2"
            | b"blake3"
            | b"digest"
            | b"digests"
            | b"hash"
            | b"sum"
            | b"sfv"
    )
}

fn has_code_extension(name: &str) -> bool {
    let is_xml = || name.to_ascii_lowercase().ends_with(".xml");
    crate::lang::Lang::detect(name).is_code() && !is_xml()
}

fn is_of_go(name: &str) -> bool {
    matches!(name, "go.sum" | "go.work.sum")
}

fn may_list_files(name: &str) -> bool {
    if is_of_go(name) {
        return false;
    }
    is_list(name)
        || is_index(name)
        || matches!(
            name,
            "PKGBUILD" | "APKBUILD" | "Manifest" | "atlas.sum" | ".cargo-checksum.json" | "RECORD"
        )
        || has_extension(name, SFV)
        || Path::new(name)
            .extension()
            .is_some_and(|ext| DIGESTS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

fn holds_digest(text: &str) -> bool {
    DIGEST.as_ref().is_some_and(|digest| digest.is_match(text))
}

fn contents(path: &Path) -> Option<Vec<u8>> {
    let about = std::fs::metadata(path).ok()?;
    if !about.is_file() || about.len() > LARGEST_LIST {
        return None;
    }
    rasp_write::read_disk(path).ok()
}

fn holds_a_digest(path: &Path) -> bool {
    path.is_file() && contents(path).is_none_or(|bytes| holds_digest(&text_of(&bytes)))
}

pub(super) fn is_digest_file(ext: &str, text: &str) -> bool {
    ext == SFV || DIGESTS.contains(&ext) && (!VAGUE_DIGESTS.contains(&ext) || holds_digest(text))
}

pub(super) fn holds_a_list(text: &str) -> bool {
    if is_script(text) {
        return false;
    }
    if text.trim_start().starts_with(['{', '[']) {
        return holds_digest(text);
    }
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let (with, without): (Vec<&str>, Vec<&str>) =
        lines.take(50).partition(|line| holds_digest(line));
    !with.is_empty() && with.len() >= without.len()
}

fn is_script(text: &str) -> bool {
    text.starts_with("#!")
}

pub(super) fn is_checksum_list(text: &str) -> bool {
    let Some(digest) = DIGEST.as_ref() else {
        return false;
    };
    let mut lines = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .take(50)
        .peekable();
    lines.peek().is_some()
        && lines.all(|line| {
            let line = line.trim_end();
            digest.is_match(line) && line.split_whitespace().count() <= 4
        })
}

fn text_of(bytes: &[u8]) -> Cow<'_, str> {
    let wide = |from: fn([u8; 2]) -> u16| {
        let (pairs, _) = bytes.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().skip(1).map(|pair| from(*pair)).collect();
        Cow::Owned(String::from_utf16_lossy(&units))
    };
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest),
        _ => String::from_utf8_lossy(bytes),
    }
}

fn json_in(text: &str) -> Option<Value> {
    let text = match text.strip_prefix("-----BEGIN PGP SIGNED MESSAGE-----") {
        Some(rest) => {
            let (signed, _) = rest.split_once("-----BEGIN PGP SIGNATURE-----")?;
            signed.get(signed.find('{')?..)?
        }
        None => text,
    };
    let text = text.trim();
    text.starts_with(['{', '['])
        .then(|| serde_json::from_str(text).ok())
        .flatten()
}

fn is_digest(value: &Value) -> bool {
    value.as_str().is_some_and(holds_digest)
}

fn holds_a_digest_itself(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|map| map.values().any(is_digest))
}

fn names_in_json(value: &Value, found: &mut HashSet<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                names_in_json(item, found);
            }
        }
        Value::Object(map) => {
            let is_described = map.values().any(|value| {
                let items = value.as_array().into_iter().flatten();
                is_digest(value) || items.chain([value]).any(holds_a_digest_itself)
            });
            for (key, value) in map {
                if is_digest(value) || holds_a_digest_itself(value) {
                    _ = found.insert(key.clone());
                }
                if is_described && NAME_KEYS.contains(&key.as_str()) {
                    found.extend(value.as_str().map(str::to_owned));
                }
                names_in_json(value, found);
            }
        }
        _ => {}
    }
}

fn has_extension(name: &str, ext: &str) -> bool {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    end.eq_ignore_ascii_case(ext)
}

fn names_in_sfv(text: &str) -> HashSet<String> {
    let lines = text.lines().map(str::trim_end);
    lines
        .filter(|line| !line.starts_with(';'))
        .filter_map(|line| line.rsplit_once([' ', '\t']))
        .filter(|(_, sum)| sum.len() == 8 && is_hex(sum))
        .map(|(name, _)| name.trim_end().replace('\\', "/"))
        .collect()
}

fn sources_of(text: &str) -> String {
    let mut sources = String::new();
    for found in SOURCES.iter().flat_map(|re| re.find_iter(text)) {
        sources.push_str(found.as_str());
        sources.push('\n');
    }
    let set = VARIABLE.iter().flat_map(|re| re.captures_iter(text));
    let mut set: Vec<(&str, &str)> = set
        .filter_map(|found| Some((found.get(1)?.as_str(), found.get(2)?.as_str())))
        .collect();
    set.sort_by_key(|(name, _)| Reverse(name.len()));
    for (name, value) in set {
        sources = sources.replace(&format!("${{{name}}}"), value);
        sources = sources.replace(&format!("${name}"), value);
    }
    sources
}

const fn parts_names(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\'' | '(' | ')' | ',' | '=' | '*' | ':' | ';' | '|' | '`'
        )
}

fn starts_with_a_digest(line: &str) -> bool {
    let word = line.split([' ', '\t']).next().unwrap_or(line);
    word.len() < line.len() && word.len() >= 32 && is_hex(word)
}

fn names_nearby(text: &str) -> HashSet<String> {
    if json_in(text).is_some() {
        return HashSet::new();
    }
    let brackets = |c: char| matches!(c, '<' | '>' | '[' | ']' | '{' | '}');
    let parts = |c: char| parts_names(c) || brackets(c);
    let is_quote = |c: char| matches!(c, '"' | '\'' | '`');
    let quotes = |c: char| is_quote(c) || matches!(c, '<' | '>');
    let mut found = HashSet::new();
    let lines = text.lines().map(str::trim);
    for line in lines.filter(|line| !starts_with_a_digest(line)) {
        let bare = line.split_once(" #").map_or(line, |(bare, _)| bare);
        let bare = bare.trim_start_matches("- ").trim_end_matches([':', ',']);
        let around = <[&str; 2]>::from;
        let sides = [
            bare.split_once([':', '=']).map(around),
            bare.rsplit_once([':', '=']).map(around),
        ];
        let sides = sides.into_iter().flatten().flatten().chain([bare]);
        let sides = sides.map(|side| side.trim().trim_matches(is_quote));
        let fields = line.split([',', ';', '|', '\t']);
        let fields = fields.map(|field| field.trim().trim_matches(is_quote));
        let in_brackets = line
            .split_once('(')
            .and_then(|(_, rest)| rest.rsplit_once(')'))
            .map(|(name, _)| name);
        let is_digest = |word: &&str| {
            let digest = word.rsplit([':', '=']).next().unwrap_or(word);
            digest.len() >= 32 && is_hex(digest)
        };
        let digest = line.split_whitespace().find(is_digest);
        let beside = digest
            .and_then(|digest| line.split_once(digest))
            .into_iter()
            .flat_map(around)
            .map(str::trim);
        let names = line
            .split(parts)
            .chain(line.split(quotes))
            .chain(line.split('"'))
            .chain(sides)
            .chain(fields)
            .chain(in_brackets)
            .chain(beside);
        for name in names.filter(|name| !name.is_empty()) {
            if name.contains('\\') {
                _ = found.insert(name.replace("\\\\", "/").replace('\\', "/"));
            }
            if name.contains("&amp;") {
                _ = found.insert(name.replace("&amp;", "&"));
            }
            if !found.contains(name) {
                _ = found.insert(name.to_owned());
            }
        }
    }
    found
}

fn names_in(name: &str, text: &str) -> Option<HashSet<String>> {
    let digest = DIGEST.as_ref()?;
    let mut found = HashSet::new();
    if let Some(value) = json_in(text) {
        names_in_json(&value, &mut found);
        return Some(found);
    }
    let sources;
    let lines: Vec<&str> = if matches!(name, "PKGBUILD" | "APKBUILD") {
        sources = sources_of(text);
        sources.lines().collect()
    } else {
        text.lines().filter(|line| digest.is_match(line)).collect()
    };
    for line in lines {
        found.extend(line.split(parts_names).map(str::to_owned));
        let field = line.split([',', ';']).next().unwrap_or(line);
        if field.len() < line.len() {
            _ = found.insert(field.trim_matches('"').to_owned());
        }
        if let Some(name) = line.strip_prefix("AUX ") {
            let name = name.split(' ').next().unwrap_or(name);
            _ = found.insert(format!("files/{name}"));
        }
    }
    for name in text.lines().filter_map(named_on) {
        _ = found.insert(name.replace('\\', "/"));
        _ = found.insert(name.replace("\\\\", "\\"));
    }
    Some(found)
}

pub(super) fn is_an_entry(text: &str) -> bool {
    let value = json_in(text);
    let name = value
        .as_ref()
        .and_then(|value| value.get("index")?.get("name")?.as_str());
    name.is_some_and(|name| name.starts_with('/'))
}

fn list(dir: &Path, name: &Path) -> Option<List> {
    let path = dir.join(name);
    let bytes = contents(&path)?;
    let text = text_of(&bytes);
    let file_name = path.file_name()?.to_str()?;
    let found = if has_extension(file_name, SFV) {
        names_in_sfv(&text)
    } else if is_script(&text) || !holds_digest(&text) {
        return None;
    } else {
        names_in(file_name, &text)?
    };
    let is_rooted_here = name.ends_with("entry.json");
    if is_rooted_here && !is_an_entry(&text) {
        return None;
    }
    let dir = plain(dir)?;
    let mut names = Names::of(&dir, &found, is_rooted_here);
    names.elsewhere.extend(through_links(&dir, &names.here));
    let mut nearby = if has_extension(file_name, SFV) {
        Names::default()
    } else {
        Names::of(&dir, &names_nearby(&text), is_rooted_here)
    };
    nearby.elsewhere.extend(through_links(&dir, &nearby.here));
    let is_empty = names.is_empty() && nearby.is_empty();
    (!is_empty).then_some(List {
        path,
        dir,
        names,
        nearby,
        digests: OnceLock::new(),
    })
}

impl Names {
    fn of(dir: &Path, found: &HashSet<String>, is_rooted_here: bool) -> Self {
        let found = found.iter().map(|name| {
            let name = name.trim_start_matches("./");
            name.strip_prefix('/')
                .filter(|_| is_rooted_here)
                .unwrap_or(name)
        });
        let is_only_a_digest = |name: &str| name.len() >= 32 && is_hex(name);
        let (elsewhere, here): (HashSet<String>, HashSet<String>) = found
            .filter(|name| !name.is_empty() && !is_only_a_digest(name))
            .map(str::to_owned)
            .partition(|name| {
                Path::new(name).has_root() || name.split('/').any(|part| part == "..")
            });
        let elsewhere = elsewhere.iter().map(|name| from_list(dir, name)).collect();
        Self { here, elsewhere }
    }

    fn is_empty(&self) -> bool {
        self.here.is_empty() && self.elsewhere.is_empty()
    }
}

fn through_links(dir: &Path, names: &HashSet<String>) -> Vec<String> {
    let mut folders: HashMap<&str, Option<PathBuf>> = HashMap::new();
    let real = LazyCell::new(|| dir.canonicalize().ok());
    let names = names.iter().filter_map(|name| name.rsplit_once('/'));
    names
        .filter_map(|(folder, name)| {
            let target = folders.entry(folder).or_insert_with(|| {
                let target = dir.join(folder).canonicalize().ok()?;
                (target != real.as_ref()?.join(folder)).then_some(target)
            });
            let target = dunce::simplified(target.as_ref()?).join(name);
            Some(slashed(&target))
        })
        .collect()
}

fn is_hex(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn named_on(line: &str) -> Option<&str> {
    let bsd = line
        .split_once(" (")
        .and_then(|(_, rest)| rest.rsplit_once(") = "))
        .map(|(name, _)| name);
    let is_digest = |digest: &str| digest.len() >= 32 && is_hex(digest);
    let name = bsd
        .or_else(|| {
            let (digest, name) = line.split_once([' ', '\t'])?;
            let digest = digest.trim_start_matches('\\');
            is_digest(digest).then(|| name.trim_start().trim_start_matches('*'))
        })
        .or_else(|| {
            let (name, digest) = line.trim_end().rsplit_once([' ', '\t'])?;
            is_digest(digest).then_some(name)
        })?;
    Some(name.trim_end().trim_start_matches("./"))
}

fn lists(dir: &Path, name: &str) -> Option<List> {
    if name.ends_with(".dist-info") {
        return list(dir, &Path::new(name).join("RECORD"));
    }
    may_list_files(name)
        .then(|| list(dir, Path::new(name)))
        .flatten()
}

fn read(dir: &Path, names: impl Iterator<Item = String>) -> Folder {
    let mut found = Folder::default();
    let mut all = Vec::new();
    for name in names {
        all.extend(lists(dir, &name));
        found.add(dir, &name);
        if is_often_ignored(name.as_bytes()) {
            let below = dir.join(name);
            let names = entries_of(&below);
            all.extend(names.filter_map(|name| lists(&below, &name)));
        }
    }
    found.lists = all.into_iter().collect();
    found
}

fn entries_of(dir: &Path) -> impl Iterator<Item = String> + use<> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter_map(|entry| entry.file_name().into_string().ok())
}

fn notable_in(dir: &Path) -> impl Iterator<Item = String> + use<> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter_map(|entry| {
        let name = entry.file_name();
        is_notable(name.as_encoded_bytes()).then(|| name.into_string().ok())?
    })
}

fn folder(dir: &Path) -> (Folder, Option<PathBuf>) {
    let notable = known().walked(dir).cloned();
    if let Some(notable) = notable {
        let above = dir.parent().filter(|above| known().walked(above).is_some());
        let above = above.map(Path::to_path_buf).or_else(|| {
            let dir = absolute(dir).ok()?;
            dir.parent().map(Path::to_path_buf)
        });
        return (read(dir, notable.into_iter()), above);
    }
    (
        read(dir, notable_in(dir)),
        dir.parent().map(Path::to_path_buf),
    )
}

fn node(dir: &Path, above: usize) -> Arc<Node> {
    if let Some(node) = known().nodes.get(dir.as_os_str())
        && (node.in_git || node.above >= above)
    {
        return Arc::clone(node);
    }
    let above = if known().walked(dir).is_some() {
        DEPTH_WITHOUT_GIT
    } else {
        above
    };
    let (own, parent) = folder(dir);
    let goes_on =
        |parent: &PathBuf| above > 1 || parent.ancestors().any(|dir| dir.join(".git").exists());
    let up = parent
        .filter(|parent| !own.top && goes_on(parent))
        .map(|parent| node(&parent, above.saturating_sub(1)));
    let node = Arc::new(Node {
        dir: dir.to_path_buf(),
        in_git: own.top || up.as_ref().is_some_and(|up| up.in_git),
        own,
        up,
        above,
        project: OnceLock::new(),
    });
    drop(
        known()
            .nodes
            .insert(dir.as_os_str().to_owned(), Arc::clone(&node)),
    );
    node
}

fn project(top: &Path) -> Arc<Lists> {
    on_its_own_thread(top).unwrap_or_else(|| {
        let lists = Arc::new(in_project(top));
        Arc::clone(projects().entry(top.to_path_buf()).or_insert(lists))
    })
}

fn on_its_own_thread(top: &Path) -> Option<Arc<Lists>> {
    let mut projects = projects();
    if let Some(project) = projects.get(top) {
        return Some(Arc::clone(project));
    }
    let project = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().spawn_scoped(scope, || in_project(top));
        let lists = thread.ok()?.join();
        let lists = lists.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        Some(Arc::new(lists))
    });
    let read = project.iter().map(Arc::clone);
    projects.extend(read.map(|project| (top.to_path_buf(), project)));
    drop(projects);
    project
}

fn hash_of(folder: &str, name: &str) -> u64 {
    twox_hash::XxHash3_64::oneshot([folder, "/", name].concat().as_bytes())
}

impl FromIterator<List> for Lists {
    fn from_iter<T: IntoIterator<Item = List>>(lists: T) -> Self {
        let lists: Vec<List> = lists.into_iter().collect();
        let hashes = lists.iter().enumerate();
        let mut by_path: Vec<_> = hashes.flat_map(|(at, list)| list.hashes(at)).collect();
        by_path.sort_unstable();
        by_path.dedup();
        Self { lists, by_path }
    }
}

impl Lists {
    fn has(&self, file: &Path) -> bool {
        self.that_may_name(file).any(|list| list.has(file))
    }

    fn that_may_name(&self, file: &Path) -> impl Iterator<Item = &List> {
        let hash = twox_hash::XxHash3_64::oneshot(slashed(file).as_bytes());
        let start = self.by_path.partition_point(|(known, _)| *known < hash);
        let same = self.by_path.iter().skip(start);
        same.take_while(move |(known, _)| *known == hash)
            .filter_map(|(_, at)| self.lists.get(*at))
    }
}

fn in_project(top: &Path) -> Lists {
    let tracked = tracked_in(top);
    if tracked.is_none() && !known().whole.contains(top) {
        crate::engine::walk_quietly(top);
    }
    let mut listing = tracked.unwrap_or_default();
    listing.extend(listing_in(top));
    listing.sort_unstable();
    listing.dedup();
    let listing = listing.iter();
    listing.filter_map(|(dir, name)| lists(dir, name)).collect()
}

fn tracked_in(top: &Path) -> Option<Vec<(PathBuf, String)>> {
    crate::engine::tracked::tracked(top, |path| {
        let at = memchr::memrchr(b'/', path).map_or(0, |at| at + 1);
        let name = path.get(at..).filter(|name| is_notable(name))?;
        let name = str::from_utf8(name).ok()?;
        if !may_list_files(name) {
            return None;
        }
        let dir = str::from_utf8(path.get(..at)?).ok()?;
        let parts = dir.split('/').filter(|part| !part.is_empty());
        Some((
            parts.fold(top.to_path_buf(), |dir, part| dir.join(part)),
            name.to_owned(),
        ))
    })
}

fn listing_in(top: &Path) -> Vec<(PathBuf, String)> {
    let mut known = known();
    _ = known.walked(top);
    let mut found: Vec<_> = known
        .walked
        .iter()
        .flat_map(|(dir, names)| names.iter().map(move |name| (Path::new(dir), name)))
        .filter(|(_, name)| may_list_files(name) || name.ends_with(".dist-info"))
        .filter(|(dir, _)| dir.starts_with(top))
        .map(|(dir, name)| (dir.to_path_buf(), name.clone()))
        .collect();
    drop(known);
    found.sort_unstable();
    found
}

pub(super) fn elsewhere(file: &Path) -> Option<PathBuf> {
    let has_one_case = cfg!(target_os = "linux");
    if !has_one_case || std::fs::symlink_metadata(file).ok()?.is_symlink() {
        return file.canonicalize().ok();
    }
    let (dir, name) = split(file)?;
    let seen = known().real.get(dir.as_os_str()).cloned();
    let dir = seen.unwrap_or_else(|| {
        let real = dir.canonicalize().ok().filter(|real| real != dir);
        drop(known().real.insert(dir.into(), real.clone()));
        real
    });
    Some(dir?.join(name))
}

fn root_above(file: &Path) -> Option<PathBuf> {
    let project = super::current();
    let root = project.root.clone().filter(|root| file.starts_with(root))?;
    let is_bounded = project.is_declared;
    drop(project);
    (is_bounded || known().walked(&root).is_some()).then_some(root)
}

pub(crate) fn beside(path: &Path) -> Option<Keep> {
    let (dir, name) = split(path)?;
    let name = name.to_str()?;
    let is_enough = |node: &&Arc<Node>| node.in_git || node.above >= DEPTH_WITHOUT_GIT;
    let seen = {
        let known = known();
        known.nodes.get(dir.as_os_str()).filter(is_enough).cloned()
    };
    let start = if let Some(seen) = seen {
        seen
    } else if known().walked(dir).is_some() {
        node(dir, DEPTH_WITHOUT_GIT)
    } else {
        node(absolute(path).ok()?.parent()?, DEPTH_WITHOUT_GIT)
    };
    if start.own.signed.contains(name) {
        return Some(Keep::Signed);
    }
    if start.own.summed.contains(name) {
        return Some(Keep::Listed);
    }
    let depth = if start.in_git {
        usize::MAX
    } else {
        DEPTH_WITHOUT_GIT
    };
    let file = LazyCell::new(|| plain(path));
    let names_it = |lists: &Lists| {
        !lists.lists.is_empty() && file.as_deref().is_some_and(|file| lists.has(file))
    };
    std::iter::successors(Some(&start), |node| node.up.as_ref())
        .take(depth)
        .any(|node| names_it(&node.own.lists))
        .then_some(Keep::Listed)
        .or_else(|| {
            let mut above = std::iter::successors(Some(&start), |node| node.up.as_ref());
            let top = above.find(|node| node.own.top);
            let kept = &top.unwrap_or(&start).project;
            let whole = kept.get().cloned().unwrap_or_else(|| {
                let top = match top {
                    Some(top) => absolute(&top.dir).ok().map(Cow::into_owned),
                    None => root_above(&absolute(path).ok()?),
                };
                let whole = top.as_deref().map(project);
                kept.get_or_init(|| whole).clone()
            });
            let is_listed = whole.as_ref().is_some_and(|whole| names_it(whole));
            is_listed.then_some(Keep::Listed)
        })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    LIST_NAME.is_some()
        && ENCODED.is_some()
        && FOREIGN.is_some()
        && VARIABLE.is_some()
        && DIGEST.is_some()
        && SOURCES.is_some()
}
