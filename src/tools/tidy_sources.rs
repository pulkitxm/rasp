use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::Result;
use rayon::prelude::*;
use regex::Regex;

use super::tidy_commands::Folders;

const INCLUDERS: usize = 8;

pub(super) fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

pub(super) fn cleaned(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => _ = clean.pop(),
            Component::CurDir => {}
            part => clean.push(part),
        }
    }
    clean
}

pub(super) fn unescaped(printed: &str) -> String {
    let mut chars = printed.chars().peekable();
    let mut path = String::with_capacity(printed.len());
    while let Some(c) = chars.next() {
        let escaped = chars.next_if(|next| c == '\\' && matches!(next, '\\' | '"'));
        path.push(escaped.unwrap_or(c));
    }
    path
}

pub(super) fn unknown_to_clang(rel: &str) -> Option<&'static str> {
    match rel.rsplit_once('.')?.1 {
        "inl" | "ipp" | "h++" => Some("c++-header"),
        "cuh" => Some("cuda"),
        _ => None,
    }
}

pub(super) fn utf16_sources<'text>(
    folders: &'text Folders,
    printed: &'text str,
) -> impl Iterator<Item = PathBuf> {
    static UTF16: LazyLock<Regex> =
        LazyLock::new(|| compile(r"UTF-16 \([LB]E\) byte order mark detected in '([^\n]+)'"));
    UTF16
        .captures_iter(printed)
        .filter_map(|caught| Some(folders.find(caught.get(1)?.as_str())))
}

fn utf16(bytes: &[u8]) -> Option<String> {
    let (read, rest): (fn([u8; 2]) -> u16, _) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (u16::from_le_bytes, rest),
        [0xFE, 0xFF, rest @ ..] => (u16::from_be_bytes, rest),
        _ => return None,
    };
    let (units, odd) = rest.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    let units: Vec<u16> = units.iter().map(|unit| read(*unit)).collect();
    String::from_utf16(&units).ok()
}

#[derive(Default)]
struct Shown {
    dir: Option<tempfile::TempDir>,
    copies: BTreeMap<PathBuf, PathBuf>,
    overlay: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct Utf8Views(Mutex<Shown>);

impl Utf8Views {
    pub(super) fn overlay(&self) -> Option<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .overlay
            .clone()
    }

    pub(super) fn add(&self, path: &Path) -> Result<bool> {
        let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if shown.copies.contains_key(path) {
            return Ok(true);
        }
        let Ok(bytes) = std::fs::read(path) else {
            return Ok(false);
        };
        let Some(text) = utf16(&bytes) else {
            return Ok(false);
        };
        let folder = match &shown.dir {
            Some(dir) => dir.path().to_path_buf(),
            None => shown.dir.insert(tempfile::tempdir()?).path().to_path_buf(),
        };
        let number = shown.copies.len();
        let copy = folder.join(format!("{number}.txt"));
        std::fs::write(&copy, text.as_bytes())?;
        drop(shown.copies.insert(path.to_path_buf(), copy));
        let roots: Vec<serde_json::Value> = shown
            .copies
            .iter()
            .map(|(path, copy)| {
                serde_json::json!({
                    "type": "file",
                    "name": path.to_string_lossy(),
                    "external-contents": copy.to_string_lossy(),
                })
            })
            .collect();
        let overlay = folder.join(format!("{number}.json"));
        let described = serde_json::json!({
            "version": 0,
            "use-external-names": false,
            "roots": roots,
        });
        std::fs::write(&overlay, described.to_string())?;
        shown.overlay = Some(overlay);
        drop(shown);
        Ok(true)
    }
}

