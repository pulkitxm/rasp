use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use rayon::prelude::*;
use serde_yaml_ng::Value as Yaml;
use sha2::{Digest as _, Sha256};
use twox_hash::XxHash3_128;

use super::Hashed;
use super::cache::{Cache, Content, Found};
use super::config::Step;
use super::machine::Named;
use super::notes::{Notes, Part, Source};
use crate::cache::{FileState, ResultCache};
use crate::output::hex;
use crate::script::ScriptKind;
use crate::workspaces::far;

pub(super) type Kind = &'static [&'static str];

const DIGESTS: &str = "digests";
const TOOLS: &str = concat!("tools-", env!("CARGO_PKG_VERSION"));

const TERRAFORM: Kind = &[".tf", ".tofu", ".tf.json", ".tofu.json", ".tfvars", ".hcl"];
const PROTO: Kind = &[".proto", "buf.yaml", "buf.mod", "buf.work.yaml"];
const SHELL: Kind = &[".sh", ".bash", ".ksh", ".dash", ".bats"];
const C: Kind = &[
    ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".c++", ".h++", ".inl", ".ipp",
    ".tpp",
];
const SCRIPTS: Kind = &[
    ".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx", ".vue", ".svelte", ".astro",
];
const JVM: Kind = &[".java", ".kt", ".kts"];
const PAGES: Kind = &[".md", ".mdx", ".markdown", ".html", ".htm"];

const READ_TOGETHER: [(Kind, &[Kind]); 11] = [
    (TERRAFORM, &[TERRAFORM]),
    (PROTO, &[PROTO]),
    (SHELL, &[SHELL]),
    (C, &[C]),
    (
        &[".rs"],
        &[&[
            ".rs",
            "Cargo.toml",
            "Cargo.lock",
            "clippy.toml",
            ".cargo/config",
            ".cargo/config.toml",
        ]],
    ),
    (&[".go"], &[&[".go", "go.mod", "go.sum", "go.work"]]),
    (SCRIPTS, &[SCRIPTS, &["package.json", "tsconfig.json"]]),
    (JVM, &[JVM, &[".gradle", ".xml", ".properties", ".toml"]]),
    (&[".php"], &[&[".php", "composer.json"]]),
    (&[".dart"], &[&[".dart", "pubspec.yaml"]]),
    (PAGES, &[PAGES]),
];

const CHECKED_ONE_BY_ONE: [&str; 4] = [".py", ".pyi", ".ipynb", ".json"];
const NAMES_OF_PYTHON: Kind = &[".py", ".pyi"];
const SETTINGS_THAT_NAME_FILES: [&str; 22] = [
    ".clang-tidy",
    ".eslintrc",
    ".oxfmtrc",
    ".oxlintrc",
    ".prettierrc",
    ".rasp.toml",
    ".rubocop",
    ".ruff.toml",
    ".swiftlint.yml",
    "analysis_options.yaml",
    "biome.json",
    "jsconfig",
    "mago.toml",
    "oxfmt.config.",
    "oxlint.config.",
    "package.json",
    "prettier.config.",
    "pyproject.toml",
    "rasp.toml",
    "ruff.toml",
    "stylelint.config.",
    "tsconfig",
];
const ENDINGS_OF_SETTINGS: [&str; 13] = [
    "", "json", "jsonc", "json5", "toml", "yaml", "yml", "js", "cjs", "mjs", "ts", "cts", "mts",
];
pub(super) const SCHEMAS: Kind = &[".json", ".yaml", ".yml"];

const SCRIPTS_AND_PAGES: [&str; 11] = [
    "js", "cjs", "mjs", "jsx", "ts", "cts", "mts", "tsx", "md", "mdx", "markdown",
];

const SCRIPTS_WITH_SETTINGS: [&str; 4] = [
    ".prettierrc.",
    "prettier.config.",
    "oxlint.config.",
    "oxfmt.config.",
];

