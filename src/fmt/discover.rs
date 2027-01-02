use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result, anyhow, bail};
use globset::{GlobBuilder, GlobMatcher};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde_json::{Map, Value};

use super::editorconfig::{self, EditorConfig};
use super::node_config::NodeError;
use super::options::{
    ArrowParens, AstroCompressHtml, EmbeddedFormatting, EndOfLine, Expand, ObjectWrap,
    OperatorPosition, Options, Parser, QuoteProps, Style, TrailingComma, WhitespaceSensitivity,
};
use rustc_hash::FxHashMap;

use crate::config::{FmtConfig, Home, Tree};
use crate::deadcode::glob::{self, Glob};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    Script,
    Json,
    Css,
    Html,
    Svelte,
    Handlebars,
    Markdown,
    Yaml,
    Toml,
    Graphql,
    Python,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Defaults,
    Prettier,
    Oxfmt,
    Biome,
}

const PRETTIER_FILES: &[&str] = &[
    "package.json",
    "package.yaml",
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    ".prettierrc.json5",
    ".prettierrc.js",
    ".prettierrc.ts",
    ".prettierrc.mjs",
    ".prettierrc.mts",
    ".prettierrc.cjs",
    ".prettierrc.cts",
    "prettier.config.js",
    "prettier.config.ts",
    "prettier.config.mjs",
    "prettier.config.mts",
    "prettier.config.cjs",
    "prettier.config.cts",
    ".prettierrc.toml",
];

const OXFMT_FILES: &[&str] = &[
    ".oxfmtrc.json",
    ".oxfmtrc.jsonc",
    "oxfmt.config.ts",
    "oxfmt.config.mts",
];

const FIRST_LETTERS: [u8; 4] = *b".bop";

pub(crate) const BIOME_FILES: &[&str] =
    &["biome.json", "biome.jsonc", ".biome.json", ".biome.jsonc"];

pub(crate) fn is_formatter_config(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            PRETTIER_FILES.contains(&name)
                || OXFMT_FILES.contains(&name)
                || BIOME_FILES.contains(&name)
                || name.starts_with(".prettierrc")
                || name.starts_with("prettier.config.")
                || name.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(
                        ext,
                        "json"
                            | "json5"
                            | "jsonc"
                            | "yaml"
                            | "yml"
                            | "js"
                            | "cjs"
                            | "mjs"
                            | "ts"
                            | "cts"
                            | "mts"
                    )
                })
        })
}

#[derive(Debug)]
struct Rule {
    negated: bool,
    glob: GlobMatcher,
    base_name: bool,
}

#[derive(Debug)]
struct Matcher {
    dir: PathBuf,
    rules: Vec<Rule>,
    folders: bool,
}

impl Matcher {
    fn new(dir: &Path, patterns: &[(bool, String)], folders: bool) -> Result<Self> {
        let mut rules = Vec::new();
        for (negated, pattern) in patterns {
            let base_name = !folders && !pattern.contains('/');
            let pattern = pattern.trim_start_matches("./");
            let glob = GlobBuilder::new(pattern.trim_end_matches('/'))
                .literal_separator(true)
                .backslash_escape(true)
                .build()
                .with_context(|| format!("invalid glob `{pattern}`"))?
                .compile_matcher();
            rules.push(Rule {
                negated: *negated,
                glob,
                base_name,
            });
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            rules,
            folders,
        })
    }

    fn matches(&self, path: &Path) -> bool {
        let Some(rel) = crate::engine::below(&self.dir, path) else {
            return false;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_owned();
        let mut candidates = vec![rel.clone()];
        if self.folders {
            let mut prefix = String::new();
            let mut parts = rel.split('/').peekable();
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    break;
                }
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part);
                candidates.push(prefix.clone());
            }
        }
        let mut state = self.rules.first().is_some_and(|rule| rule.negated);
        for rule in &self.rules {
            let hit = if rule.base_name {
                rule.glob.is_match(&name) || rule.glob.is_match(&rel)
            } else {
                candidates.iter().any(|c| rule.glob.is_match(c))
            };
            if hit {
                state = !rule.negated;
            }
        }
        state
    }
}

#[derive(Debug)]
struct PrettierPattern {
    text: String,
    negated: bool,
    glob: Option<Glob>,
}

impl PrettierPattern {
    fn new(pattern: String) -> Self {
        let body = pattern
            .strip_prefix('!')
            .filter(|body| !body.starts_with('('));
        let glob = body.unwrap_or(&pattern);
        Self {
            negated: body.is_some(),
            glob: glob::compile(glob.strip_prefix("./").unwrap_or(glob)),
            text: pattern,
        }
    }

    fn matches(&self, path: &str, tested: &str) -> bool {
        self.text == path
            || self
                .glob
                .as_ref()
                .is_some_and(|glob| glob.is_match(tested) != self.negated)
    }
}

#[derive(Debug)]
struct PrettierFiles {
    dir: PathBuf,
    files: Vec<PrettierPattern>,
    excluded: Vec<PrettierPattern>,
}

impl PrettierFiles {
    fn matches(&self, path: &Path) -> bool {
        let Some(rel) = crate::engine::below(&self.dir, path) else {
            return false;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let name = rel.rsplit('/').next().unwrap_or(&rel);
        let any = |patterns: &[PrettierPattern], tested: &str, with_slash: Option<bool>| {
            patterns
                .iter()
                .filter(|pattern| {
                    with_slash.is_none_or(|slash| pattern.text.contains('/') == slash)
                })
                .any(|pattern| pattern.matches(&rel, tested))
        };
        [(name, false), (rel.as_str(), true)]
            .into_iter()
            .any(|(tested, with_slash)| {
                any(&self.files, tested, Some(with_slash)) && !any(&self.excluded, tested, None)
            })
    }
}

#[derive(Debug)]
enum Files {
    Rasp(Matcher),
    Prettier(PrettierFiles),
}

impl Files {
    fn matches(&self, path: &Path) -> bool {
        match self {
            Self::Rasp(matcher) => matcher.matches(path),
            Self::Prettier(files) => files.matches(path),
        }
    }
}

#[derive(Debug)]
struct Layer {
    groups: Option<Vec<Group>>,
    matcher: Option<Files>,
    options: Options,
    enabled: Option<bool>,
}

impl Layer {
    fn applies(&self, path: &Path, group: Group) -> bool {
        self.groups
            .as_ref()
            .is_none_or(|groups| groups.contains(&group))
            && self.matcher.as_ref().is_none_or(|m| m.matches(path))
    }
}

#[derive(Debug)]
pub(crate) struct External {
    origin: Origin,
    path: PathBuf,
    base: Options,
    layers: Vec<Layer>,
    includes: Vec<Matcher>,
    ignores: Option<Gitignore>,
    editorconfig: bool,
    of_biome: OfBiome,
}

#[derive(Debug, Default)]
struct OfBiome {
    places: Vec<Matcher>,
    editorconfig: Option<EditorConfig>,
    formats_whole_components: bool,
}

impl External {
    fn enabled_for(&self, path: &Path, group: Group) -> bool {
        !self
            .ignores
            .iter()
            .any(|ignore| ignores(ignore, path, false))
            && self.includes.iter().all(|m| m.matches(path))
            && self
                .layers
                .iter()
                .filter(|layer| layer.applies(path, group))
                .fold(true, |enabled, layer| layer.enabled.unwrap_or(enabled))
    }

    fn leaves_out(&self, path: &Path) -> bool {
        let of_paths = self.layers.iter().filter(|layer| layer.matcher.is_some());
        let last = of_paths
            .filter(|layer| layer.groups.is_none())
            .filter(|layer| layer.matcher.as_ref().is_some_and(|m| m.matches(path)))
            .filter_map(|layer| layer.enabled)
            .next_back();
        self.origin == Origin::Biome
            && (last == Some(false) || !self.of_biome.places.iter().all(|m| m.matches(path)))
    }

