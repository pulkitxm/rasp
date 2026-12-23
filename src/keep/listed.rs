use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::hash::{BuildHasherDefault, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use regex::Regex;

use super::Keep;

const LARGEST_LIST: u64 = 256 << 20;
const DEPTH_WITHOUT_GIT: usize = 4;
const SIGNATURES: &[&str] = &["asc", "sig", "sign", "minisig", "p7s", "sigstore", "gpg"];
const SIGSTORE: &[&str] = &[".sigstore.json", ".SIGSTORE.JSON"];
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
    "digests",
    "hash",
    "sum",
];

static SOURCES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*source\w*\+?=(?:\([^)]*\)|"[^"]*"|'[^']*'|\S+)"#).ok());

#[derive(Debug, Default)]
struct Quick(u64);

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        self.0 = self.0.rotate_left(5) ^ twox_hash::XxHash3_64::oneshot(bytes);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

type Walked = Vec<(PathBuf, Vec<String>)>;
type ByFolder<T> = HashMap<OsString, T, BuildHasherDefault<Quick>>;

#[derive(Debug, Default)]
struct Folder {
    lists: Vec<HashSet<String>>,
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
}

#[derive(Debug, Default)]
struct Known {
    fresh: Vec<Walked>,
    walked: ByFolder<Vec<String>>,
    nodes: ByFolder<Arc<Node>>,
}

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

impl Known {
    fn walked(&mut self, dir: &Path) -> Option<&Vec<String>> {
        let fresh = std::mem::take(&mut self.fresh).into_iter().flatten();
        self.walked
            .extend(fresh.map(|(dir, notable)| (dir.into_os_string(), notable)));
        self.walked.get(dir.as_os_str())
    }
}

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn walked(folders: Walked) {
    let start = |walk: &Walked| walk.first().map(|(dir, _)| dir.clone());
    let new = start(&folders);
    let fresh = &mut known().fresh;
    fresh.retain(|walk| start(walk) != new);
    fresh.push(folders);
}

pub(super) fn forget() {
    *known() = Known::default();
}

impl Folder {
    fn add(&mut self, name: &str) {
        self.top |= name == ".git";
        let Some((stem, ext)) = name.rsplit_once('.') else {
            return;
        };
        let is_one =
            |known: &&str| ext == *known || ext.len() == known.len() && ext == known.to_uppercase();
        if DIGESTS.iter().any(is_one) {
            _ = self.summed.insert(stem.to_owned());
        } else if SIGNATURES.iter().any(is_one) {
            _ = self.signed.insert(stem.to_owned());
        } else if let Some(stem) = SIGSTORE.iter().find_map(|end| name.strip_suffix(end)) {
            _ = self.signed.insert(stem.to_owned());
        }
    }
}

static LIST_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:.*(?:md5|sha[0-9]*|sha|b2|b3)sums?(?:[0-9]+)?(?:\.txt|\.asc)?|.*checksums?(?:\.txt|\.json|\.sha256|\.md5)?|(?:tag)?manifest-(?:md5|sha[0-9]+)\.txt|manifest\.(?:md5|sha[0-9]+))$",
    )
    .ok()
});

static DIGEST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("(?:^|[^0-9A-Za-z])(?:[0-9a-f]{128}|[0-9a-f]{96}|[0-9a-f]{64}|[0-9a-f]{40}|[0-9a-f]{32}|[0-9A-F]{128}|[0-9A-F]{64}|[0-9A-F]{40}|[0-9A-F]{32}|h1:[0-9A-Za-z+/]{43}=|sha256[=-][0-9A-Za-z+/_-]{43}|sha384[=-][0-9A-Za-z+/_-]{64}|sha512[=-][0-9A-Za-z+/_-]{86})(?:$|[^0-9A-Za-z])").ok()
});

pub(super) fn is_list(name: &str) -> bool {
    may_be_a_list(name)
        && LIST_NAME.as_ref().is_some_and(|re| re.is_match(name))
        && !has_code_extension(name)
}

fn may_be_a_list(name: &str) -> bool {
    let bytes = name.as_bytes();
    let starts = |word: &str| {
        let start = bytes.get(..word.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(word.as_bytes()))
    };
    let is_sum = |at: usize| {
        let around = at.checked_sub(1).and_then(|from| bytes.get(from..from + 3));
        around.is_some_and(|word| word.eq_ignore_ascii_case(b"sum"))
    };
    match bytes.first() {
        Some(b'm' | b'M') if starts("manifest") => return true,
        Some(b't' | b'T') if starts("tagmanifest") => return true,
        _ => {}
    }
    (bytes.iter().enumerate()).any(|(at, byte)| matches!(byte, b'u' | b'U') && is_sum(at))
}