const FOUND_ABOVE: [&str; 64] = [
    ".cargo/config",
    ".cargo/config.toml",
    ".clang-format",
    ".clang-tidy",
    ".editorconfig",
    ".golangci.json",
    ".golangci.toml",
    ".golangci.yaml",
    ".golangci.yml",
    ".hadolint.yaml",
    ".mise.toml",
    ".oxfmtrc.json",
    ".oxfmtrc.jsonc",
    ".oxlintrc.json",
    ".prettierrc",
    ".prettierrc.cjs",
    ".prettierrc.js",
    ".prettierrc.json",
    ".prettierrc.json5",
    ".prettierrc.mjs",
    ".prettierrc.toml",
    ".prettierrc.ts",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    ".rubocop.yml",
    ".ruff.toml",
    ".rustfmt.toml",
    ".shellcheckrc",
    ".sqlfluff",
    ".sqlfluffignore",
    ".sqruff",
    ".sqruffignore",
    ".swift-format",
    ".swiftformat",
    ".swiftlint.yml",
    ".tflint.hcl",
    ".tool-versions",
    "Cargo.toml",
    "_clang-format",
    "analysis_options.yaml",
    "biome.json",
    "biome.jsonc",
    "buf.work.yaml",
    "buf.yaml",
    "compile_commands.json",
    "compile_flags.txt",
    "go.work",
    "mago.toml",
    "mise.toml",
    "package.json",
    "pep8.ini",
    "prettier.config.cjs",
    "prettier.config.js",
    "prettier.config.mjs",
    "prettier.config.ts",
    "pubspec.yaml",
    "pyproject.toml",
    "ruff.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "setup.cfg",
    "shellcheckrc",
    "tox.ini",
];

fn may_hold_settings(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let extension = path.extension().unwrap_or_default();
    !SCRIPTS_AND_PAGES.iter().any(|other| extension == *other)
        || SCRIPTS_WITH_SETTINGS
            .iter()
            .any(|start| name.starts_with(start))
}

type Read = Vec<(String, String)>;

#[derive(Debug, Clone)]
struct Together {
    hash: String,
    read: Arc<[(String, String)]>,
}

#[derive(Debug, Default)]
struct Seen {
    files: Option<Arc<Found>>,
    together: HashMap<Vec<Kind>, Together>,
    folders: HashMap<PathBuf, Together>,
    outside: Option<Arc<[PathBuf]>>,
}