    fn is_component(path: &Path) -> bool {
        path.extension().is_some_and(|ext| {
            ["vue", "svelte", "astro"]
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
    }

    fn formats_only_scripts_of(&self, path: &Path, group: Group) -> bool {
        self.origin == Origin::Biome
            && matches!(group, Group::Html | Group::Svelte)
            && Self::is_component(path)
            && !self.of_biome.formats_whole_components
    }

    fn formats_the_script_of(&self, path: &Path, group: Group) -> bool {
        cfg!(feature = "js")
            && self.formats_only_scripts_of(path, group)
            && self.enabled_for(path, Group::Script)
    }

    fn indents_scripts(&self, path: &Path) -> bool {
        self.layers
            .iter()
            .filter(|layer| layer.applies(path, Group::Html))
            .filter_map(|layer| layer.options.vue_indent_script_and_style)
            .next_back()
            == Some(true)
    }

    fn biome_formats(&self, path: &Path, group: Group) -> bool {
        let css_file = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("css"));
        biome_formats(group)
            && (group != Group::Css || css_file)
            && !self.formats_only_scripts_of(path, group)
            && self.enabled_for(path, group)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub(crate) options: Options,
    pub(crate) skip: bool,
    pub(crate) foreign_to_biome: bool,
    pub(crate) origin: Origin,
    pub(crate) source: Option<PathBuf>,
    pub(crate) by_table: Option<String>,
}

const TABLES: [(Group, &str); 11] = [
    (Group::Python, "[fmt.python]"),
    (Group::Script, "[fmt.javascript]"),
    (Group::Json, "[fmt.json]"),
    (Group::Markdown, "[fmt.markdown]"),
    (Group::Css, "[fmt.css]"),
    (Group::Html, "[fmt.html]"),
    (Group::Svelte, "[fmt.html]"),
    (Group::Handlebars, "[fmt.html]"),
    (Group::Yaml, "[fmt.yaml]"),
    (Group::Toml, "[fmt.toml]"),
    (Group::Graphql, "[fmt.graphql]"),
];

pub(crate) fn size_of(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |file| file.len())
}

pub(crate) fn python_turned_off(home: &Home, path: &Path) -> bool {
    rasp_layers(&home.base, &home.config.fmt, &mut Vec::new())
        .is_ok_and(|own| own.turned_off_by(path, Group::Python).is_some())
}

#[derive(Debug)]
struct RaspLayers {
    style: Option<Style>,
    strict: bool,
    biome: Arc<External>,
    excluded: Gitignore,
    global: Options,
    sections: FxHashMap<Group, Options>,
    overrides: Vec<(Matcher, Options)>,
}

impl RaspLayers {
    fn turned_off_by(&self, path: &Path, group: Group) -> Option<String> {
        let section = self.sections.get(&group).and_then(|own| own.enabled);
        let of_section = || {
            let known = TABLES.iter().find(|(known, _)| *known == group);
            known.map_or("[fmt]", |found| found.1)
        };
        let last = self
            .overrides
            .iter()
            .rev()
            .filter(|(matcher, _)| matcher.matches(path))
            .find_map(|(_, options)| Some((options.enabled?, "[[fmt.overrides]]")));
        let (is_on, table) = last
            .or_else(|| section.map(|is_on| (is_on, of_section())))
            .or_else(|| self.global.enabled.map(|is_on| (is_on, "[fmt]")))?;
        (!is_on).then(|| crate::skipped::turned_off_by(table))
    }

    fn leaves_out(&self, path: &Path, group: Group, size: impl FnOnce() -> u64) -> Option<String> {
        if let Some(reason) = self.turned_off_by(path, group) {
            return Some(reason);
        }
        let mut options = Options::default();
        self.lay_over(&mut options, path, group);
        let most = options.max_size?;
        (size() > most).then(|| crate::skipped::TOO_LARGE_FOR_FMT.to_owned())
    }

    fn may_leave_out(&self, group: Group) -> bool {
        let may = |own: &Options| own.enabled == Some(false) || own.max_size.is_some();
        may(&self.global)
            || self.sections.get(&group).is_some_and(may)
            || self.overrides.iter().any(|(_, options)| may(options))
    }

    fn lay_over(&self, options: &mut Options, path: &Path, group: Group) {
        options.layer(&self.global);
        if let Some(section) = self.sections.get(&group) {
            options.layer(section);
        }
        for (matcher, layer) in &self.overrides {
            if matcher.matches(path) {
                options.layer(layer);
            }
        }
    }

    fn turns_on(&self, path: &Path, group: Group) -> Option<bool> {
        let mut options = Options::default();
        self.lay_over(&mut options, path, group);
        options.enabled
    }