pub(crate) fn is_notable(name: &str) -> bool {
    let bytes = name.as_bytes();
    let dot = memchr::memrchr(b'.', bytes);
    let ext = dot.and_then(|dot| bytes.get(dot + 1..)).unwrap_or(&[]);
    let is_ext =
        |known: &&str| known.len() == ext.len() && known.as_bytes().eq_ignore_ascii_case(ext);
    let known = match ext {
        [] => matches!(name, "PKGBUILD" | "APKBUILD" | "Manifest" | "RECORD"),
        b"git" => name == ".git",
        b"json" | b"JSON" => {
            name == ".cargo-checksum.json" || SIGSTORE.iter().any(|end| name.ends_with(end))
        }
        b"dist-info" => true,
        _ => SIGNATURES.iter().any(is_ext) || DIGESTS.iter().any(is_ext),
    };
    known || is_list(name)
}

fn has_code_extension(name: &str) -> bool {
    let lang = crate::lang::Lang::detect(name);
    lang.is_code()
}

fn may_list_files(name: &str) -> bool {
    if matches!(name, "go.sum" | "go.work.sum") {
        return false;
    }
    is_list(name)
        || matches!(
            name,
            "PKGBUILD" | "APKBUILD" | "Manifest" | "atlas.sum" | ".cargo-checksum.json" | "RECORD"
        )
        || Path::new(name)
            .extension()
            .is_some_and(|ext| DIGESTS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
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

fn list(path: &Path) -> Option<HashSet<String>> {
    if std::fs::metadata(path).ok()?.len() > LARGEST_LIST {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let digest = DIGEST.as_ref()?;
    if !digest.is_match(&text) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let parts: Vec<&str> = if matches!(name, "PKGBUILD" | "APKBUILD") {
        let sources = SOURCES.as_ref()?.find_iter(&text);
        sources.map(|found| found.as_str()).collect()
    } else if path.extension().is_some_and(|ext| ext == "json") {
        vec![&text]
    } else {
        text.lines().filter(|line| digest.is_match(line)).collect()
    };
    let mut names = HashSet::new();
    let breaks =
        |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | ')' | ',' | '=' | '*' | ':');
    names.extend(
        text.lines()
            .filter_map(named_on)
            .map(|name| name.replace('\\', "/")),
    );
    for word in parts.iter().flat_map(|part| part.split(breaks)) {
        let word = word.trim_start_matches("./");
        if !word.is_empty() {
            _ = names.insert(word.to_owned());
        }
    }
    Some(names)
}

fn named_on(line: &str) -> Option<&str> {
    let bsd = line
        .split_once(" (")
        .and_then(|(_, rest)| rest.rsplit_once(") = "))
        .map(|(name, _)| name);
    let name = bsd.or_else(|| {
        let (digest, name) = line.split_once([' ', '\t'])?;
        let digest = digest.trim_start_matches('\\');
        let hex = digest.len() >= 32 && digest.bytes().all(|byte| byte.is_ascii_hexdigit());
        hex.then(|| name.trim_start().trim_start_matches('*'))
    })?;
    Some(name.trim_end().trim_start_matches("./"))
}

fn read(dir: &Path, names: impl Iterator<Item = String>) -> Folder {
    let mut found = Folder::default();
    for name in names {
        if may_list_files(&name) {
            found.lists.extend(list(&dir.join(&name)));
        }
        if name.ends_with(".dist-info") {
            found.lists.extend(list(&dir.join(&name).join("RECORD")));
        }
        found.add(&name);
    }
    found
}

fn folder(dir: &Path) -> (Folder, Option<PathBuf>) {
    let notable = known().walked(dir).cloned();
    if let Some(notable) = notable {
        let above = dir.parent().filter(|above| known().walked(above).is_some());
        let above = above.map(Path::to_path_buf).or_else(|| {
            let dir = std::path::absolute(dir).ok()?;
            dir.parent().map(Path::to_path_buf)
        });
        return (read(dir, notable.into_iter()), above);
    }
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    (read(dir, names), dir.parent().map(Path::to_path_buf))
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
    });
    drop(
        known()
            .nodes
            .insert(dir.as_os_str().to_owned(), Arc::clone(&node)),
    );
    node
}

pub(crate) fn beside(path: &Path) -> Option<Keep> {
    let name = path.file_name()?.to_str()?;
    let dir = path.parent()?;
    let start = if known().walked(dir).is_some() {
        node(dir, DEPTH_WITHOUT_GIT)
    } else {
        node(std::path::absolute(path).ok()?.parent()?, DEPTH_WITHOUT_GIT)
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
    let is_named = |node: &Arc<Node>| {
        if node.own.lists.is_empty() {
            return false;
        }
        let (Ok(dir), Ok(path)) = (std::path::absolute(&node.dir), std::path::absolute(path))
        else {
            return true;
        };
        dir.ancestors().take(DEPTH_WITHOUT_GIT).any(|dir| {
            let rel = crate::engine::relative(dir, &path);
            node.own.lists.iter().any(|list| list.contains(&rel))
        })
    };
    std::iter::successors(Some(&start), |node| node.up.as_ref())
        .take(depth)
        .any(is_named)
        .then_some(Keep::Listed)
}

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    LIST_NAME.is_some() && DIGEST.is_some() && SOURCES.is_some()
}