pub(super) fn digest_in_pieces(path: &Path) -> std::io::Result<String> {
    const PIECE: usize = 256 * 1024;
    let mut file = std::fs::File::open(path)?;
    let mut piece = vec![0; PIECE];
    let mut hasher = XxHash3_128::new();
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Ok(format!("{:032x}", hasher.finish_128())),
            Ok(length) => hasher.write(piece.get(..length).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

type Digests = BTreeMap<String, String>;

#[derive(Debug, Default)]
struct KeptTools {
    before: Digests,
    used: Digests,
    is_new: bool,
}

#[derive(Debug)]
pub(super) struct Around {
    root: PathBuf,
    top: PathBuf,
    results: ResultCache,
    cache: PathBuf,
    tools: Option<Mutex<KeptTools>>,
    names: Mutex<Vec<(String, Arc<Named>)>>,
    seen: Mutex<Seen>,
}

impl Around {
    pub(super) fn new(root: &Path) -> Self {
        let repository = root.ancestors().find(|dir| dir.join(".git").exists());
        let cache = Cache::new(root).dir;
        let tools = (!crate::cache::disabled()).then(|| {
            let text = crate::cache::read_shared(&cache.join(TOOLS)).unwrap_or_default();
            Mutex::new(KeptTools {
                before: serde_json::from_str(&text).unwrap_or_default(),
                ..KeptTools::default()
            })
        });
        Self {
            root: root.to_path_buf(),
            top: repository.unwrap_or(root).to_path_buf(),
            results: ResultCache::open(root, DIGESTS, 0),
            cache,
            tools,
            names: Mutex::default(),
            seen: Mutex::default(),
        }
    }

    fn seen<T>(&self, look: impl FnOnce(&mut Seen) -> T) -> T {
        look(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn starts_at(&self, folder: &Path) -> bool {
        self.top == folder
    }

    pub(super) fn settings_above_the_top(&self) -> Arc<[PathBuf]> {
        self.seen(|seen| {
            let found = seen.outside.get_or_insert_with(|| {
                let folders = self.top.ancestors().skip(1);
                folders
                    .flat_map(|folder| FOUND_ABOVE.iter().map(move |name| folder.join(name)))
                    .filter(|path| path.is_file())
                    .collect()
            });
            Arc::clone(found)
        })
    }

    pub(super) fn forget(&self) {
        self.seen(|seen| *seen = Seen::default());
    }

    fn files(&self) -> Result<Arc<Found>> {
        self.seen(|seen| {
            if let Some(files) = &seen.files {
                return Ok(Arc::clone(files));
            }
            let files = Arc::new(super::cache::all_inputs(&self.top)?);
            seen.files = Some(Arc::clone(&files));
            Ok(files)
        })
    }

    fn tools<T>(&self, look: impl FnOnce(&mut KeptTools) -> T) -> Option<T> {
        let tools = self.tools.as_ref()?;
        Some(look(
            &mut tools.lock().unwrap_or_else(PoisonError::into_inner),
        ))
    }

    pub(super) fn keep_tools(&self) {
        _ = self.tools(|tools| {
            if tools.is_new
                && self.cache.join("runs").is_dir()
                && let Ok(text) = serde_json::to_vec(&tools.used)
            {
                let file = self.cache.join(TOOLS);
                tools.is_new = crate::cache::write_shared(&self.cache, &file, &text).is_err();
            }
        });
    }

    pub(super) fn keep_names(&self, cache: &Cache, hash: &str, named: &Arc<Named>) {
        if !cache.keep_named(hash, named) {
            let later = || self.names.lock().unwrap_or_else(PoisonError::into_inner);
            later().push((hash.to_owned(), Arc::clone(named)));
        }
    }

    pub(super) fn keep_what_was_learned(&self, cache: &Cache) {
        let Some(has_new_tools) = self.tools(|tools| tools.is_new) else {
            return;
        };
        let names = || self.names.lock().unwrap_or_else(PoisonError::into_inner);
        let names = std::mem::take(&mut *names());
        if !has_new_tools && names.is_empty() || cache.prepare().is_err() {
            return;
        }
        self.keep_tools();
        for (hash, named) in names {
            _ = cache.keep_named(&hash, &named);
        }
    }

    pub(super) fn digest_of_a_tool(&self, path: &Path) -> std::io::Result<String> {
        let stamp = crate::cache::fingerprint(path);
        let name = stamp.map(|stamp| format!("{stamp:016x} {}", path.display()));
        let kept = name.as_ref().and_then(|name| {
            self.tools(|tools| {
                let known = tools.before.get(name).or_else(|| tools.used.get(name));
                let digest = known?.clone();
                drop(tools.used.insert(name.clone(), digest.clone()));
                Some(digest)
            })
        });
        if let Some(digest) = kept.flatten() {
            return Ok(digest);
        }
        let digest = digest_in_pieces(path)?;
        if let Some(name) = name {
            _ = self.tools(|tools| {
                drop(tools.used.insert(name, digest.clone()));
                tools.is_new = true;
            });
        }
        Ok(digest)
    }

    fn digest(&self, path: &Path, name: &str) -> std::io::Result<String> {
        let meta = path.symlink_metadata()?;
        let is_kept = self.results.enabled() && meta.is_file();
        let known = is_kept.then(|| {
            self.results
                .get_or_compute_known(path, name, &FileState::of(path, &meta), |bytes| {
                    Some(hex(&Sha256::digest(bytes?)))
                })
        });
        known
            .flatten()
            .map_or_else(|| super::cache::digest(path), Ok)
    }

    fn together(&self, kinds: Vec<Kind>) -> Result<Together> {
        if let Some(known) = self.seen(|seen| seen.together.get(&kinds).cloned()) {
            return Ok(known);
        }
        let files = self.files()?;
        let wanted = |(name, _): &&(String, PathBuf)| kinds.iter().any(|kind| is_of(name, kind));
        let digested = |(name, path): &'_ (String, PathBuf)| {
            let digest = readable(path, self.digest(path, name), name);
            digest.map(|read| read.map(|(_, digest)| (name.clone(), digest)))
        };
        let read: Read = if rasp_write::has_workers() {
            let files = files.files.par_iter().filter(wanted);
            files
                .filter_map(|file| digested(file).transpose())
                .collect::<Result<_>>()?
        } else {
            let files = files.files.iter().filter(wanted);
            files
                .filter_map(|file| digested(file).transpose())
                .collect::<Result<_>>()?
        };
        drop(self.results.save());
        let together = Together {
            hash: hash_of(&read),
            read: read.into(),
        };
        drop(self.seen(|seen| seen.together.insert(kinds, together.clone())));
        Ok(together)
    }

    fn note(&self, part: Part, folder: &Path, read: &Together, notes: &mut Notes) {
        if notes.are_wanted() {
            let folder = super::place_of(&self.root, folder);
            let source = Source::Read(Arc::clone(&read.read));
            notes.list(part, folder, &read.hash, source);
        }
    }

    fn hashed(&self, kinds: &[Kind]) -> Hashed {
        let ends = kinds.iter().copied().flatten();
        Hashed {
            dir: self.top.clone(),
            inputs: ends.map(|end| format!("**/*{end}")).collect(),
            outputs: Vec::new(),
            listing: super::Listing::WithoutManifests,
        }
    }

    pub(super) fn beside(
        &self,
        kinds: &[Kind],
        hashes: &mut super::Hashes,
        notes: &mut Notes,
    ) -> Result<Vec<String>> {
        let mut parts = Vec::new();
        let mut found = Vec::new();
        if kinds.contains(&NAMES_OF_PYTHON) {
            let files = self.files()?;
            let names = files.files.iter().map(|(name, _)| name);
            let names = names.filter(|name| is_of(name, NAMES_OF_PYTHON));
            if notes.are_wanted() {
                found.extend(names.clone().cloned());
            }
            parts.push(names.fold(String::new(), |all, name| all + name + "\n"));
        }
        if !found.is_empty() {
            let folder = super::place_of(&self.root, &self.top);
            let hash = format!("names {}", hash_of_names(&parts));
            notes.list(Part::Names, folder, &hash, Source::Names(found.into()));
        }
        let Some((wanted, kinds)) = self.wanted(kinds) else {
            return Ok(parts);
        };
        if notes.are_wanted() {
            let together = self.together(kinds.clone())?;
            self.note(Part::Project, &self.top, &together, notes);
        }
        if let Some(known) = hashes.fresh(&wanted) {
            parts.push(known.hash.clone());
            return Ok(parts);
        }
        let mut content = Content::of_kinds(&*self.files()?, |name| {
            kinds.iter().any(|kind| is_of(name, kind))
        });
        content.hash = self.together(kinds)?.hash;
        parts.push(content.hash.clone());
        hashes.insert(wanted, Arc::new(content));
        Ok(parts)
    }

    pub(super) fn wanted(&self, kinds: &[Kind]) -> Option<(Hashed, Vec<Kind>)> {
        let kinds: Vec<Kind> = kinds
            .iter()
            .copied()
            .filter(|kind| *kind != NAMES_OF_PYTHON)
            .collect();
        (!kinds.is_empty()).then(|| (self.hashed(&kinds), kinds))
    }

    pub(super) fn settings_in(&self, folder: &Path, notes: &mut Notes) -> Result<String> {
        let known = self.seen(|seen| seen.folders.get(folder).cloned());
        let together = if let Some(known) = known {
            known
        } else {
            let read = self.read_settings(folder)?;
            let hash = hash_of(&read);
            let last = |name: &str| name.rsplit('/').next().unwrap_or(name).to_owned();
            let read = read
                .iter()
                .map(|(name, digest)| (last(name), digest.clone()));
            let together = Together {
                hash,
                read: read.collect(),
            };
            let kept = together.clone();
            drop(self.seen(|seen| seen.folders.insert(folder.to_path_buf(), kept)));
            together
        };
        self.note(Part::Around, folder, &together, notes);
        Ok(together.hash)
    }

    fn read_settings(&self, folder: &Path) -> Result<Read> {
        let mut files = super::cache::files_in(folder)?;
        files.retain(|path| may_hold_settings(path));
        files.sort();
        let names: Vec<(String, PathBuf)> = files
            .into_iter()
            .map(|path| (crate::engine::relative(&self.top, &path), path))
            .collect();
        names
            .iter()
            .filter_map(|(name, path)| readable(path, super::cache::digest(path), name).transpose())
            .map(|read| read.map(|(name, digest)| (name.to_owned(), digest)))
            .collect()
    }
}

fn is_of(name: &str, kind: Kind) -> bool {
    kind.iter().any(|end| name.ends_with(end))
}

fn readable<'a>(
    path: &Path,
    digest: std::io::Result<String>,
    name: &'a str,
) -> Result<Option<(&'a str, String)>> {
    match digest {
        Ok(digest) => Ok(Some((name, digest))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(anyhow::Error::new(error))
            .with_context(|| format!("cannot read {}", path.display())),
    }
}

fn hash_of_names(parts: &[String]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hex(&hasher.finalize())
}

fn hash_of(read: &[(String, String)]) -> String {
    let mut hasher = Sha256::new();
    for (name, digest) in read {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(digest.as_bytes());
        hasher.update([0]);
    }
    hex(&hasher.finalize())
}

pub(super) fn may_hold_settings_of(path: &Path, step: Step, files: &[String]) -> bool {
    !reads_settings_alone(step, files) || may_hold_settings(path)
}

pub(super) fn reads_settings_alone(step: Step, files: &[String]) -> bool {
    step == Step::Fmt || step == Step::Lint && kinds_beside(files).is_some()
}

pub(super) fn kinds_beside(files: &[String]) -> Option<Vec<Kind>> {
    let known = [TERRAFORM, PROTO, &CHECKED_ONE_BY_ONE];
    if !files
        .iter()
        .all(|file| known.iter().any(|kind| is_of(file, kind)))
    {
        return None;
    }
    let kinds = [TERRAFORM, PROTO, NAMES_OF_PYTHON].into_iter();
    Some(
        kinds
            .filter(|kind| files.iter().any(|file| is_of(file, kind)))
            .collect(),
    )
}

fn names_files(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    SETTINGS_THAT_NAME_FILES
        .iter()
        .any(|start| name.starts_with(start))
}

fn extends_of_javascript(text: &str) -> Option<String> {
    let config: toml::Table = text.parse().ok()?;
    let javascript = config.get("lint")?.get("javascript")?;
    Some(javascript.get("extends")?.to_string())
}

fn text_that_names_files(path: &Path) -> Option<String> {
    let text = rasp_write::own_text(path)?;
    let name = path.file_name()?.to_string_lossy();
    if name == "package.json" {
        let package: serde_json::Value = serde_json::from_str(&text).ok()?;
        return Some(package.get("prettier")?.to_string());
    }
    if crate::config::names_a_file(path.file_name()?) {
        return extends_of_javascript(&text);
    }
    if name == "pyproject.toml" {
        let project: toml::Table = text.parse().ok()?;
        return Some(project.get("tool")?.get("ruff")?.get("extend")?.to_string());
    }
    if name.starts_with("tsconfig") || name.starts_with("jsconfig") {
        let config = crate::lenient_json::parse(&text)?;
        return Some(config.get("extends")?.to_string());
    }
    Some(text)
}

fn config_at(folder: &Path, name: &str) -> Option<PathBuf> {
    let file = [
        "",
        ".json",
        ".js",
        ".cjs",
        ".mjs",
        "/index.js",
        "/index.json",
    ]
    .iter()
    .map(|end| folder.join(format!("{name}{end}")))
    .filter(|path| {
        let ending = path.extension().unwrap_or_default();
        ENDINGS_OF_SETTINGS.iter().any(|known| ending == *known)
    })
    .find(|path| path.is_file())?;
    dunce::canonicalize(file).ok()
}

fn inherited_like(file: &Path, folder: &Path, text: &str) -> Vec<PathBuf> {
    let ending = file.extension().unwrap_or_default();
    if !["yml", "yaml"].iter().any(|known| ending == *known) || !text.contains("inherit_from") {
        return Vec::new();
    }
    let config: Yaml = serde_yaml_ng::from_str(text).unwrap_or_default();
    let named = config.get("inherit_from");
    let all = named.and_then(Yaml::as_sequence).into_iter().flatten();
    named
        .into_iter()
        .chain(all)
        .filter_map(Yaml::as_str)
        .filter(|name| name.contains(['*', '?', '[', '{']))
        .flat_map(|name| far::expanded(folder, name))
        .filter(|path| path.is_file())
        .filter_map(|path| dunce::canonicalize(path).ok())
        .collect()
}

pub(super) fn named_by_settings(settings: Vec<PathBuf>) -> Vec<PathBuf> {
    let settings = settings.into_iter().filter(|path| names_files(path));
    named_behind(settings.filter_map(with_its_text).collect())
}

pub(super) fn named_by_config(config: &Path) -> Vec<PathBuf> {
    let extends = rasp_write::own_text(config).and_then(|text| extends_of_javascript(&text));
    let start = extends.map(|text| (config.to_path_buf(), text));
    named_behind(start.into_iter().collect())
}

fn with_its_text(path: PathBuf) -> Option<(PathBuf, String)> {
    let text = text_that_names_files(&path)?;
    Some((path, text))
}

fn named_behind(mut left: Vec<(PathBuf, String)>) -> Vec<PathBuf> {
    let mut found = BTreeSet::new();
    while let Some((file, text)) = left.pop() {
        let Some(folder) = file.parent() else {
            continue;
        };
        let is_end = |c: char| c.is_whitespace() || "\"'`,()[]{}<>=".contains(c);
        let names: BTreeSet<&str> = text
            .split(['"', '\'', '`', '\n'])
            .chain(text.split(is_end))
            .filter(|name| name.contains(['/', '.']) && !name.contains('*'))
            .collect();
        let paths = names.into_iter().filter_map(|name| config_at(folder, name));
        for path in paths.chain(inherited_like(&file, folder, &text)) {
            if found.insert(path.clone()) {
                left.extend(with_its_text(path));
            }
        }
    }
    found.into_iter().collect()
}

fn links_up(text: &str) -> BTreeSet<&str> {
    const MOST: usize = 12;
    let is_end = |c: char| c.is_whitespace() || "\"'()<>[]#?".contains(c);
    let mut found = BTreeSet::new();
    for line in text.lines() {
        let mut past = 0;
        for (at, _) in line.match_indices("../") {
            if at < past {
                continue;
            }
            let before = line.get(past..at).unwrap_or_default();
            let end = before.rmatch_indices(is_end).next();
            let start = end.map_or(past, |(end, sign)| past + end + sign.len());
            let rest = line.get(start..).unwrap_or_default();
            let stops = rest.match_indices(is_end).map(|(stop, _)| stop);
            let mut names = stops.chain([rest.len()]).take(MOST);
            past = start + names.next().unwrap_or(rest.len());
            found.extend(line.get(start..past));
            found.extend(names.filter_map(|stop| rest.get(..stop)));
        }
    }
    found
}

pub(super) fn targets_outside(
    root: &Path,
    dir: &Path,
    files: &[String],
    notes: &mut Notes,
) -> Vec<String> {
    let mut targets = |file: &String| -> Vec<String> {
        let page = dir.join(file);
        let text = rasp_write::own_text(&page).unwrap_or_default();
        links_up(&text)
            .into_iter()
            .filter_map(|link| {
                let named = percent_encoding::percent_decode_str(link).decode_utf8_lossy();
                let target = crate::engine::without_parents(&page.with_file_name(named.trim_end()));
                let is_outside = !target.starts_with(root);
                is_outside.then(|| {
                    let is_there = target.exists();
                    notes.target(root, &target, is_there);
                    format!("{is_there} {file} {link}")
                })
            })
            .collect()
    };
    let pages = files.iter().filter(|file| is_of(file, PAGES));
    let found: BTreeSet<String> = pages.flat_map(&mut targets).collect();
    found.into_iter().collect()
}

pub(super) fn kinds_read_together(dir: &Path, files: &[String]) -> Vec<Kind> {
    let scripts = files.iter().filter_map(|file| {
        let is_script = Path::new(file).extension().is_none()
            && crate::script::of_file(&dir.join(file)) == Some(ScriptKind::JavaScript);
        is_script.then_some(".js")
    });
    let names: Vec<&str> = files.iter().map(String::as_str).chain(scripts).collect();
    let mut kinds: Vec<Kind> = READ_TOGETHER
        .iter()
        .filter(|(kind, _)| names.iter().any(|name| is_of(name, kind)))
        .flat_map(|(_, read)| *read)
        .copied()
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

pub(super) fn named_in(config: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let parsed = rasp_write::own_text(config).and_then(|text| text.parse::<toml::Table>().ok());
    if let Some((table, root)) = parsed.zip(config.parent()) {
        for (_, value) in table.iter().filter(|(name, _)| *name != "tasks") {
            named(value, root, &mut found);
        }
    }
    found
}

fn named(value: &toml::Value, root: &Path, files: &mut Vec<PathBuf>) {
    match value {
        toml::Value::String(name) => {
            files.extend(Some(root.join(name)).filter(|path| path.is_file()));
        }
        toml::Value::Array(values) => {
            for value in values {
                named(value, root, files);
            }
        }
        toml::Value::Table(values) => {
            for value in values.values() {
                named(value, root, files);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::{Around, C, Notes, PROTO, SHELL, TERRAFORM, hash_of, links_up};
    use crate::cache::{FileState, ResultCache};

    fn around(folder: &Path, store: &Path) -> Around {
        Around {
            results: ResultCache::at(store.to_path_buf(), 0),
            ..Around::new(folder)
        }
    }

    fn wait_until_settled(path: &Path) -> FileState {
        loop {
            let state = FileState::of(path, &std::fs::metadata(path).unwrap());
            if state.stamp.known() {
                return state;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn hash(around: &Around) -> String {
        around
            .together(vec![TERRAFORM, PROTO, SHELL, C])
            .unwrap()
            .hash
    }

    #[test]
    fn a_link_may_hold_spaces_and_a_long_line_keeps_little() {
        let found =
            links_up("# A\n\n[a](<../far/a b (1).txt>) and\u{a0}[b](../c.txt#d)\u{3000}../d.txt\n");
        for name in ["../far/a b (1).txt", "../c.txt", "../d.txt"] {
            assert!(found.contains(name), "{name}: {found:?}");
        }
        let line = "<a href=\"../shop/prices.html\">a</a>".repeat(5_000);
        let kept: usize = links_up(&line).into_iter().map(str::len).sum();
        assert!(kept < 20_000, "{kept}");
    }

    #[test]
    fn a_file_that_did_not_change_is_not_read_again_by_a_later_run() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.sh");
        std::fs::write(&file, "echo a\n").unwrap();
        let state = wait_until_settled(&file);
        let first = around(folder.path(), store.path());
        let kept = first
            .results
            .get_or_compute_known(&file, "a.sh", &state, |_| Some("kept".to_owned()));
        assert_eq!(kept.as_deref(), Some("kept"));
        first.results.save().unwrap();
        let later = hash(&around(folder.path(), store.path()));
        let unread = hash_of(&[("a.sh".to_owned(), "kept".to_owned())]);
        assert_eq!(later, unread, "the file was read again");
        std::fs::write(&file, "echo b\n").unwrap();
        assert_ne!(hash(&around(folder.path(), store.path())), unread);
    }

    #[test]
    fn the_tools_of_the_last_run_are_kept_in_one_file_and_nowhere_else() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let cache = root.join(".rasp/cache");
        std::fs::create_dir_all(cache.join("runs")).unwrap();
        let tool = |name: &str| {
            let path = root.join(name);
            std::fs::write(&path, name).unwrap();
            _ = wait_until_settled(&path);
            path
        };
        let [brewer, grinder, kettle] = ["brewer", "grinder", "kettle"].map(tool);
        let digests = |tools: &[&Path]| {
            let around = Around::new(root);
            let digests = tools.iter().map(|tool| around.digest_of_a_tool(tool));
            let digests: Vec<String> = digests.map(Result::unwrap).collect();
            around.keep_tools();
            digests
        };
        let kept = || std::fs::read_to_string(cache.join(super::TOOLS)).unwrap();
        let first = digests(&[&brewer, &grinder]);
        let marked = kept().replace(&first[0], "kept");
        std::fs::write(cache.join(super::TOOLS), marked).unwrap();
        assert_eq!(digests(&[&brewer]), ["kept"], "it was read again");
        assert!(kept().contains("grinder"), "nothing new, nothing written");
        drop(digests(&[&brewer, &kettle]));
        assert!(kept().contains("brewer") && kept().contains("kettle"));
        assert!(!kept().contains("grinder"), "only what the run used");
        let names = |folder: &Path| {
            let entries = std::fs::read_dir(folder).unwrap();
            let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&root.join(".rasp")), ["cache"]);
        assert_eq!(names(&cache), ["runs", super::TOOLS]);
    }

    #[test]
    fn tasks_that_start_together_look_into_the_repository_once() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let write = |name: &str| std::fs::write(folder.path().join(name), "a").unwrap();
        write("a.sh");
        write("a.tf");
        write("ruff.toml");
        let around = around(folder.path(), store.path());
        let settings = around
            .settings_in(folder.path(), &mut Notes::none())
            .unwrap();
        let (terraform, shell) = (TERRAFORM, SHELL);
        let first = around.together(vec![shell]).unwrap().hash;
        write("b.sh");
        write("b.tf");
        write("rasp.toml");
        let a = &["a.sh".to_owned(), "a.tf".to_owned()];
        let names = |around: &Around| {
            let files = around.files().unwrap();
            let names = files.files.iter().map(|(name, _)| name.clone());
            names
                .filter(|name| {
                    [TERRAFORM, SHELL]
                        .iter()
                        .any(|kind| super::is_of(name, kind))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&around), a);
        let both = around.together(vec![terraform, shell]).unwrap().hash;
        assert_eq!(around.together(vec![shell]).unwrap().hash, first);
        assert_eq!(
            around
                .settings_in(folder.path(), &mut Notes::none())
                .unwrap(),
            settings
        );
        around.forget();
        assert_eq!(names(&around), ["a.sh", "a.tf", "b.sh", "b.tf"]);
        assert_ne!(around.together(vec![shell]).unwrap().hash, first);
        assert_ne!(around.together(vec![terraform, shell]).unwrap().hash, both);
        assert_ne!(
            around
                .settings_in(folder.path(), &mut Notes::none())
                .unwrap(),
            settings
        );
    }

    #[test]
    fn a_tool_is_read_once_in_a_run() {
        let folder = tempfile::tempdir().unwrap();
        let tool = folder.path().join("kettle");
        std::fs::write(&tool, "kettle").unwrap();
        _ = wait_until_settled(&tool);
        let around = Around::new(folder.path());
        let first = around.digest_of_a_tool(&tool).unwrap();
        _ = around.tools(|tools| {
            for digest in tools.used.values_mut() {
                assert_eq!(*digest, first);
                "kept".clone_into(digest);
            }
        });
        assert_eq!(around.digest_of_a_tool(&tool).unwrap(), "kept");
        std::fs::write(&tool, "kettles").unwrap();
        assert_ne!(around.digest_of_a_tool(&tool).unwrap(), "kept");
    }

    #[test]
    fn a_kept_digest_ends_with_every_change_of_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.tf");
        std::fs::write(&file, "a = 1\n").unwrap();
        let time = std::fs::metadata(&file).unwrap().modified().unwrap();
        _ = wait_until_settled(&file);
        let hash = || hash(&around(folder.path(), store.path()));
        let first = hash();
        assert_eq!(hash(), first, "nothing changed");
        std::fs::write(&file, "a = 2\n").unwrap();
        if cfg!(unix) {
            let opened = std::fs::File::options().write(true).open(&file).unwrap();
            opened.set_modified(time).unwrap();
        }
        assert_ne!(hash(), first, "the same length and time, other content");
        std::fs::write(&file, "a = 1\n").unwrap();
        assert_eq!(hash(), first, "the old content");
        std::fs::rename(&file, folder.path().join("b.tf")).unwrap();
        assert_ne!(hash(), first, "another name");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_read_every_time() {
        let folder = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let (file, link) = (folder.path().join("a.txt"), folder.path().join("a.sh"));
        std::fs::write(&file, "echo a\n").unwrap();
        std::os::unix::fs::symlink("a.txt", &link).unwrap();
        let hash = || hash(&around(folder.path(), store.path()));
        let first = hash();
        std::fs::write(&file, "echo b\n").unwrap();
        let second = hash();
        assert_ne!(second, first, "the file behind the link changed");
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("b.txt", &link).unwrap();
        assert_ne!(hash(), second, "the link leads nowhere");
    }
}