    fn asks_for(&self, path: &Path, group: Group, strict: bool) -> bool {
        self.turns_on(path, group)
            .unwrap_or_else(|| strict || self.strict || self.sections.contains_key(&group))
    }
}

#[derive(Debug)]
pub(crate) enum Discovery {
    Auto,
    Off,
    Fixed(Arc<External>),
}

#[derive(Debug, Clone)]
pub(crate) struct ConfigError {
    pub(crate) path: PathBuf,
    pub(crate) reason: String,
    message: String,
}

impl ConfigError {
    pub(crate) fn new(path: PathBuf, reason: String) -> Self {
        let message = format!("{}: {reason}", path.display());
        Self {
            path,
            reason,
            message,
        }
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ConfigError {}

type Found = Result<Option<Arc<External>>, ConfigError>;

fn reason_of(error: &anyhow::Error) -> String {
    let causes: Vec<String> = error.chain().map(ToString::to_string).collect();
    match causes.as_slice() {
        [_, below @ ..] if !below.is_empty() => below.join(": "),
        _ => causes.concat(),
    }
}

pub(crate) fn in_helm_templates(path: &Path) -> bool {
    if path
        .to_str()
        .is_some_and(|path| !path.contains("templates"))
    {
        return false;
    }
    path.ancestors().skip(1).any(|dir| {
        dir.ends_with("templates")
            && dir
                .parent()
                .is_some_and(|chart| chart.join("Chart.yaml").is_file())
    })
}

#[derive(Debug)]
pub(crate) struct Resolver {
    discovery: Discovery,
    strict: bool,
    tree: Arc<Tree>,
    shared: OnceLock<Arc<Home>>,
    rasp: Mutex<FxHashMap<usize, Arc<RaspLayers>>>,
    cache: Mutex<FxHashMap<PathBuf, Found>>,
    prettier_cache: Mutex<FxHashMap<PathBuf, Found>>,
    python_sites: Mutex<FxHashMap<PathBuf, Arc<[PathBuf]>>>,
    editorconfigs: Mutex<FxHashMap<PathBuf, Arc<[Arc<EditorConfig>]>>>,
    own_editorconfigs: Mutex<FxHashMap<PathBuf, Option<Arc<EditorConfig>>>>,
    #[cfg(feature = "js")]
    astro_projects: Mutex<FxHashMap<PathBuf, Option<AstroCompressHtml>>>,
    ignores: Vec<Gitignore>,
    notes: Mutex<BTreeSet<String>>,
    left: Mutex<Option<String>>,
    untouched: Mutex<Option<String>>,
    pub(crate) blocks: crate::python::Blocks,
}

pub(crate) fn ignore_files(root: &Path, given: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let find = |path: &PathBuf| {
        let from_here = crate::canonical::named(path)?;
        let from_root = root.join(path);
        if from_here.exists() {
            Ok(from_here)
        } else if from_root.exists() {
            Ok(from_root)
        } else {
            bail!("--ignore-path {} does not exist", from_here.display())
        }
    };
    given.iter().map(find).collect()
}

impl Resolver {
    pub(crate) fn with_blocks(self, blocks: crate::python::Blocks) -> Self {
        Self { blocks, ..self }
    }

    pub(crate) fn with_strict(self, strict: bool) -> Self {
        Self {
            strict: self.strict || strict,
            ..self
        }
    }

    pub(crate) fn new(
        root: &Path,
        tree: Arc<Tree>,
        discovery: Discovery,
        ignore_paths: &[PathBuf],
    ) -> Result<Self> {
        let mut ignores = Vec::new();
        let paths = if ignore_paths.is_empty() {
            vec![root.join(".prettierignore")]
        } else {
            ignore_files(root, ignore_paths)?
        };
        for path in paths {
            if rasp_write::is_file(&path) {
                let dir = path.parent().unwrap_or(root);
                let mut builder = GitignoreBuilder::new(dir);
                _ = builder.case_insensitive(true)?;
                let added = rasp_write::once_let_go(&path, || {
                    let error = builder.add(&path);
                    let refused = error.as_ref().and_then(ignore::Error::io_error);
                    let refused = refused.and_then(rasp_write::may_pass);
                    refused.map_or(Ok(error), Err)
                })?;
                if let Some(error) = added {
                    bail!("invalid ignore file {}: {error}", path.display());
                }
                ignores.push(builder.build()?);
            }
        }
        Ok(Self {
            discovery,
            strict: crate::strict::requested(false, false),
            tree,
            shared: OnceLock::new(),
            rasp: Mutex::new(FxHashMap::default()),
            cache: Mutex::new(FxHashMap::default()),
            prettier_cache: Mutex::new(FxHashMap::default()),
            python_sites: Mutex::new(FxHashMap::default()),
            editorconfigs: Mutex::new(FxHashMap::default()),
            own_editorconfigs: Mutex::new(FxHashMap::default()),
            #[cfg(feature = "js")]
            astro_projects: Mutex::new(FxHashMap::default()),
            ignores,
            notes: Mutex::new(BTreeSet::new()),
            left: Mutex::new(None),
            untouched: Mutex::new(None),
            blocks: crate::python::Blocks::default(),
        })
    }

    pub(crate) fn explicit(path: &Path) -> Result<Arc<External>> {
        let mut notes = Vec::new();
        let external = load(path, &mut notes)?
            .with_context(|| format!("{} holds no formatter configuration", path.display()))?;
        Ok(Arc::new(external))
    }

    pub(crate) fn notes(&self) -> Vec<String> {
        self.notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    fn note(&self, more: Vec<String>, origin: &Path) {
        if more.is_empty() {
            return;
        }
        self.notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(
                more.into_iter()
                    .map(|note| format!("{}: {note}", origin.display())),
            );
    }

    pub(crate) fn leave(&self, rel: &str, reason: &str) {
        *self.left.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(super::stable::unchecked(reason));
        self.skip(rel, reason);
    }

    pub(crate) fn skip(&self, rel: &str, reason: &str) {
        self.keep(reason);
        self.warn(super::left_unformatted(rel, reason));
    }

    pub(crate) fn keep(&self, reason: &str) {
        *self
            .untouched
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(reason.to_owned());
    }

    pub(crate) fn untouched(&self) -> Option<String> {
        self.untouched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn unchecked(&self) -> Option<String> {
        self.left
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn warn(&self, note: String) {
        self.notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend([note]);
    }

    pub(crate) fn ignored(&self, path: &Path) -> bool {
        self.is_listed(path, false) || in_helm_templates(path)
    }

    pub(crate) fn python_left_out(
        &self,
        path: &Path,
        size: impl FnOnce() -> u64,
    ) -> Option<String> {
        let may_leave_out = |own: &Arc<RaspLayers>| own.may_leave_out(Group::Python);
        let path = std::path::absolute(path).ok()?;
        let own = self.rasp_for(&path).ok()?.filter(may_leave_out)?;
        let real = path.canonicalize().unwrap_or(path);
        own.leaves_out(&real, Group::Python, size)
    }

    pub(crate) fn external_left_out(
        &self,
        path: &Path,
        size: impl FnOnce() -> u64,
    ) -> Option<String> {
        self.rasp_for(path)
            .ok()??
            .leaves_out(path, Group::External, size)
    }

    pub(crate) fn excluded(&self, path: &Path) -> bool {
        self.rasp_for(path)
            .is_ok_and(|own| own.is_some_and(|own| ignores(&own.excluded, path, false)))
    }

    pub(crate) fn is_listed(&self, path: &Path, is_dir: bool) -> bool {
        self.ignores
            .iter()
            .any(|ignore| ignores(ignore, path, is_dir))
    }

    pub(crate) fn listed_in(&self, path: &Path, is_dir: bool) -> Option<PathBuf> {
        self.ignores
            .iter()
            .find_map(|ignore| ignored_by(ignore, path, is_dir))
    }

    fn external_for(&self, dir: &Path) -> Found {
        self.find(dir, true)
    }

    fn prettier_for(&self, dir: &Path) -> Found {
        self.find(dir, false)
    }

    fn find(&self, dir: &Path, with_biome: bool) -> Found {
        let cache = if with_biome {
            &self.cache
        } else {
            &self.prettier_cache
        };
        if let Some(found) = cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
        {
            return found.clone();
        }
        let mut notes = Vec::new();
        let mut found = Ok(None);
        let biome_files: &[&str] = if with_biome { BIOME_FILES } else { &[] };
        let names = OXFMT_FILES.iter().chain(PRETTIER_FILES).chain(biome_files);
        for name in present(dir, names.copied().collect()) {
            let candidate = dir.join(name);
            if !rasp_write::is_file(&candidate) {
                continue;
            }
            match load(&candidate, &mut notes) {
                Ok(Some(external)) => {
                    found = Ok(Some(Arc::new(external)));
                    break;
                }
                Ok(None) => {}
                Err(error) => {
                    found = Err(ConfigError {
                        path: candidate,
                        reason: reason_of(&error),
                        message: format!("{error:#}"),
                    });
                    break;
                }
            }
        }
        self.note(notes, dir);
        let found = match found {
            Ok(None) => dir
                .parent()
                .map_or(Ok(None), |parent| self.find(parent, with_biome)),
            other => other,
        };
        drop(
            cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(dir.to_path_buf(), found.clone()),
        );
        found
    }

    fn own_editorconfig(&self, dir: &Path) -> Option<Arc<EditorConfig>> {
        if let Some(found) = self
            .own_editorconfigs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
        {
            return found.clone();
        }
        let found = EditorConfig::read(&dir.join(".editorconfig")).map(Arc::new);
        drop(
            self.own_editorconfigs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(dir.to_path_buf(), found.clone()),
        );
        found
    }

    fn editorconfigs(&self, dir: &Path) -> Arc<[Arc<EditorConfig>]> {
        if let Some(found) = self
            .editorconfigs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
        {
            return Arc::clone(found);
        }
        let own = self.own_editorconfig(dir);
        let above = dir
            .parent()
            .filter(|_| !own.as_ref().is_some_and(|own| own.root))
            .map_or_default(|parent| self.editorconfigs(parent));
        let found = match own {
            Some(own) => above.iter().cloned().chain([own]).collect(),
            None => above,
        };
        drop(
            self.editorconfigs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(dir.to_path_buf(), Arc::clone(&found)),
        );
        found
    }

    pub(crate) fn share(&self, home: Arc<Home>) {
        drop(self.shared.set(home));
    }

    pub(crate) fn home(&self, path: &Path) -> Result<Arc<Home>> {
        if let Some(home) = self.shared.get() {
            return Ok(Arc::clone(home));
        }
        self.tree.home(path.parent().unwrap_or(path))
    }

    pub(crate) fn included(&self, path: &Path) -> Result<crate::keep::Included> {
        Ok((&self.home(path)?.config.fix).into())
    }

    fn rasp_for(&self, path: &Path) -> Result<Option<Arc<RaspLayers>>> {
        if matches!(self.discovery, Discovery::Off) {
            return Ok(None);
        }
        let home = self.home(path)?;
        let key = Arc::as_ptr(&home).addr();
        if let Some(found) = self
            .rasp
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return Ok(Some(Arc::clone(found)));
        }
        let mut notes = Vec::new();
        let layers = Arc::new(rasp_layers(&home.base, &home.config.fmt, &mut notes)?);
        self.notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(notes);
        drop(
            self.rasp
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key, Arc::clone(&layers)),
        );
        Ok(Some(layers))
    }

    fn python_site_pages(&self, dir: &Path) -> Arc<[PathBuf]> {
        if let Some(found) = self
            .python_sites
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
        {
            return Arc::clone(found);
        }
        let pages = site_pages(dir);
        let found = match dir.parent() {
            Some(parent) if pages.is_empty() => self.python_site_pages(parent),
            _ => pages.into(),
        };
        drop(
            self.python_sites
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(dir.to_path_buf(), Arc::clone(&found)),
        );
        found
    }

    #[cfg(feature = "js")]
    fn astro_compress_html(&self, dir: &Path) -> Option<AstroCompressHtml> {
        if let Some(&found) = self
            .astro_projects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(dir)
        {
            return found;
        }
        let found =
            super::astro::compress_html(dir).or_else(|| self.astro_compress_html(dir.parent()?));
        _ = self
            .astro_projects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(dir.to_path_buf(), found);
        found
    }

    pub(crate) fn resolve_file(&self, path: &Path, group: Group) -> Result<Resolved> {
        self.resolve_sized(path, group, || size_of(path))
    }

    pub(crate) fn resolve_sized(
        &self,
        path: &Path,
        group: Group,
        size: impl FnOnce() -> u64,
    ) -> Result<Resolved> {
        let mut found = self.resolve(path, group)?;
        if !found.skip
            && let Some(limit) = found.options.max_size
            && size() > limit
        {
            found.skip = true;
            if !found.source.as_deref().is_some_and(is_biome_config) {
                found.by_table = Some(crate::skipped::TOO_LARGE_FOR_FMT.to_owned());
            }
            let config = found
                .source
                .as_deref()
                .filter(|config| is_biome_config(config));
            let setting = config.map_or_else(
                || "`max_size` in rasp.toml".to_owned(),
                |config| format!("`files.maxSize` in {}", config.display()),
            );
            self.warn(format!(
                "{} is larger than the {limit} bytes of {setting} and is not formatted",
                path.display()
            ));
        }
        Ok(found)
    }

    fn external_of(
        &self,
        path: &Path,
        group: Group,
        own: Option<&RaspLayers>,
    ) -> Result<Option<Arc<External>>> {
        let dir = path.parent().unwrap_or(path);
        let is_asked_for = || {
            !biome_formats(group)
                && own.map_or(self.strict, |own| own.asks_for(path, group, self.strict))
        };
        let is_left_out = |biome: &Arc<External>| {
            biome.leaves_out(path) && own.and_then(|own| own.turns_on(path, group)) != Some(true)
        };
        Ok(match &self.discovery {
            Discovery::Off => None,
            Discovery::Fixed(biome)
                if biome.origin == Origin::Biome && is_asked_for() && !is_left_out(biome) =>
            {
                None
            }
            Discovery::Fixed(external) => Some(Arc::clone(external)),
            Discovery::Auto if is_asked_for() => match self.prettier_for(dir)? {
                None if own.is_none_or(|own| own.style.is_none()) => {
                    self.external_for(dir)?.filter(is_left_out)
                }
                found => found,
            },
            Discovery::Auto => {
                let found = match own.and_then(|own| own.style) {
                    Some(Style::Biome) => own.map(|own| Arc::clone(&own.biome)),
                    Some(Style::Prettier) => self.prettier_for(dir)?,
                    None => self.external_for(dir)?,
                };
                match found {
                    Some(biome)
                        if biome.origin == Origin::Biome && !biome.biome_formats(path, group) =>
                    {
                        self.prettier_for(dir)?.or(Some(biome))
                    }
                    other => other,
                }
            }
        })
    }

    pub(crate) fn resolve(&self, path: &Path, kind: Group) -> Result<Resolved> {
        let mut group = kind;
        let mut options = Options::default();
        if group == Group::Python {
            options.print_width = Some(88);
            options.tab_width = Some(4);
        }
        let dir = path.parent().unwrap_or(path);
        #[cfg(feature = "js")]
        if path.extension().is_some_and(|ext| ext == "astro") {
            options.astro_compress_html = self.astro_compress_html(dir);
            unless_unread(dir, super::astro::decides)?;
        }
        let own = self.rasp_for(path)?;
        let external = self.external_of(path, group, own.as_deref())?;
        let is_a_script = external
            .as_ref()
            .is_some_and(|external| external.formats_the_script_of(path, group));
        if is_a_script {
            group = Group::Script;
        }
        let mut skip = false;
        let mut is_off = false;
        let mut foreign_to_biome = false;
        let mut origin = Origin::Defaults;
        let mut source = None;
        let discovers = !matches!(self.discovery, Discovery::Off);
        let editorconfig = external
            .as_ref()
            .map_or(discovers, |external| external.editorconfig);
        if let Some(external) = external.as_ref().filter(|_| group != Group::Python) {
            origin = external.origin;
            source = Some(external.path.clone());
            options.layer(&external.base);
        }
        if editorconfig {
            let unlimited =
                !matches!(origin, Origin::Biome | Origin::Oxfmt) && group != Group::Python;
            let read = |dir: &Path| self.own_editorconfig(dir);
            let mut above = external
                .iter()
                .flat_map(|external| external.path.ancestors().skip(1));
            let configs = match origin {
                Origin::Biome => Arc::default(),
                Origin::Oxfmt => above.find_map(read).into_iter().collect(),
                Origin::Defaults | Origin::Prettier => self.editorconfigs(dir),
            };
            unless_unread(dir, |name| name == ".editorconfig")?;
            options.layer(&editorconfig_options(path, &configs, unlimited));
        }
        if let Some(external) = external.as_ref().filter(|_| group != Group::Python) {
            let is_foreign = external.origin == Origin::Biome && !biome_formats(group);
            foreign_to_biome = is_foreign && !external.leaves_out(path);
            skip |= is_foreign;
            let own = external.of_biome.editorconfig.as_ref();
            if let Some(own) = own {
                options.layer(&biome_editorconfig(&own.for_every_file()));
            }
            let (overrides, layers): (Vec<&Layer>, Vec<&Layer>) = external
                .layers
                .iter()
                .filter(|layer| layer.applies(path, group))
                .partition(|layer| layer.matcher.is_some());
            for layer in layers {
                options.layer(&layer.options);
            }
            if let Some(own) = own {
                options.layer(&biome_editorconfig(&own.for_some_files(path)));
            }
            for layer in overrides {
                options.layer(&layer.options);
            }
            skip |= group == Group::Svelte && options.svelte == Some(false);
            is_off = !external.enabled_for(path, group);
            skip |= external.formats_only_scripts_of(path, group);
            if is_a_script {
                options.only_the_script = Some(true);
                skip |= external.indents_scripts(path);
            }
        }
        let is_excluded = own
            .as_ref()
            .is_some_and(|own| ignores(&own.excluded, path, false));
        skip |= is_excluded;
        let by_table = own.and_then(|own| {
            own.lay_over(&mut options, path, group);
            if is_excluded {
                Some(crate::skipped::EXCLUDED_BY_FMT.to_owned())
            } else if options.enabled == Some(false) {
                own.turned_off_by(path, group)
            } else {
                None
            }
        });
        skip |= !options.enabled.unwrap_or(!is_off);
        options.python_markdown = group == Group::Markdown
            && self
                .python_site_pages(dir)
                .iter()
                .any(|pages| path.starts_with(pages));
        if group == Group::Markdown {
            unless_unread(dir, names_a_site)?;
        }
        Ok(Resolved {
            options,
            skip,
            foreign_to_biome,
            origin,
            source,
            by_table,
        })
    }
}

const LISTED_AT_MOST: usize = 100;

fn may_hold_settings(name: &OsString) -> bool {
    let first = name.as_encoded_bytes().first();
    first.is_some_and(|first| FIRST_LETTERS.contains(&first.to_ascii_lowercase()))
}

fn listed(dir: &Path) -> Option<Vec<OsString>> {
    let mut found = Vec::new();
    for (count, entry) in std::fs::read_dir(dir).ok()?.enumerate() {
        if count == LISTED_AT_MOST {
            return None;
        }
        found.extend(Some(entry.ok()?.file_name()).filter(may_hold_settings));
    }
    Some(found)
}

fn present(dir: &Path, names: Vec<&'static str>) -> Vec<&'static str> {
    let Some(listed) = listed(dir) else {
        return names;
    };
    names
        .into_iter()
        .filter(|name| listed.iter().any(|entry| entry.eq_ignore_ascii_case(name)))
        .collect()
}

fn ignores(ignore: &Gitignore, path: &Path, is_dir: bool) -> bool {
    matching(ignore, path, is_dir).is_some()
}

fn ignored_by(ignore: &Gitignore, path: &Path, is_dir: bool) -> Option<PathBuf> {
    matching(ignore, path, is_dir)?
        .from()
        .map(Path::to_path_buf)
}

fn matching<'a>(
    ignore: &'a Gitignore,
    path: &Path,
    is_dir: bool,
) -> Option<&'a ignore::gitignore::Glob> {
    if ignore.is_empty() {
        return None;
    }
    let rel = crate::engine::below(ignore.path(), path)?;
    let mut current = ignore.path().to_path_buf();
    let mut parts = rel.components().peekable();
    while let Some(part) = parts.next() {
        current.push(part);
        if let ignore::Match::Ignore(rule) =
            ignore.matched(&current, is_dir || parts.peek().is_some())
        {
            return Some(rule);
        }
    }
    None
}

fn unless_unread(dir: &Path, decides: impl Fn(&str) -> bool) -> Result<()> {
    if let Some(unread) = crate::skipped::needed_above(dir, decides) {
        bail!("cannot read {}", unread.display());
    }
    Ok(())
}

fn names_a_site(name: &str) -> bool {
    name.starts_with("mkdocs") || name.starts_with("zensical")
}

fn site_pages(dir: &Path) -> Vec<PathBuf> {
    rasp_write::folder_if_allowed(dir)
        .into_iter()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str().filter(|name| names_a_site(name))?;
            let docs_dir = match super::extension(name).as_str() {
                "yml" | "yaml" => yaml_docs_dir,
                "toml" => toml_docs_dir,
                _ => return None,
            };
            let config = rasp_write::own_utf8(&dir.join(name))?;
            Some(dir.join(docs_dir(&config).unwrap_or_else(|| PathBuf::from("docs"))))
        })
        .collect()
}

#[derive(serde::Deserialize)]
struct Site {
    docs_dir: Option<PathBuf>,
}

fn yaml_docs_dir(config: &str) -> Option<PathBuf> {
    serde_yaml_ng::from_str::<Site>(config).ok()?.docs_dir
}

fn toml_docs_dir(config: &str) -> Option<PathBuf> {
    #[derive(serde::Deserialize)]
    struct Zensical {
        project: Option<Site>,
        #[serde(flatten)]
        site: Site,
    }
    let config = toml::from_str::<Zensical>(config).ok()?;
    config.project.unwrap_or(config.site).docs_dir
}

fn is_biome_config(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| BIOME_FILES.contains(&name))
}

const fn biome_formats(group: Group) -> bool {
    matches!(
        group,
        Group::Script | Group::Json | Group::Css | Group::Graphql | Group::Html | Group::Svelte
    )
}

fn rasp_layers(root: &Path, fmt: &FmtConfig, notes: &mut Vec<String>) -> Result<RaspLayers> {
    let sections = [
        (Group::Python, Some(&fmt.python)),
        (Group::Script, Some(&fmt.javascript)),
        (Group::Json, Some(&fmt.json)),
        (Group::Markdown, fmt.markdown.as_ref()),
        (Group::Css, Some(&fmt.css)),
        (Group::Html, fmt.html.as_ref()),
        (Group::Svelte, fmt.html.as_ref()),
        (Group::Handlebars, fmt.html.as_ref()),
        (Group::Yaml, fmt.yaml.as_ref()),
        (Group::Toml, fmt.toml.as_ref()),
        (Group::Graphql, Some(&fmt.graphql)),
    ]
    .into_iter()
    .filter_map(|(group, table)| Some((group, Options::from_rasp(table?, notes))))
    .collect();
    let mut overrides = Vec::new();
    for entry in &fmt.overrides {
        let patterns = entry
            .files
            .iter()
            .map(|p| (false, p.clone()))
            .chain(entry.exclude_files.iter().map(|p| (true, p.clone())))
            .collect::<Vec<_>>();
        overrides.push((
            Matcher::new(root, &patterns, false)?,
            Options::from_rasp(&entry.options, notes),
        ));
    }
    if fmt.style.is_some()
        && let Some(name) = BIOME_FILES.iter().find(|name| root.join(name).is_file())
    {
        notes.push(format!(
            "the formatter settings of {name} are no longer read, because rasp.toml sets `style` under [fmt]"
        ));
    }
    let mut excluded = GitignoreBuilder::new(root);
    for pattern in &fmt.exclude {
        _ = excluded.add_line(None, &without_this_folder(pattern))?;
    }
    Ok(RaspLayers {
        style: fmt.style,
        strict: fmt.strict,
        biome: Arc::new(own_biome(root, fmt.whole_components)),
        excluded: excluded.build()?,
        global: Options::from_rasp(&fmt.options, notes),
        sections,
        overrides,
    })
}

fn without_this_folder(pattern: &str) -> Cow<'_, str> {
    let (sign, glob) = pattern
        .strip_prefix('!')
        .map_or(("", pattern), |glob| ("!", glob));
    let bare = glob.trim_start_matches("./");
    if bare.is_empty() || bare.len() == glob.len() {
        Cow::Borrowed(pattern)
    } else {
        Cow::Owned(format!("{sign}/{bare}"))
    }
}