pub(super) fn other_languages(header: &Path) -> (&'static [&'static str], bool) {
    static OBJECTIVE_C: LazyLock<Regex> = LazyLock::new(|| {
        compile(r"(?m)^[ \t]*(?:@(?:interface|protocol|class|import)\b|#[ \t]*import\b)")
    });
    static CPP: LazyLock<Regex> = LazyLock::new(|| {
        compile(
            r"(?m)^[ \t]*(?:(?:class|namespace|template|using|public|private|protected)\b|#[ \t]*include[ \t]*<[a-z_]+>)|\bstd::",
        )
    });
    if header.extension().is_none_or(|ext| ext != "h") {
        return (&[], false);
    }
    let bytes = std::fs::read(header).unwrap_or_default();
    let text = utf16(&bytes).unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
    if OBJECTIVE_C.is_match(&text) {
        (&["objective-c-header", "objective-c++-header"], true)
    } else {
        (&["c++-header"], CPP.is_match(&text))
    }
}

#[derive(Default)]
pub(super) struct Includers(OnceLock<BTreeMap<String, BTreeSet<String>>>);

pub(super) fn is_header(rel: &str) -> bool {
    unknown_to_clang(rel).is_some()
        || rel
            .rsplit_once('.')
            .is_some_and(|(_, ext)| matches!(ext, "h" | "hh" | "hpp" | "hxx" | "H"))
}

impl Includers {
    pub(super) fn of(&self, root: &Path, part: &str) -> Vec<String> {
        let index = self.0.get_or_init(|| index(root));
        let mut seen = BTreeSet::from([part]);
        let mut queue = VecDeque::from([part]);
        let mut sources = Vec::new();
        let mut headers = Vec::new();
        while let Some(part) = queue.pop_front() {
            for source in index.get(part).into_iter().flatten() {
                if sources.len() == INCLUDERS {
                    return sources;
                }
                if !seen.insert(source) {
                    continue;
                }
                if is_header(source) {
                    queue.push_back(source);
                    if unknown_to_clang(source).is_none() {
                        headers.push(source.clone());
                    }
                } else {
                    sources.push(source.clone());
                }
            }
        }
        if sources.is_empty() {
            headers.truncate(INCLUDERS);
            return headers;
        }
        sources
    }

    pub(super) fn language(&self, root: &Path, part: &str) -> Option<&'static str> {
        let sources = self.of(root, part);
        let only_c = !sources.is_empty()
            && sources
                .iter()
                .all(|source| source.rsplit_once('.').is_some_and(|(_, ext)| ext == "c"));
        match unknown_to_clang(part)? {
            "c++-header" if only_c => Some("c-header"),
            language => Some(language),
        }
    }
}

fn index(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    static INCLUDE: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?m)^\x{FEFF}?[ \t]*#[ \t]*include[ \t]*["<]([^">\n]+)[">]"#));
    let sources: Vec<PathBuf> = super::walk(&[root.to_path_buf()])
        .filter(|source| super::cfamily::is_c_family(&source.to_string_lossy()))
        .collect();
    let mut headers: HashMap<&OsStr, Vec<&PathBuf>> = HashMap::new();
    for source in &sources {
        if let Some(name) = source
            .file_name()
            .filter(|name| is_header(&name.to_string_lossy()))
        {
            headers.entry(name).or_default().push(source);
        }
    }
    let included: Vec<BTreeSet<&PathBuf>> = sources
        .par_iter()
        .map(|source| {
            let (Ok(bytes), Some(folder)) = (std::fs::read(source), source.parent()) else {
                return BTreeSet::new();
            };
            let text = utf16(&bytes)
                .map_or_else(|| String::from_utf8_lossy(&bytes), std::borrow::Cow::Owned);
            INCLUDE
                .captures_iter(&text)
                .filter_map(|include| include.get(1))
                .flat_map(|include| {
                    let near = cleaned(&folder.join(include.as_str()));
                    let ending = cleaned(Path::new(include.as_str()));
                    let named = ending.file_name().and_then(|name| headers.get(name));
                    let named: &[&PathBuf] = named.map_or(&[], Vec::as_slice);
                    let beside = named.iter().any(|header| **header == near);
                    named
                        .iter()
                        .copied()
                        .filter(|header| {
                            if beside {
                                **header == near
                            } else {
                                header.ends_with(&ending)
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .collect();
    let mut index: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (source, headers) in sources.iter().zip(included) {
        for header in headers {
            _ = index
                .entry(crate::engine::relative(root, header))
                .or_default()
                .insert(crate::engine::relative(root, source));
        }
    }
    index
}
