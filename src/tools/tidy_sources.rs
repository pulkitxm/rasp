use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::Result;
use regex::Regex;

const INCLUDERS: usize = 3;

fn compile(pattern: &str) -> Regex {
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

pub(super) fn unknown_to_clang(rel: &str) -> Option<&'static str> {
    match rel.rsplit_once('.')?.1 {
        "inl" | "ipp" | "h++" => Some("c++-header"),
        "cuh" => Some("cuda"),
        _ => None,
    }
}

pub(super) fn utf16_sources<'text>(
    root: &'text Path,
    printed: &'text str,
) -> impl Iterator<Item = PathBuf> {
    static UTF16: LazyLock<Regex> =
        LazyLock::new(|| compile(r"UTF-16 \([LB]E\) byte order mark detected in '([^'\n]+)'"));
    UTF16
        .captures_iter(printed)
        .filter_map(|caught| Some(cleaned(&root.join(caught.get(1)?.as_str()))))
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

#[derive(Default)]
pub(super) struct Includers(OnceLock<BTreeMap<String, BTreeSet<String>>>);

impl Includers {
    pub(super) fn of(&self, root: &Path, part: &str) -> Vec<String> {
        let index = self.0.get_or_init(|| index(root));
        let mut seen = BTreeSet::from([part]);
        let mut queue = vec![part];
        let mut sources = BTreeSet::new();
        while let Some(part) = queue.pop() {
            for source in index.get(part).into_iter().flatten() {
                if !seen.insert(source) {
                    continue;
                }
                if unknown_to_clang(source).is_some() {
                    queue.push(source);
                } else {
                    _ = sources.insert(source.clone());
                }
            }
        }
        sources.into_iter().take(INCLUDERS).collect()
    }
}

fn index(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    static INCLUDE: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?m)^[ \t]*#[ \t]*include[ \t]*["<]([^">\n]+)[">]"#));
    let sources: Vec<PathBuf> = super::walk(&[root.to_path_buf()])
        .filter(|source| super::cfamily::is_c_family(&source.to_string_lossy()))
        .collect();
    let parts: Vec<&PathBuf> = sources
        .iter()
        .filter(|source| unknown_to_clang(&source.to_string_lossy()).is_some())
        .collect();
    let mut index: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for source in &sources {
        let (Ok(bytes), Some(folder)) = (std::fs::read(source), source.parent()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        for include in INCLUDE.captures_iter(&text) {
            let Some(name) = include
                .get(1)
                .map(|name| name.as_str())
                .filter(|name| unknown_to_clang(name).is_some())
            else {
                continue;
            };
            let near = cleaned(&folder.join(name));
            let ending = cleaned(Path::new(name));
            let named: Vec<&PathBuf> = if near.is_file() {
                vec![&near]
            } else {
                parts
                    .iter()
                    .copied()
                    .filter(|part| part.ends_with(&ending))
                    .collect()
            };
            for part in named {
                _ = index
                    .entry(crate::engine::relative(root, part))
                    .or_default()
                    .insert(crate::engine::relative(root, source));
            }
        }
    }
    index
}