fn editorconfig_options(path: &Path, configs: &[Arc<EditorConfig>], unlimited: bool) -> Options {
    let found = editorconfig::properties(path, configs.iter().map(AsRef::as_ref));
    let value = |key: &str| found.get(key).map(|value| value.to_ascii_lowercase());
    let style = value("indent_style");
    let mut indent_size = value("indent_size");
    let mut tab_width = value("tab_width");
    if style.as_deref() == Some("tab") && indent_size.is_none() {
        indent_size = Some("tab".to_owned());
    }
    if indent_size.as_deref() == Some("tab") {
        indent_size = tab_width.clone().or(indent_size);
    } else if tab_width.is_none() {
        tab_width.clone_from(&indent_size);
    }
    let use_tabs = match style.as_deref() {
        Some("space") => Some(false),
        Some("tab") => Some(true),
        _ => (indent_size.as_deref() == Some("tab")).then_some(true),
    };
    let columns = |text: Option<String>| text?.parse().ok().filter(|width| *width > 0);
    let spaces = indent_size.filter(|_| use_tabs == Some(false));
    Options {
        use_tabs,
        tab_width: columns(spaces).or_else(|| columns(tab_width)),
        print_width: match value("max_line_length").as_deref() {
            Some("off") => unlimited.then_some(u16::MAX),
            Some(width) => width.parse().ok().filter(|width| *width > 0),
            None => None,
        },
        end_of_line: match value("end_of_line").as_deref() {
            Some("lf") => Some(EndOfLine::Lf),
            Some("crlf") => Some(EndOfLine::Crlf),
            Some("cr") => Some(EndOfLine::Cr),
            _ => None,
        },
        single_quote: match value("quote_type").as_deref() {
            Some("single") => Some(true),
            Some("double") => Some(false),
            _ => None,
        },
        ..Options::default()
    }
}

