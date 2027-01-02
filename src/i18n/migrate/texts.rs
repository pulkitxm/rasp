use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::Lost;
use super::value::Place;
use crate::i18n::discover::normalize;
use crate::i18n::plural;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Wrap {
    Whole,
    Spread,
    Computed,
    Key(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TextFile {
    pub(super) path: PathBuf,
    pub(super) line: usize,
    pub(super) pieces: Vec<String>,
    pub(super) holes: Vec<String>,
    pub(super) wrap: Wrap,
}

#[derive(Debug, Default)]
pub(super) struct Texts {
    pub(super) template: Option<String>,
    pub(super) is_merged: bool,
    pub(super) base: Option<String>,
    pub(super) is_backed: bool,
    pub(super) lost: Vec<Lost>,
}

pub(super) const NAMESPACE: &str = "{namespace}";
pub(super) const LOCALE: &str = "{locale}";

fn names_language(hole: &str) -> bool {
    let hole = hole.to_ascii_lowercase();
    ["locale", "lang", "lng"]
        .iter()
        .any(|name| hole.contains(name))
}

pub(super) fn is_data(path: &str) -> bool {
    [".json", ".yaml", ".yml"]
        .iter()
        .any(|end| path.ends_with(end))
}

fn stem_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn folder_of(place: &Place<'_>, root: &Path, written: &str) -> Option<String> {
    let below = |path: &Path| Some(normalize(path.strip_prefix(root).ok()?));
    if written.starts_with('.') {
        let folder = place.path.parent()?.join(written).canonicalize().ok()?;
        return below(&folder);
    }
    let bare = written.trim_start_matches(['@', '~', '/', '#']);
    let places = ["src", "", "app"].map(|above| root.join(above).join(bare));
    below(places.iter().find(|folder| folder.is_dir())?)
}

impl TextFile {
    fn written(&self, tokens: &[&str]) -> String {
        let mut out = String::new();
        for (at, piece) in self.pieces.iter().enumerate() {
            if at > 0 {
                out.push_str(tokens.get(at - 1).copied().unwrap_or_default());
            }
            out.push_str(piece);
        }
        out
    }

    fn template(
        &self,
        place: &Place<'_>,
        root: &Path,
        locales: &BTreeSet<String>,
    ) -> Result<String, &'static str> {
        const OUTSIDE: &str =
            "the texts lie outside of this folder, and rasp reads only the files below it";
        let written = self.written(&vec![""; self.holes.len()]);
        if !is_data(&written) {
            return Err("the texts are not in JSON or YAML files, so rasp cannot read them");
        }
        if self.holes.is_empty() {
            let path = place
                .find(&written)
                .ok_or("this file with texts was not found")?;
            let below = path.strip_prefix(root).map_err(|_| OUTSIDE)?;
            return with_locale(&normalize(below), locales)
                .ok_or("the name of this file with texts holds no language");
        }
        let tokens: Vec<&str> = self
            .holes
            .iter()
            .map(|hole| {
                if self.holes.len() == 1 || names_language(hole) {
                    LOCALE
                } else {
                    NAMESPACE
                }
            })
            .collect();
        let of = |token: &str| tokens.iter().filter(|each| **each == token).count();
        if of(LOCALE) == 0 || of(NAMESPACE) > 1 {
            return Err("rasp cannot see which part of this name is the language");
        }
        let whole = self.written(&tokens);
        let head = self.pieces.first().map_or("", String::as_str);
        let (folder, rest) = head.rsplit_once('/').unwrap_or(("", head));
        let found = folder_of(place, root, folder).or_else(|| {
            let path = locales.iter().find_map(|locale| {
                let filled: Vec<&str> = tokens
                    .iter()
                    .map(|token| if *token == LOCALE { locale } else { "" })
                    .collect();
                place.find(&self.written(&filled))
            })?;
            let end = whole.get(folder.len()..)?;
            let depth = end.matches('/').count();
            let folder = path.ancestors().nth(depth)?;
            Some(normalize(folder.strip_prefix(root).ok()?))
        });
        let found = found.ok_or(OUTSIDE)?;
        let tail = whole.get(head.len() - rest.len()..).unwrap_or_default();
        Ok(if found.is_empty() {
            tail.to_owned()
        } else {
            format!("{found}/{tail}")
        })
    }
}

fn with_locale(path: &str, locales: &BTreeSet<String>) -> Option<String> {
    let is_language = |part: &str| {
        if locales.is_empty() {
            plural::is_locale(part)
        } else {
            locales.contains(part)
        }
    };
    let mut parts: Vec<String> = path.split('/').map(str::to_owned).collect();
    let name = parts.pop()?;
    let (stem, end) = name.rsplit_once('.')?;
    if is_language(stem) {
        parts.push(format!("{LOCALE}.{end}"));
        return Some(parts.join("/"));
    }
    let at = parts.iter().rposition(|part| is_language(part))?;
    LOCALE.clone_into(parts.get_mut(at)?);
    parts.push(name);
    Some(parts.join("/"))
}

fn names_default(file: &TextFile) -> bool {
    let mut holes = file.holes.iter().map(|hole| hole.to_ascii_lowercase());
    holes.any(|hole| hole.contains("default") || hole.contains("fallback"))
}

fn base_of(files: &[TextFile], locales: &BTreeSet<String>) -> Option<String> {
    if files.iter().all(|file| file.holes.is_empty()) {
        return None;
    }
    let named = files.iter().filter(|file| file.holes.is_empty());
    let mut found = named.filter_map(|file| {
        let path = file.pieces.first()?;
        let whole = with_locale(path, locales)?;
        let mut parts = path.split('/').zip(whole.split('/'));
        let (name, _) = parts.find(|(_, token)| token.contains(LOCALE))?;
        let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        Some(name.to_owned())
    });
    let first = found.next()?;
    found.all(|name| name == first).then_some(first)
}

pub(super) fn read(
    files: &[TextFile],
    place: impl Fn(&TextFile) -> Option<String>,
    resolver: &oxc_resolver::Resolver,
    root: &Path,
    locales: &BTreeSet<String>,
) -> Texts {
    let mut texts = Texts::default();
    let mut found: Vec<(String, Wrap, &TextFile)> = Vec::new();
    for file in files {
        let text = place(file).unwrap_or_default();
        let place = Place {
            path: &file.path,
            text: &text,
            resolver,
            steps: 0,
        };
        match file.template(&place, root, locales) {
            Ok(template) => {
                let wrap = match &file.wrap {
                    Wrap::Key(key) if locales.contains(key) || plural::is_locale(key) => {
                        Wrap::Whole
                    }
                    wrap => wrap.clone(),
                };
                let is_known = |(known, by, _): &(String, Wrap, &TextFile)| {
                    *known == template && (*by == wrap || !matches!(wrap, Wrap::Key(_)))
                };
                if !found.iter().any(is_known) {
                    found.push((template, wrap, file));
                }
            }
            Err(why) => texts.lost.push(Lost::open(&file.path, file.line, why)),
        }
    }
    texts.join(&found);
    texts.base = base_of(files, locales);
    texts.is_backed = files.iter().any(names_default) && !files.iter().all(names_default);
    texts
}

impl Texts {
    fn join(&mut self, found: &[(String, Wrap, &TextFile)]) {
        let Some((first, wrap, file)) = found.first() else {
            return;
        };
        let is_named = found
            .iter()
            .all(|(template, wrap, _)| matches!(wrap, Wrap::Key(key) if stem_of(template) == key));
        let is_merged = found
            .iter()
            .all(|(_, wrap, _)| matches!(wrap, Wrap::Spread | Wrap::Whole));
        if first.contains(NAMESPACE) {
            match wrap {
                Wrap::Computed if found.len() == 1 => {}
                Wrap::Spread if found.len() == 1 => self.is_merged = true,
                _ => self.lose(
                    file,
                    "rasp cannot see under which names these files with texts are put",
                ),
            }
            self.template = Some(first.clone());
            return;
        }
        if found.len() == 1 && is_merged {
            self.template = Some(first.clone());
            return;
        }
        let folders: BTreeSet<&str> = found
            .iter()
            .map(|(template, _, _)| template.rsplit_once('/').map_or("", |(folder, _)| folder))
            .collect();
        let end = first.rsplit_once('.').map_or("json", |(_, end)| end);
        let folder = folders.first().copied().unwrap_or_default();
        if folders.len() > 1 || !folder.contains(LOCALE) {
            self.template = Some(first.clone());
            self.lose(file, "the texts are put together from files in several folders, and rasp reads one folder with a file for each part");
            return;
        }
        self.template = Some(format!("{folder}/{NAMESPACE}.{end}"));
        self.is_merged = is_merged;
        if is_named || is_merged {
            return;
        }
        let other = found.iter().find_map(|(template, wrap, file)| match wrap {
            Wrap::Key(key) if stem_of(template) != key => Some((template, key, file)),
            _ => None,
        });
        match other {
            Some((template, key, file)) => {
                let stem = stem_of(template).to_owned();
                let what = format!(
                    "the texts of {stem} are put under `{key}`, and rasp names them after the file: rename the file to {key}.{end} first"
                );
                self.lost.push(Lost::open(&file.path, file.line, what));
            }
            None => self.lose(
                file,
                "some files with texts are put under a name and others are not, which rasp cannot do",
            ),
        }
    }

    fn lose(&mut self, file: &TextFile, what: &str) {
        self.lost.push(Lost::open(&file.path, file.line, what));
    }
}