fn biome_editorconfig(found: &editorconfig::Properties<'_>) -> Options {
    let mut options = Options::default();
    for (key, value) in found {
        _ = set_from_editorconfig(&mut options, key, value);
    }
    options
}

fn set_from_editorconfig(options: &mut Options, key: &str, value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    match (key, value.as_str()) {
        ("indent_style", "space") => options.use_tabs = Some(false),
        ("indent_style", "tab" | "unset") => options.use_tabs = Some(true),
        ("indent_size", "unset") => options.tab_width = Some(2),
        ("indent_size", "tab") => options.tab_width = Some(4),
        ("indent_size", size) => {
            let size = size.parse().ok().filter(|size| *size <= 24);
            options.tab_width = size;
            return size.is_some();
        }
        ("end_of_line", "lf" | "unset") => options.end_of_line = Some(EndOfLine::Lf),
        ("end_of_line", "crlf") => options.end_of_line = Some(EndOfLine::Crlf),
        ("end_of_line", "cr") => options.end_of_line = Some(EndOfLine::Cr),
        ("insert_final_newline", "true" | "unset") => options.trailing_newline = Some(true),
        ("insert_final_newline", "false") => options.trailing_newline = Some(false),
        ("indent_style" | "end_of_line" | "insert_final_newline", _) => return false,
        _ => {}
    }
    true
}

fn root_biome(dir: &Path) -> Option<PathBuf> {
    let mut configs = dir
        .ancestors()
        .skip(1)
        .flat_map(|dir| BIOME_FILES.iter().map(move |name| dir.join(name)))
        .filter(|path| rasp_write::is_file(path));
    configs.find(|path| !is_nested(&own_settings(path)))
}

fn own_settings(path: &Path) -> Value {
    let text = crate::engine::read_text(path).ok();
    text.and_then(|text| crate::deep_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn extends_the_root(own: &Value) -> bool {
    strings(own.get("extends"))
        .iter()
        .any(|parent| parent == "//")
}

fn is_nested(own: &Value) -> bool {
    own.get("root").and_then(Value::as_bool) == Some(false) || extends_the_root(own)
}

fn editorconfig_of_biome(
    path: &Path,
    dir: &Path,
    settings: &Value,
    notes: &mut Vec<String>,
) -> Option<EditorConfig> {
    let is_on = |settings: &Value| {
        settings
            .pointer("/formatter/useEditorconfig")
            .and_then(Value::as_bool)
            == Some(true)
    };
    let own = own_settings(path);
    let home = if extends_the_root(&own) {
        let root = root_biome(dir)?;
        if !read_biome(&root, &mut Read::default(), &mut Vec::new())
            .is_ok_and(|settings| is_on(&settings))
        {
            return None;
        }
        root.parent()?.to_path_buf()
    } else if is_nested(&own) || !is_on(settings) {
        return None;
    } else {
        dir.to_path_buf()
    };
    let file = home.join(".editorconfig");
    if !rasp_write::is_file(&file) {
        return None;
    }
    let Some(config) = EditorConfig::read(&file) else {
        notes.push(format!(
            "{} has a line that is not a setting, so it is not followed",
            file.display()
        ));
        return None;
    };
    for (key, value) in config.all() {
        if !set_from_editorconfig(&mut Options::default(), key, value) {
            notes.push(format!(
                "`{key} = {value}` in {} is not a valid setting and is not followed",
                file.display()
            ));
        }
    }
    Some(config.beside(dir))
}

fn load(path: &Path, notes: &mut Vec<String>) -> Result<Option<External>> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let dir = path.parent().unwrap_or(path);
    if BIOME_FILES.contains(&name) {
        let value = read_biome(path, &mut Read::default(), notes)?;
        return biome(path, dir, &value, notes).map(Some);
    }
    if OXFMT_FILES.contains(&name) {
        return oxfmt(path, dir, &read_value(path)?, notes).map(Some);
    }
    let Some(value) = prettier_value(path)? else {
        return Ok(None);
    };
    Ok(Some(prettier(path, dir, &value, notes)))
}

pub(crate) fn prettier_value(path: &Path) -> Result<Option<Value>> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let value = if name == "package.json" || name == "package.yaml" {
        let text = crate::engine::read_text(path)?;
        let package: Value = if name == "package.json" {
            serde_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))?
        } else {
            serde_yaml_ng::from_str(&text).with_context(|| format!("invalid {}", path.display()))?
        };
        match package.get("prettier") {
            Some(value) => value.clone(),
            None => return Ok(None),
        }
    } else {
        read_value(path)?
    };
    Ok(Some(match value {
        Value::String(shared) => external_value(path, &shared)
            .with_context(|| format!("invalid config {}", path.display()))?,
        other => other,
    }))
}

pub(crate) fn may_start_node_for(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !PRETTIER_FILES.contains(&name) && !OXFMT_FILES.contains(&name) {
        return false;
    }
    let (_, end) = name.rsplit_once('.').unwrap_or_default();
    if matches!(end, "js" | "cjs" | "mjs" | "ts" | "cts" | "mts") {
        return !is_read_without_node(path, None);
    }
    let Ok(text) = crate::engine::read_text(path) else {
        return true;
    };
    let is_a_manifest = name.starts_with("package.");
    if is_a_manifest && !text.contains("prettier") || name.starts_with(".oxfmtrc") {
        return false;
    }
    let value: Option<Value> = serde_yaml_ng::from_str(&text).ok();
    let value = if is_a_manifest {
        value.and_then(|value| value.get("prettier").cloned())
    } else {
        value
    };
    value
        .as_ref()
        .and_then(Value::as_str)
        .is_some_and(|shared| !is_read_without_node(path, Some(shared)))
}

#[cfg(feature = "js")]
fn is_read_without_node(config: &Path, shared: Option<&str>) -> bool {
    use super::static_config::{evaluate, evaluate_external};
    shared
        .map_or_else(
            || evaluate(config),
            |shared| evaluate_external(config, shared),
        )
        .is_ok()
}

#[cfg(not(feature = "js"))]
fn is_read_without_node(config: &Path, shared: Option<&str>) -> bool {
    shared.is_some_and(|shared| {
        shared_config(config.parent().unwrap_or(config), shared)
            .is_ok_and(|shared| !may_start_node_for(&shared))
    })
}

fn read_value(path: &Path) -> Result<Value> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    if matches!(ext, "js" | "cjs" | "mjs" | "ts" | "cts" | "mts") {
        return script_value(path).with_context(|| format!("invalid config {}", path.display()));
    }
    let text = crate::engine::read_text(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let parsed = match ext {
        "json" if !name.starts_with(".oxfmtrc") => {
            serde_json::from_str(&text).map_err(anyhow::Error::from)
        }
        "json" | "json5" | "jsonc" => {
            crate::deep_json::from_str(&text).map_err(anyhow::Error::from)
        }
        "yaml" | "yml" => serde_yaml_ng::from_str(&text).map_err(anyhow::Error::from),
        "toml" => toml::from_str(&text).map_err(anyhow::Error::from),
        _ => serde_json::from_str(&text)
            .map_err(anyhow::Error::from)
            .or_else(|_| serde_yaml_ng::from_str(&text).map_err(anyhow::Error::from)),
    };
    parsed.with_context(|| format!("invalid config {}", path.display()))
}

#[cfg(feature = "js")]
fn script_value(path: &Path) -> Result<Value> {
    super::static_config::evaluate(path)
        .or_else(|error| node_value(path, None, &format!("{error:#}")))
}

#[cfg(not(feature = "js"))]
fn script_value(path: &Path) -> Result<Value> {
    node_value(
        path,
        None,
        "this build reads JavaScript configs only through node",
    )
}

#[cfg(feature = "js")]
fn external_value(config: &Path, spec: &str) -> Result<Value> {
    super::static_config::evaluate_external(config, spec)
        .or_else(|error| node_value(config, Some(spec), &format!("{error:#}")))
}

#[cfg(not(feature = "js"))]
fn external_value(config: &Path, spec: &str) -> Result<Value> {
    read_value(&shared_config(config.parent().unwrap_or(config), spec)?)
}

fn node_value(config: &Path, spec: Option<&str>, reason: &str) -> Result<Value> {
    if crate::project_code::is_refused() {
        bail!(
            "{reason}, and `rasp fmt` runs no code of a project to find the options; write the config as a plain object or, {}",
            crate::project_code::WAY_OUT
        );
    }
    super::node_config::evaluate(config, spec).map_err(|error| match error {
        NodeError::Missing => anyhow!(
            "{reason}, and node is not on PATH to evaluate it the way prettier does; install Node.js or write the config as a plain object"
        ),
        NodeError::Failed(message) => anyhow!("node could not load it: {message}"),
        NodeError::TimedOut(limit) => anyhow!(
            "node was still loading it after {}s, so rasp stopped it; a config must finish loading on its own",
            limit.as_secs()
        ),
    })
}

#[cfg(not(feature = "js"))]
fn shared_config(dir: &Path, name: &str) -> Result<PathBuf> {
    if name.starts_with('.') || Path::new(name).is_absolute() {
        return Ok(dir.join(name));
    }
    for base in dir.ancestors() {
        let package = base.join("node_modules").join(name);
        if rasp_write::is_file(&package) {
            return Ok(package);
        }
        if package.is_dir() {
            let manifest = package.join("package.json");
            if let Some(text) = rasp_write::own_text(&manifest)
                && let Ok(json) = serde_json::from_str::<Value>(&text)
            {
                let entry = json
                    .pointer("/exports/./default")
                    .or_else(|| json.pointer("/exports/."))
                    .or_else(|| json.get("exports"))
                    .or_else(|| json.get("main"))
                    .and_then(Value::as_str);
                if let Some(entry) = entry {
                    return Ok(package.join(entry));
                }
            }
            for index in ["index.json", "index.js", "index.cjs", "index.mjs"] {
                if package.join(index).is_file() {
                    return Ok(package.join(index));
                }
            }
        }
    }
    bail!("shared config `{name}` was not found in node_modules")
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

const fn parser_group(parser: Parser) -> Group {
    match parser {
        Parser::Babel | Parser::Typescript => Group::Script,
        Parser::Json | Parser::Json5 | Parser::Jsonc | Parser::JsonStringify => Group::Json,
        Parser::Css | Parser::Scss | Parser::Less => Group::Css,
        Parser::Markdown | Parser::Mdx => Group::Markdown,
        Parser::Yaml => Group::Yaml,
        Parser::Graphql => Group::Graphql,
        Parser::Html | Parser::Vue | Parser::Angular | Parser::Lwc | Parser::Astro => Group::Html,
        Parser::Glimmer => Group::Handlebars,
        Parser::Svelte => Group::Svelte,
    }
}

fn override_layers(
    dir: &Path,
    map: &Map<String, Value>,
    notes: &mut Vec<String>,
    read: fn(&Map<String, Value>, &mut Vec<String>) -> Options,
) -> Vec<Layer> {
    let empty = Map::new();
    let mut layers = Vec::new();
    if let Some(Value::Array(overrides)) = map.get("overrides") {
        for entry in overrides {
            let patterns = |key| {
                strings(entry.get(key))
                    .into_iter()
                    .map(PrettierPattern::new)
                    .collect()
            };
            let options = entry
                .get("options")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            layers.push(Layer {
                groups: None,
                matcher: Some(Files::Prettier(PrettierFiles {
                    dir: dir.to_path_buf(),
                    files: patterns("files"),
                    excluded: patterns("excludeFiles"),
                })),
                options: read(options, notes),
                enabled: None,
            });
        }
    }
    layers
}

fn prettier(path: &Path, dir: &Path, value: &Value, notes: &mut Vec<String>) -> External {
    let empty = Map::new();
    let map = value.as_object().unwrap_or(&empty);
    let mut layers = override_layers(dir, map, notes, Options::from_json);
    let mut options = Options::from_json(map, notes);
    let whole_project = options.parser.take().map(|parser| Layer {
        groups: Some(vec![parser_group(parser)]),
        matcher: None,
        options: Options {
            parser: Some(parser),
            ..Options::default()
        },
        enabled: None,
    });
    let base = Layer {
        groups: None,
        matcher: None,
        options,
        enabled: None,
    };
    drop(layers.splice(..0, std::iter::once(base).chain(whole_project)));
    External {
        origin: Origin::Prettier,
        path: path.to_path_buf(),
        base: Options::default(),
        layers,
        includes: Vec::new(),
        ignores: None,
        editorconfig: true,
        of_biome: OfBiome::default(),
    }
}

fn oxfmt(path: &Path, dir: &Path, value: &Value, notes: &mut Vec<String>) -> Result<External> {
    let empty = Map::new();
    let map = value.as_object().unwrap_or(&empty);
    let mut ignores = GitignoreBuilder::new(dir);
    for pattern in strings(map.get("ignorePatterns")) {
        _ = ignores
            .add_line(None, &pattern)
            .with_context(|| format!("invalid config {}", path.display()))?;
    }
    let mut layers = vec![Layer {
        groups: None,
        matcher: None,
        options: oxfmt_options(map, notes),
        enabled: None,
    }];
    layers.extend(override_layers(dir, map, notes, oxfmt_options));
    Ok(External {
        origin: Origin::Oxfmt,
        path: path.to_path_buf(),
        base: Options {
            oxfmt: Some(true),
            svelte: Some(false),
            print_width: Some(100),
            ..Options::default()
        },
        layers,
        includes: Vec::new(),
        ignores: Some(ignores.build()?),
        editorconfig: true,
        of_biome: OfBiome::default(),
    })
}

const PRETTIER_ONLY: &[&str] = &[
    "experimentalTernaries",
    "insertPragma",
    "parser",
    "requirePragma",
];

const OXFMT_SWITCHES: &[&str] = &["sortImports", "sortPackageJson", "sortTailwindcss", "jsdoc"];

fn oxfmt_options(map: &Map<String, Value>, notes: &mut Vec<String>) -> Options {
    let mut rest = Map::new();
    let mut svelte = None;
    for (key, value) in map {
        match (key.as_str(), value) {
            ("svelte", Value::Bool(false)) => svelte = Some(false),
            ("svelte", value) => {
                svelte = Some(true);
                let indent = value.get("indentScriptAndStyle");
                if indent.is_some() || value.is_boolean() {
                    let indent = indent.cloned().unwrap_or(Value::Bool(true));
                    drop(rest.insert("svelteIndentScriptAndStyle".to_owned(), indent));
                }
                nested_notes("svelte", value, "indentScriptAndStyle", notes);
            }
            ("astro", Value::Bool(false))
            | ("insertFinalNewline", Value::Bool(true))
            | ("ignorePatterns", _) => {}
            ("astro", value) => {
                let compress = value.get("compressHTML");
                if compress.is_some() || value.is_boolean() {
                    let compress = compress.cloned().unwrap_or_else(|| "jsx".into());
                    drop(rest.insert("astroCompressHTML".to_owned(), compress));
                }
                nested_notes("astro", value, "compressHTML", notes);
            }
            (key, Value::Bool(false)) if OXFMT_SWITCHES.contains(&key) => {}
            (key, _) if PRETTIER_ONLY.contains(&key) => {
                notes.push(format!(
                    "option `{key}` is not an oxfmt option and was ignored"
                ));
            }
            _ => drop(rest.insert(key.clone(), value.clone())),
        }
    }
    Options {
        svelte,
        ..Options::from_json(&rest, notes)
    }
}

fn nested_notes(section: &str, value: &Value, known: &str, notes: &mut Vec<String>) {
    let keys = value.as_object().into_iter().flat_map(Map::keys);
    notes.extend(
        keys.filter(|key| *key != known)
            .map(|key| format!("option `{section}.{key}` is not supported and was ignored")),
    );
}

pub(crate) fn biome_settings(path: &Path) -> Option<Value> {
    read_biome(path, &mut Read::default(), &mut Vec::new()).ok()
}

pub(crate) fn biome_with_notes(path: &Path) -> Result<(Value, Vec<String>)> {
    let mut notes = Vec::new();
    let value = read_biome(path, &mut Read::default(), &mut notes)?;
    Ok((value, notes))
}

type Read = FxHashMap<PathBuf, Option<Value>>;

fn read_biome(path: &Path, read: &mut Read, notes: &mut Vec<String>) -> Result<Value> {
    let folder = path.parent().and_then(|dir| dunce::canonicalize(dir).ok());
    let key = folder
        .zip(path.file_name())
        .map_or_else(|| path.to_path_buf(), |(dir, name)| dir.join(name));
    match read.get(&key) {
        Some(Some(known)) => return Ok(known.clone()),
        Some(None) => bail!("biome config {} extends itself", path.display()),
        None => drop(read.insert(key.clone(), None)),
    }
    let text = crate::engine::read_text(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let mut value: Value =
        crate::deep_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))?;
    let dir = path.parent().unwrap_or(path);
    let mut merged = Value::Object(Map::new());
    for parent in strings(value.get("extends")) {
        let parent_path = if parent == "//" {
            root_biome(dir)
        } else {
            super::biome_extends::resolve(dir, &parent)
        };
        if let Some(parent_path) = parent_path {
            merge_biome(&mut merged, read_biome(&parent_path, read, notes)?);
        } else {
            notes.push(format!(
                "biome config extends `{parent}`, which was not found; its settings are not followed"
            ));
        }
    }
    if let Some(object) = value.as_object_mut() {
        drop(object.remove("extends"));
    }
    merge_biome(&mut merged, value);
    drop(read.insert(key, Some(merged.clone())));
    Ok(merged)
}

fn merge_biome(base: &mut Value, over: Value) {
    let overrides = |value: &Value| value.get("overrides").and_then(Value::as_array).cloned();
    let joined = overrides(base).zip(overrides(&over));
    deep_merge(base, over);
    if let Some((mut all, own)) = joined
        && let Some(base) = base.as_object_mut()
    {
        all.extend(own);
        drop(base.insert("overrides".to_owned(), Value::Array(all)));
    }
}

pub(crate) fn deep_merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) => {
            for (key, value) in over {
                deep_merge(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (slot, value) => *slot = value,
    }
}

fn biome_options(
    section: Option<&Value>,
    json: bool,
    notes: &mut Vec<String>,
) -> (Options, Option<bool>) {
    let mut options = Options::default();
    let Some(map) = section.and_then(Value::as_object) else {
        return (options, None);
    };
    let text = |key: &str| map.get(key).and_then(Value::as_str);
    let flag = |key: &str| map.get(key).and_then(Value::as_bool);
    let number = |key: &str| map.get(key).and_then(Value::as_u64);
    for key in map.keys() {
        match key.as_str() {
            "enabled" | "includes" | "include" | "ignore" | "useEditorconfig" => {}
            "formatWithErrors" => {
                if flag(key) == Some(true) {
                    notes.push(
                        "biome option `formatWithErrors` is not followed; a file with a syntax error stays as it is"
                            .to_owned(),
                    );
                }
            }
            "delimiterSpacing" => options.delimiter_spacing = flag(key),
            "trailingNewline" => options.trailing_newline = flag(key),
            "indentStyle" => options.use_tabs = text(key).map(|v| v == "tab"),
            "indentWidth" | "indentSize" => {
                options.tab_width = number(key).and_then(|v| u8::try_from(v).ok());
            }
            "lineWidth" => options.print_width = number(key).and_then(|v| u16::try_from(v).ok()),
            "lineEnding" => {
                options.end_of_line = match text(key) {
                    Some("crlf") => Some(EndOfLine::Crlf),
                    Some("cr") => Some(EndOfLine::Cr),
                    Some("auto") => Some(EndOfLine::Auto),
                    _ => Some(EndOfLine::Lf),
                };
            }
            "bracketSpacing" => options.bracket_spacing = flag(key),
            "bracketSameLine" => options.bracket_same_line = flag(key),
            "attributePosition" => {
                options.single_attribute_per_line = Some(text(key) == Some("multiline"));
            }
            "expand" => match text(key) {
                Some("never") => {
                    options.expand = Some(Expand::Never);
                    options.object_wrap = Some(ObjectWrap::Collapse);
                }
                Some("always") => options.expand = Some(Expand::Always),
                _ => {
                    options.expand = Some(Expand::Auto);
                    options.object_wrap = Some(ObjectWrap::Preserve);
                }
            },
            "quoteStyle" => options.single_quote = text(key).map(|v| v == "single"),
            "jsxQuoteStyle" => options.jsx_single_quote = text(key).map(|v| v == "single"),
            "quoteProperties" => {
                options.quote_props = match text(key) {
                    Some("preserve") => Some(QuoteProps::Preserve),
                    _ => Some(QuoteProps::AsNeeded),
                };
            }
            "trailingCommas" | "trailingComma" => {
                options.trailing_comma = match text(key) {
                    Some("none") => Some(TrailingComma::None),
                    Some("es5") => Some(TrailingComma::Es5),
                    _ => Some(TrailingComma::All),
                };
                if json && text(key) == Some("all") {
                    notes.push("biome option `json.formatter.trailingCommas: all` only applies to .jsonc and .json5 files".to_owned());
                }
            }
            "semicolons" => options.semi = text(key).map(|v| v == "always"),
            "arrowParentheses" => {
                options.arrow_parens = match text(key) {
                    Some("asNeeded") => Some(ArrowParens::Avoid),
                    _ => Some(ArrowParens::Always),
                };
            }
            "operatorLinebreak" => {
                options.experimental_operator_position = match text(key) {
                    Some("before") => Some(OperatorPosition::Start),
                    _ => Some(OperatorPosition::End),
                };
            }
            "whitespaceSensitivity" => {
                options.html_whitespace_sensitivity = match text(key) {
                    Some("strict") => Some(WhitespaceSensitivity::Strict),
                    Some("ignore") => Some(WhitespaceSensitivity::Ignore),
                    _ => Some(WhitespaceSensitivity::Css),
                };
            }
            "indentScriptAndStyle" => {
                options.vue_indent_script_and_style = flag(key);
                options.svelte_indent_script_and_style = flag(key);
            }
            other => notes.push(format!(
                "biome formatter option `{other}` is not supported and was ignored"
            )),
        }
    }
    (options, flag("enabled"))
}

fn biome_patterns(map: Option<&Value>) -> Option<Vec<(bool, String)>> {
    let map = map?.as_object()?;
    let mut patterns = Vec::new();
    if let Some(includes) = map.get("includes") {
        for pattern in strings(Some(includes)) {
            match pattern.strip_prefix('!') {
                Some(rest) => patterns.push((true, rest.trim_start_matches('!').to_owned())),
                None => patterns.push((false, pattern)),
            }
        }
    }
    let include = strings(map.get("include"));
    let ignore = strings(map.get("ignore"));
    if !include.is_empty() || !ignore.is_empty() {
        if include.is_empty() {
            patterns.push((false, "**".to_owned()));
        }
        patterns.extend(include.into_iter().map(|p| (false, p)));
        patterns.extend(ignore.into_iter().map(|p| (true, p)));
    }
    (!patterns.is_empty()).then_some(patterns)
}

fn of_any_kind(patterns: &[(bool, String)]) -> Vec<(bool, String)> {
    let widened = |pattern: &str| {
        let (folder, name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
        let (stars, kind) = name.split_once('.')?;
        let is_any = !stars.is_empty() && stars.bytes().all(|sign| sign == b'*');
        (is_any && !kind.is_empty()).then(|| match folder {
            "" => stars.to_owned(),
            folder => format!("{folder}/{stars}"),
        })
    };
    let of_any_kind = |(negated, pattern): &(bool, String)| {
        let widened = (!negated).then(|| widened(pattern)).flatten();
        (*negated, widened.unwrap_or_else(|| pattern.clone()))
    };
    patterns.iter().map(of_any_kind).collect()
}

const BIOME_SECTIONS: &[(&str, &[Group])] = &[
    ("javascript", &[Group::Script]),
    ("json", &[Group::Json]),
    ("css", &[Group::Css]),
    ("graphql", &[Group::Graphql]),
    ("html", &[Group::Html, Group::Svelte]),
];

fn biome_layers(
    entry: &Map<String, Value>,
    matcher: Option<&(PathBuf, Vec<(bool, String)>)>,
    layers: &mut Vec<Layer>,
    notes: &mut Vec<String>,
) -> Result<()> {
    let build = |matcher: Option<&(PathBuf, Vec<(bool, String)>)>| {
        matcher
            .map(|(dir, patterns)| Matcher::new(dir, patterns, true).map(Files::Rasp))
            .transpose()
    };
    let (mut options, enabled) = biome_options(entry.get("formatter"), false, notes);
    options.max_size = entry
        .get("files")
        .and_then(|files| files.get("maxSize"))
        .and_then(Value::as_u64);
    layers.push(Layer {
        groups: None,
        matcher: build(matcher)?,
        options,
        enabled,
    });
    for (section, groups) in BIOME_SECTIONS {
        let formatter = entry.get(*section).and_then(|s| s.get("formatter"));
        let (mut options, mut enabled) = biome_options(formatter, *section == "json", notes);
        let parser = entry.get(*section).and_then(|s| s.get("parser"));
        let flag = |key: &str| parser.and_then(|p| p.get(key)).and_then(Value::as_bool);
        if *section == "html" && enabled == Some(true) {
            notes.push(
                "biome option `html.formatter.enabled`: rasp formats HTML in the style of Prettier, which differs from the HTML formatter of Biome, and leaves the scripts of Vue files alone with `experimentalFullSupportEnabled`"
                    .to_owned(),
            );
        } else if *section == "html" && options.vue_indent_script_and_style == Some(true) {
            notes.push(
                "biome option `html.formatter.indentScriptAndStyle` is not followed; the scripts in Vue, Svelte and Astro files stay as they are"
                    .to_owned(),
            );
        }
        match *section {
            "javascript" => {
                options.parameter_decorators = flag("unsafeParameterDecoratorsEnabled");
            }
            "json" => {
                options.json_comments = flag("allowComments");
                options.json_trailing_commas = flag("allowTrailingCommas");
            }
            "css" => {
                options.css_modules = flag("cssModules");
                options.css_tailwind = flag("tailwindDirectives");
                options.css_line_comments = flag("allowWrongLineComments");
            }
            _ => {}
        }
        if *section == "html" && matcher.is_none() && enabled.is_none() {
            enabled = Some(false);
        }
        layers.push(Layer {
            groups: Some(groups.to_vec()),
            matcher: build(matcher)?,
            options,
            enabled,
        });
    }
    Ok(())
}

fn defaults_of_biome() -> Options {
    Options {
        biome: Some(true),
        use_tabs: Some(true),
        embedded_language_formatting: Some(EmbeddedFormatting::Off),
        ..Options::default()
    }
}

fn json_of_biome() -> Layer {
    Layer {
        groups: Some(vec![Group::Json]),
        matcher: None,
        options: Options {
            trailing_comma: Some(TrailingComma::None),
            ..Options::default()
        },
        enabled: None,
    }
}

fn own_biome(root: &Path, formats_whole_components: bool) -> External {
    let html = Layer {
        groups: Some(vec![Group::Html, Group::Svelte]),
        matcher: None,
        options: Options::default(),
        enabled: Some(false),
    };
    External {
        origin: Origin::Biome,
        path: root.join(crate::config::FILE_NAMES[0]),
        base: defaults_of_biome(),
        layers: vec![json_of_biome(), html],
        includes: Vec::new(),
        ignores: None,
        editorconfig: false,
        of_biome: OfBiome {
            formats_whole_components,
            ..OfBiome::default()
        },
    }
}

fn biome(path: &Path, dir: &Path, value: &Value, notes: &mut Vec<String>) -> Result<External> {
    let empty = Map::new();
    let root = value.as_object().unwrap_or(&empty);
    let mut layers = vec![json_of_biome()];
    biome_layers(root, None, &mut layers, notes)?;
    if let Some(Value::Array(overrides)) = root.get("overrides") {
        for entry in overrides {
            let Some(entry) = entry.as_object() else {
                continue;
            };
            let patterns = biome_patterns(Some(&Value::Object(entry.clone())))
                .unwrap_or_else(|| vec![(false, "**".to_owned())]);
            biome_layers(
                entry,
                Some(&(dir.to_path_buf(), patterns)),
                &mut layers,
                notes,
            )?;
        }
    }
    let mut includes = Vec::new();
    let mut places = Vec::new();
    for section in [root.get("files"), root.get("formatter")] {
        if let Some(patterns) = biome_patterns(section) {
            places.push(Matcher::new(dir, &of_any_kind(&patterns), true)?);
            includes.push(Matcher::new(dir, &patterns, true)?);
        }
    }
    let whole = value.pointer("/html/experimentalFullSupportEnabled");
    let of_biome = OfBiome {
        places,
        editorconfig: editorconfig_of_biome(path, dir, value, notes),
        formats_whole_components: whole.and_then(Value::as_bool) == Some(true),
    };
    Ok(External {
        origin: Origin::Biome,
        path: path.to_path_buf(),
        base: defaults_of_biome(),
        layers,
        includes,
        ignores: None,
        editorconfig: false,
        of_biome,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{BIOME_FILES, FIRST_LETTERS, LISTED_AT_MOST, OXFMT_FILES, PRETTIER_FILES, present};

    fn named(dir: &Path) -> Vec<&'static str> {
        let names = PRETTIER_FILES.iter().chain(BIOME_FILES).copied();
        let mut found = present(dir, names.collect());
        found.retain(|name| rasp_write::is_file(&dir.join(name)));
        found
    }

    #[test]
    fn every_settings_file_starts_with_one_of_the_first_letters() {
        for name in [OXFMT_FILES, PRETTIER_FILES, BIOME_FILES]
            .into_iter()
            .flatten()
        {
            assert!(FIRST_LETTERS.contains(&name.as_bytes()[0]), "{name}");
        }
    }

    #[test]
    fn settings_files_are_found_in_their_order_in_a_small_and_a_large_folder() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        for name in ["biome.json", ".prettierrc.toml", "package.json", "other.js"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::fs::create_dir_all(dir.join(".prettierrc")).unwrap();
        let expected = ["package.json", ".prettierrc.toml", "biome.json"];
        assert_eq!(named(dir), expected);
        for number in 0..=LISTED_AT_MOST {
            std::fs::write(dir.join(format!("{number}.txt")), "").unwrap();
        }
        assert_eq!(named(dir), expected);
        assert_eq!(named(&dir.join("missing")), <[&str; 0]>::default());
    }

    #[test]
    fn a_folder_is_asked_only_for_the_names_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        for name in [".prettierrc", "Package.JSON", "other.json"] {
            std::fs::write(dir.path().join(name), "{}").unwrap();
        }
        let names = || vec!["package.json", ".prettierrc", "biome.json"];
        assert_eq!(
            present(dir.path(), names()),
            ["package.json", ".prettierrc"]
        );
        assert_eq!(present(&dir.path().join("gone"), names()), names());
        for index in 0..LISTED_AT_MOST {
            std::fs::write(dir.path().join(index.to_string()), "").unwrap();
        }
        assert_eq!(present(dir.path(), names()), names());
    }
}
