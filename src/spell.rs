pub(crate) const RULE: &str = "typos";
const MAX_BYTES: u64 = 64 << 20;

#[cfg(feature = "spell")]
pub(crate) use checker::run;

#[cfg(not(feature = "spell"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the spell-enabled run"
)]
pub(crate) fn run(
    _request: &crate::engine::Request<'_>,
    _progress: &(dyn Fn(usize) + Sync),
) -> anyhow::Result<crate::engine::Outcome> {
    Ok(crate::engine::Outcome::default())
}

pub(crate) mod settings;

#[cfg(feature = "spell")]
mod dictionary;
#[cfg(feature = "spell")]
mod own;
#[cfg(feature = "spell")]
mod prose;

#[cfg(feature = "spell")]
mod tokens;

#[cfg(feature = "spell")]
mod checker {
    use std::collections::{BTreeSet, HashMap};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use anyhow::{Result, bail};
    use ignore::gitignore::{Gitignore, GitignoreBuilder};
    use rayon::prelude::*;

    use crate::config::{Group, Home, Tree};
    use crate::diagnostic::{Diagnostic, Finding, Severity};
    use crate::engine::{self, IgnoreRules, Outcome, Request};
    use crate::i18n::discover::Catalogs;
    use crate::i18n::formats::may_hold_texts;
    use crate::keep::Scope;
    use crate::skipped::{
        EXCLUDED_BY_SPELL, HOLDS_SPELLING_SETTINGS, LEFT_OUT_BY_TYPOS, NOT_ENGLISH, Skipped,
    };
    use crate::write::{Fix, Linked, update_linked};

    use super::RULE;
    use super::dictionary::Spelling;
    use super::own;

    use typos_cli::config::Locale;

    type Policy<'a> = typos_cli::policy::Policy<'a, 'a, 'a>;

    struct Start {
        dir: PathBuf,
        file: Option<PathBuf>,
        excludes: Arc<Gitignore>,
        place: usize,
    }

    struct Place {
        dir: PathBuf,
        excluded: Vec<String>,
        locales: Locales,
        ignores: IgnoreRules,
        config: u128,
        is_own: bool,
    }

    impl Place {
        fn new(dir: &Path) -> Result<Self> {
            let storage = typos_cli::policy::ConfigStorage::new();
            let engine = typos_cli::policy::ConfigEngine::new(&storage);
            let config = with_configs(dir, || engine.load_config(dir))?;
            let locales = Locales::new(&config);
            let walk = config.files;
            let ignores = IgnoreRules {
                hidden: walk.ignore_hidden(),
                dot_ignore: walk.ignore_dot(),
                git: walk.ignore_vcs(),
                parents: walk.ignore_parent(),
            };
            Ok(Self {
                dir: dir.to_path_buf(),
                excluded: walk.extend_exclude,
                locales,
                ignores,
                config: config_key(dir)?,
                is_own: false,
            })
        }

        fn own(dir: &Path, settings: &super::settings::Settings) -> Self {
            Self {
                dir: dir.to_path_buf(),
                excluded: Vec::new(),
                locales: Locales::default(),
                ignores: own::ignores(settings),
                config: 0,
                is_own: true,
            }
        }

        fn excludes(&self, anchor: &Path) -> Result<Gitignore> {
            let mut excludes = GitignoreBuilder::new(anchor);
            for pattern in &self.excluded {
                _ = excludes.add_line(None, pattern)?;
            }
            Ok(excludes.build()?)
        }
    }

    #[derive(Default)]
    struct Places {
        nearest: HashMap<PathBuf, usize>,
        own: HashMap<PathBuf, usize>,
        all: Vec<Place>,
    }

    impl Places {
        fn of(&mut self, dir: &Path, tree: &Tree) -> Result<usize> {
            let home = tree.home(dir)?;
            let Some(settings) = own::settings(&home) else {
                return self.nearest(dir);
            };
            if let Some(known) = self.own.get(home.key()) {
                return Ok(*known);
            }
            let number = self.all.len();
            self.all.push(Place::own(dir, settings));
            _ = self.own.insert(home.key().to_path_buf(), number);
            Ok(number)
        }

        fn nearest(&mut self, dir: &Path) -> Result<usize> {
            let mut passed = Vec::new();
            let mut found = None;
            for ancestor in dir.ancestors() {
                found = self.nearest.get(ancestor).copied();
                if found.is_some() {
                    break;
                }
                passed.push(ancestor);
                let read = || {
                    for name in typos_cli::config::SUPPORTED_FILE_NAMES {
                        rasp_write::refuse_a_pipe(&ancestor.join(name))?;
                    }
                    typos_cli::config::Config::from_dir(ancestor)
                };
                if ancestor.parent().is_none() || with_configs(ancestor, read)?.is_some() {
                    self.all.push(Place::new(ancestor)?);
                    found = Some(self.all.len() - 1);
                    break;
                }
            }
            let found = found.unwrap_or_default();
            self.nearest
                .extend(passed.into_iter().map(|dir| (dir.to_path_buf(), found)));
            Ok(found)
        }
    }

    #[derive(Default)]
    struct Locales {
        default: Locale,
        by_type: HashMap<String, Locale>,
    }

    impl Locales {
        fn new(config: &typos_cli::config::Config) -> Self {
            let default = config.default.dict.locale();
            Self {
                default,
                by_type: config
                    .type_
                    .patterns()
                    .filter_map(|(name, options)| {
                        Some((name.to_string(), options.engine.dict.locale?))
                    })
                    .collect(),
            }
        }

        fn of(&self, file_type: Option<&str>) -> Locale {
            file_type
                .and_then(|name| self.by_type.get(name))
                .copied()
                .unwrap_or(self.default)
        }
    }

    struct Resolved<'a> {
        policy: Policy<'a>,
        locale: Locale,
        explicit: bool,
        config: u128,
    }

    impl Resolved<'_> {
        fn spelling(&self) -> Spelling<'_> {
            Spelling::new(self.policy.dict, self.locale)
        }

        fn cache_key(&self, rel: &str) -> String {
            format!(
                "{rel}\0{:032x}{}{}{}",
                self.config,
                u8::from(self.explicit),
                u8::from(self.policy.check_files),
                u8::from(self.policy.check_filenames)
            )
        }
    }

    const MOST_TRIES: usize = 10;

    fn with_configs<T>(dir: &Path, mut load: impl FnMut() -> Result<T>) -> Result<T> {
        for _ in 1..MOST_TRIES {
            match load() {
                Err(error) if error.is::<std::io::Error>() => wait_for_configs(dir)?,
                loaded => return loaded,
            }
        }
        load()
    }

    fn wait_for_configs(dir: &Path) -> Result<()> {
        for file in config_places(dir) {
            match rasp_write::read(&file) {
                Err(error) if !rasp_write::is_absent(&error) => {
                    bail!("cannot read {}: {error}", file.display());
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn config_places(dir: &Path) -> impl Iterator<Item = PathBuf> {
        dir.ancestors().flat_map(configs_in)
    }

    fn configs_in(dir: &Path) -> impl Iterator<Item = PathBuf> {
        let names = typos_cli::config::SUPPORTED_FILE_NAMES.iter();
        names.map(|name| dir.join(name))
    }

    fn config_key(dir: &Path) -> Result<u128> {
        for file in config_places(dir) {
            if file.exists()
                && with_configs(dir, || typos_cli::config::Config::from_file(&file))?.is_some()
            {
                let mut seen = file.as_os_str().as_encoded_bytes().to_vec();
                seen.extend_from_slice(&rasp_write::read(&file)?);
                return Ok(twox_hash::XxHash3_128::oneshot(&seen));
            }
        }
        Ok(0)
    }

    impl Start {
        fn skips(&self, path: &Path) -> bool {
            let Ok(rel) = path.strip_prefix(&self.dir) else {
                return false;
            };
            let parts: Vec<_> = rel.components().collect();
            let mut current = self.dir.clone();
            parts.iter().enumerate().any(|(index, part)| {
                current.push(part);
                self.excludes
                    .matched(&current, index + 1 < parts.len())
                    .is_ignore()
            })
        }
    }

    struct Starts {
        places: Vec<Place>,
        dirs: HashMap<PathBuf, usize>,
        named: HashMap<PathBuf, usize>,
        list: Vec<Start>,
        folders: Vec<usize>,
        later: crate::cache::Later,
    }

    impl Starts {
        fn new(root: &Path, paths: &[PathBuf], tree: &Tree) -> Result<Self> {
            let later = crate::cache::Later::from_now();
            let explicit = if paths.is_empty() {
                vec![root.to_path_buf()]
            } else {
                paths.to_vec()
            };
            let mut places = Places::default();
            let mut below_root: HashMap<usize, Arc<Gitignore>> = HashMap::new();
            let mut dirs = HashMap::new();
            let mut named = HashMap::new();
            let mut starts = Vec::with_capacity(explicit.len());
            let mut folders = Vec::new();
            for path in explicit {
                let (dir, file) = if path.is_file() {
                    let dir = path
                        .parent()
                        .map_or_else(|| path.clone(), Path::to_path_buf);
                    (dir, Some(path))
                } else {
                    (path, None)
                };
                let number = places.of(&dir, tree)?;
                let Some(place) = places.all.get(number) else {
                    continue;
                };
                let excludes = match below_root.get(&number) {
                    Some(excludes) if dir.starts_with(root) => Arc::clone(excludes),
                    _ if dir.starts_with(root) => {
                        let excludes = Arc::new(place.excludes(root)?);
                        drop(below_root.insert(number, Arc::clone(&excludes)));
                        excludes
                    }
                    _ => Arc::new(place.excludes(&dir)?),
                };
                _ = dirs.insert(dir.clone(), number);
                match &file {
                    Some(file) => _ = named.insert(file.clone(), number),
                    None => folders.push(starts.len()),
                }
                starts.push(Start {
                    dir,
                    file,
                    excludes,
                    place: number,
                });
            }
            Ok(Self {
                places: places.all,
                dirs,
                named,
                list: starts,
                folders,
                later,
            })
        }

        fn no_longer_read(&self, root: &Path) -> BTreeSet<String> {
            self.places
                .iter()
                .filter(|place| place.is_own)
                .filter_map(|place| own::no_longer_read(root, &place.dir))
                .collect()
        }

        fn are_in_doubt(&self) -> bool {
            let mut later = self.later.clone();
            let asked: BTreeSet<&Path> = self
                .list
                .iter()
                .flat_map(|start| start.dir.ancestors())
                .collect();
            let is_in_doubt = !asked
                .into_iter()
                .flat_map(configs_in)
                .all(|place| later.held(&place));
            rasp_write::pause_at("spelled");
            is_in_doubt
        }

        fn groups(&self, request: &Request<'_>) -> Result<Vec<Group>> {
            let Some(within) = request.within() else {
                return Ok(Vec::new());
            };
            let vendored = request.tree.home(request.root)?.config.files.vendored;
            let layout = engine::Layout::of(request.root);
            let entries = self
                .list
                .chunk_by(|one, next| {
                    one.file.is_some() && next.file.is_some() && one.place == next.place
                })
                .flat_map(|together| {
                    let from: Vec<PathBuf> = together
                        .iter()
                        .map(|start| start.file.as_ref().unwrap_or(&start.dir).clone())
                        .collect();
                    let place = together
                        .first()
                        .and_then(|start| self.places.get(start.place));
                    place.map_or_default(|place| {
                        engine::walk_noting(
                            &from,
                            &within,
                            place.ignores,
                            true,
                            vendored,
                            Some(&layout),
                        )
                    })
                })
                .collect();
            engine::grouped(request, entries, layout.is_nested())
        }
    }

    struct Speller<'s> {
        engines: Vec<Option<typos_cli::policy::ConfigEngine<'s>>>,
        own: HashMap<PathBuf, (own::Own<'s>, Locales)>,
        catalogs: HashMap<PathBuf, Catalogs>,
        starts: &'s Starts,
    }

    impl<'s> Speller<'s> {
        fn new(storage: &'s typos_cli::policy::ConfigStorage, starts: &'s Starts) -> Result<Self> {
            let engine = |place: &Place| {
                if place.is_own {
                    return Ok(None);
                }
                let mut engine = typos_cli::policy::ConfigEngine::new(storage);
                with_configs(&place.dir, || engine.init_dir(&place.dir))?;
                rasp_write::pause_at("spelling");
                Ok(Some(engine))
            };
            let engines = starts.places.iter().map(engine).collect::<Result<_>>()?;
            Ok(Self {
                engines,
                own: HashMap::new(),
                catalogs: HashMap::new(),
                starts,
            })
        }

        fn add_own<'h>(
            &mut self,
            storage: &'s typos_cli::policy::ConfigStorage,
            homes: impl Iterator<Item = &'h Home>,
        ) -> Result<()> {
            for home in homes {
                if !self.catalogs.contains_key(home.key()) {
                    let catalogs = Catalogs::of(&home.config.i18n)?;
                    drop(self.catalogs.insert(home.key().to_path_buf(), catalogs));
                }
                if let Some(settings) = own::settings(home)
                    && !self.own.contains_key(home.key())
                {
                    let own = own::Own::new(storage, home, settings)?;
                    let locales = Locales::new(&own.config);
                    drop(self.own.insert(home.key().to_path_buf(), (own, locales)));
                }
            }
            Ok(())
        }

        fn policy_in(&self, home: &Home, path: &Path) -> Result<Resolved<'_>, &'static str> {
            let catalogs = may_hold_texts(path).then(|| self.catalogs.get(home.key()));
            let language = catalogs
                .flatten()
                .and_then(|catalogs| catalogs.language(&home.rel(path)));
            if language.is_some_and(|language| language != "en") {
                return Err(NOT_ENGLISH);
            }
            let Some((own, locales)) = self.own.get(home.key()) else {
                return self.policy(path);
            };
            let explicit = self.starts.named.contains_key(path);
            if own::is_a_config(path) {
                return Err(HOLDS_SPELLING_SETTINGS);
            }
            if !explicit && own.excludes(path) {
                return Err(EXCLUDED_BY_SPELL);
            }
            let policy = own.policy(path);
            let locale = locales.of(policy.file_type);
            Ok(Resolved {
                policy,
                locale,
                explicit,
                config: own.key,
            })
        }

        fn resolved(&self, path: &Path, place: usize, explicit: bool) -> Resolved<'_> {
            let configured = path
                .ancestors()
                .find_map(|dir| self.starts.dirs.get(dir))
                .and_then(|place| self.engines.get(*place).zip(self.starts.places.get(*place)))
                .and_then(|(engine, place)| engine.as_ref().zip(Some(place)));
            let (policy, locale) = configured.map_or_else(
                || (Policy::new(), Locale::default()),
                |(engine, place)| {
                    let policy = engine.policy(path);
                    let locale = place.locales.of(policy.file_type);
                    (policy, locale)
                },
            );
            Resolved {
                policy,
                locale,
                explicit,
                config: self
                    .starts
                    .places
                    .get(place)
                    .map_or(0, |place| place.config),
            }
        }

        fn policy(&self, path: &Path) -> Result<Resolved<'_>, &'static str> {
            let name = path.file_name();
            let is_it = |config: &&str| name.is_some_and(|name| name == *config);
            if typos_cli::config::SUPPORTED_FILE_NAMES.iter().any(is_it) {
                return Err(HOLDS_SPELLING_SETTINGS);
            }
            if let Some(place) = self.starts.named.get(path) {
                return Ok(self.resolved(path, *place, true));
            }
            let Some(start) = self
                .starts
                .folders
                .iter()
                .filter_map(|start| self.starts.list.get(*start))
                .filter(|start| path.starts_with(&start.dir))
                .max_by_key(|start| start.dir.components().count())
            else {
                return Ok(Resolved {
                    policy: Policy::new(),
                    locale: Locale::default(),
                    explicit: false,
                    config: 0,
                });
            };
            if start.skips(path) {
                return Err(LEFT_OUT_BY_TYPOS);
            }
            Ok(self.resolved(path, start.place, false))
        }
    }

    const GIT_CRYPT: &[u8] = b"\0GITCRYPT\0";

    struct Source {
        text: String,
        raw: Option<Vec<u8>>,
        lossless: bool,
    }

    const MOST_ROUNDS: usize = 5;

    fn read(path: &Path, explicit: bool, policy: &Policy<'_>) -> Option<Source> {
        decode(engine::read_bytes(path)?, explicit, policy)
    }

    fn decode(bytes: Vec<u8>, explicit: bool, policy: &Policy<'_>) -> Option<Source> {
        use content_inspector::ContentType;

        if bytes.starts_with(GIT_CRYPT) {
            return None;
        }
        match content_inspector::inspect(&bytes) {
            ContentType::UTF_8 | ContentType::UTF_8_BOM => Some(utf8(bytes)),
            ContentType::UTF_16LE => utf16(encoding_rs::UTF_16LE, &bytes),
            ContentType::UTF_16BE => utf16(encoding_rs::UTF_16BE, &bytes),
            ContentType::BINARY | ContentType::UTF_32LE | ContentType::UTF_32BE => {
                (explicit || policy.binary).then(|| Source {
                    lossless: false,
                    ..utf8(bytes)
                })
            }
        }
    }

    fn utf8(bytes: Vec<u8>) -> Source {
        match String::from_utf8(bytes) {
            Ok(text) => Source {
                text,
                raw: None,
                lossless: true,
            },
            Err(error) => {
                let bytes = error.into_bytes();
                let mut text = String::with_capacity(bytes.len());
                for chunk in bytes.utf8_chunks() {
                    text.push_str(chunk.valid());
                    text.extend(std::iter::repeat_n('?', chunk.invalid().len()));
                }
                Source {
                    text,
                    raw: Some(bytes),
                    lossless: false,
                }
            }
        }
    }

    fn is_odd_utf16(bytes: &[u8]) -> bool {
        use content_inspector::ContentType;

        match content_inspector::inspect(bytes) {
            ContentType::UTF_16LE => encoding_rs::UTF_16LE.decode_with_bom_removal(bytes).1,
            ContentType::UTF_16BE => encoding_rs::UTF_16BE.decode_with_bom_removal(bytes).1,
            _ => false,
        }
    }

    fn utf16(encoding: &'static encoding_rs::Encoding, bytes: &[u8]) -> Option<Source> {
        let (text, had_errors) = encoding.decode_with_bom_removal(bytes);
        (!had_errors).then(|| Source {
            text: text.into_owned(),
            raw: None,
            lossless: false,
        })
    }

    fn find(keeps: &Scope, rel: &str, text: &str, resolved: &Resolved<'_>) -> Vec<Finding> {
        find_in(keeps, rel, text, text.as_bytes(), resolved)
    }

    fn find_in(
        keeps: &Scope,
        rel: &str,
        text: &str,
        raw: &[u8],
        resolved: &Resolved<'_>,
    ) -> Vec<Finding> {
        let policy = &resolved.policy;
        let ignored: Vec<std::ops::Range<usize>> = policy
            .ignore
            .iter()
            .flat_map(|pattern| pattern.find_iter(text).map(|found| found.range()))
            .collect();
        let mut found: Vec<Finding> =
            super::tokens::check(raw, policy.tokenizer, &resolved.spelling())
                .filter(|typo| {
                    let first = typo.byte_offset;
                    let last = (first + typo.typo.len()).saturating_sub(1);
                    !ignored
                        .iter()
                        .any(|range| range.contains(&first) || range.contains(&last))
                })
                .filter_map(|typo| {
                    let start = typo.byte_offset;
                    let end = start + typo.typo.len();
                    describe(&typo).map(|(message, fix)| {
                        let finding = Finding::new(start, end, message);
                        match fix {
                            Some(fix) => finding.with_fix(fix),
                            None => finding,
                        }
                    })
                })
                .collect();
        crate::keep::guard(keeps, rel, text, &mut found.iter_mut().collect::<Vec<_>>());
        if !rel.is_empty() {
            super::prose::fix_only_prose(rel, text, &mut found);
        }
        found
    }

    fn describe<'t>(typo: &'t typos::Typo<'t>) -> Option<(String, Option<&'t str>)> {
        match &typo.corrections {
            typos::Status::Valid => None,
            typos::Status::Invalid => Some((format!("`{}` is disallowed", typo.typo), None)),
            typos::Status::Corrections(corrections) => {
                let list = corrections
                    .iter()
                    .map(|c| format!("`{c}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let fix = match corrections.as_slice() {
                    [only] => Some(only.as_ref()),
                    _ => None,
                };
                Some((format!("`{}` should be {list}", typo.typo), fix))
            }
        }
    }

    fn file_name_typos(path: &Path, resolved: &Resolved<'_>) -> Vec<String> {
        if !resolved.policy.check_filenames {
            return Vec::new();
        }
        let Some(name) = path.file_name() else {
            return Vec::new();
        };
        find(&Scope::default(), "", &name.to_string_lossy(), resolved)
            .into_iter()
            .map(|finding| format!("file name {}", finding.message))
            .collect()
    }

    const ENGINE: &str = "spell";

    fn fixed_before(path: &Path) -> Option<usize> {
        rasp_crash::kept(ENGINE, path)?.parse().ok()
    }

    fn keep(path: &Path, fixes: usize) {
        rasp_crash::keep(ENGINE, path, fixes.to_string());
    }

    #[expect(
        clippy::too_many_lines,
        reason = "reads, fixes and reports in one parallel pass"
    )]
    pub(crate) fn run(request: &Request<'_>, progress: &(dyn Fn(usize) + Sync)) -> Result<Outcome> {
        let started = Instant::now();
        rasp_write::start_workers(None)?;
        let storage = typos_cli::policy::ConfigStorage::new();
        let starts = Starts::new(request.root, &request.paths, request.tree)?;
        rasp_write::pause_at("spelling places");
        let (speller, groups) = rayon::join(
            || Speller::new(&storage, &starts),
            || starts.groups(request),
        );
        let (mut speller, groups) = (speller?, groups?);
        speller.add_own(&storage, groups.iter().map(|group| group.home.as_ref()))?;
        let speller = speller;
        let shared = if starts.are_in_doubt() {
            crate::cache::ResultCache::off()
        } else {
            crate::cache::ResultCache::open(request.root, "spell", 0)
        };
        let scopes = engine::scopes(request, &groups, "spell", &shared)?;
        let files = engine::scoped_files(&scopes);
        let done = AtomicUsize::new(0);
        let unread = AtomicUsize::new(0);
        let fixed_files = AtomicUsize::new(0);
        let fixes_applied = AtomicUsize::new(0);
        let too_big = std::sync::Mutex::new(Vec::new());
        let left_out = std::sync::Mutex::new(Vec::new());
        let unsaved = std::sync::Mutex::new(Vec::new());
        let linked = std::sync::Mutex::new(Vec::new());
        let fail = |path: &Path, error| {
            let error = engine::Unsaved::new(path, error).into();
            push(&unsaved, engine::ToolFailure::new("spell", &error));
        };
        let settle = |before: Option<usize>, count| {
            if before.is_none() {
                _ = fixed_files.fetch_add(1, Ordering::Relaxed);
            }
            _ = fixes_applied.fetch_add(count, Ordering::Relaxed);
        };
        let mut diagnostics: Vec<Diagnostic> = files
            .par_iter()
            .flat_map_iter(|(scope, path)| {
                let count = done.fetch_add(1, Ordering::Relaxed) + 1;
                if count.is_multiple_of(64) {
                    progress(count);
                }
                let before = fixed_before(path);
                if let Some(before) = before {
                    _ = fixed_files.fetch_add(1, Ordering::Relaxed);
                    _ = fixes_applied.fetch_add(before, Ordering::Relaxed);
                }
                let Some(_working) = rasp_crash::working(ENGINE, path) else {
                    return Vec::new();
                };
                let home = &scope.group.home;
                let rel = home.rel(path);
                let level = scope.plan.engine_level(RULE, &rel);
                let keeps = &scope.plan.keeps;
                let leave_out = |reason: &str| {
                    let shown = home.shown(request.root, &rel);
                    push(&left_out, Skipped::new(&shown, reason));
                };
                let from_root = |mut found: Vec<Diagnostic>| {
                    engine::show_from(request.root, scope, &mut found);
                    found
                };
                from_root((|| {
                    if level == Severity::Off {
                        leave_out(crate::skipped::TURNED_OFF);
                        return Vec::new();
                    }
                    let resolved = match speller.policy_in(home, path) {
                        Ok(resolved) => resolved,
                        Err(reason) => {
                            leave_out(reason);
                            return Vec::new();
                        }
                    };
                    let policy = &resolved.policy;
                    let shown = || home.shown(request.root, &rel);
                    if let Some(reason) = gone_or_too_large(path, shown, &too_big) {
                        leave_out(reason);
                        return Vec::new();
                    }
                    if let Some(reason) = unread_kind(&rel, policy) {
                        leave_out(reason);
                        return diagnose(keeps, path, &rel, level, &resolved, None);
                    }
                    let (left, mut cached): (Option<String>, Vec<Diagnostic>) = scope
                        .results
                        .get_or_compute(path, &resolved.cache_key(&rel), |bytes| {
                            let (left, source) = bytes.map_or_else(
                                || (lost(path, &unread), None),
                                |bytes| readable(bytes, &rel, &resolved),
                            );
                            let found = diagnose(keeps, path, &rel, level, &resolved, source);
                            Some((left.map(str::to_owned), found))
                        })
                        .unwrap_or_default();
                    if let Some(reason) = left {
                        leave_out(&reason);
                    }
                    keep_beside(path, &mut cached);
                    if !request.fix || !cached.iter().any(|d| d.fixable) {
                        return cached;
                    }
                    let Some((count, text, updated)) = fixed(keeps, path, &rel, &resolved) else {
                        return cached;
                    };
                    let all = before.unwrap_or(0) + count;
                    let is_written = match engine::overwrite_unless_linked(
                        path,
                        &text,
                        &updated,
                        crate::keep::Change::Content,
                        || keep(path, all),
                    ) {
                        Ok(is_written) => is_written,
                        Err(error) => {
                            fail(path, error);
                            return cached;
                        }
                    };
                    let fix =
                        (!is_written).then(|| Fix::new(path.as_path(), text, updated.as_str()));
                    let left = diagnose(
                        keeps,
                        path,
                        &rel,
                        level,
                        &resolved,
                        Some(Source {
                            text: updated,
                            raw: None,
                            lossless: true,
                        }),
                    );
                    let Some(fix) = fix else {
                        settle(before, count);
                        return left;
                    };
                    let held = (before, count, from_root(left), from_root(cached));
                    push(&linked, Linked { fix, held });
                    Vec::new()
                })())
            })
            .collect();
        let linked = unlocked(linked);
        let examined = files
            .iter()
            .filter(|(scope, path)| {
                let level = scope.plan.engine_level(RULE, &scope.group.home.rel(path));
                let resolved = speller
                    .policy_in(&scope.group.home, path)
                    .ok()
                    .filter(|_| level != Severity::Off);
                resolved.is_some_and(|resolved| resolved.policy.check_files)
            })
            .map(|(_, path)| path.as_path());
        for ((before, count, fixed, left), path, written) in update_linked(linked, examined) {
            diagnostics.extend(match written {
                Ok(()) => {
                    settle(before, count);
                    keep(&path, before.unwrap_or(0) + count);
                    fixed
                }
                Err(error) => {
                    fail(&path, error);
                    left
                }
            });
        }
        progress(files.len());
        diagnostics.sort();
        let mut notes = unlocked(too_big);
        notes.sort();
        notes.extend(starts.no_longer_read(request.root));
        if let Some(rule) = request.rule_filter.first()
            && !request.rule_filter.iter().any(|rule| rule == RULE)
        {
            notes.push(format!(
                "`rasp spell` does not run rule `{rule}`, so nothing was spell checked"
            ));
        }
        let mut skipped = unlocked(left_out);
        let files_checked =
            engine::looked_at(ENGINE, &groups).saturating_sub(skipped.len() + unread.into_inner());
        let mut failed = crate::skipped::failures("spell");
        failed.extend(unlocked(unsaved));
        skipped.extend(crate::skipped::reported(request.root));
        skipped.sort();
        crate::lsp::details::notes(&notes);
        Ok(Outcome {
            notes,
            failed,
            skipped,
            diagnostics,
            files_checked,
            files_failed: 0,
            files_fixed: fixed_files.into_inner(),
            fixes_applied: fixes_applied.into_inner(),
            duration: started.elapsed(),
        })
    }

    fn corrected(
        keeps: &Scope,
        rel: &str,
        text: &str,
        resolved: &Resolved<'_>,
    ) -> (Option<String>, usize) {
        let mut count = 0;
        let mut latest: Option<String> = None;
        for _ in 0..MOST_ROUNDS {
            let now = latest.as_deref().unwrap_or(text);
            let found = tagged(find(keeps, rel, now, resolved), Severity::Error);
            let edits = engine::wanted_fixes(now, &found);
            let more = edits.len();
            let Some(next) = engine::apply_fixes(now, edits) else {
                break;
            };
            count += more;
            latest = Some(next);
        }
        (latest, count)
    }

    fn keep_beside(path: &Path, found: &mut [Diagnostic]) {
        if found.iter().any(|item| item.fixable)
            && let Some(keep) = crate::keep::by_any_name(path)
        {
            engine::keep_all(found, keep);
        }
    }

    fn fixed(
        keeps: &Scope,
        path: &Path,
        rel: &str,
        resolved: &Resolved<'_>,
    ) -> Option<(usize, String, String)> {
        let source = read(path, resolved.explicit, &resolved.policy);
        let Source { text, .. } = source.filter(|source| source.lossless)?;
        let (updated, count) = corrected(keeps, rel, &text, resolved);
        Some((count, text, updated?))
    }

    fn gone_or_too_large(
        path: &Path,
        shown: impl FnOnce() -> String,
        too_big: &std::sync::Mutex<Vec<String>>,
    ) -> Option<&'static str> {
        let size = std::fs::metadata(path).map(|meta| meta.len());
        if size.as_ref().is_err_and(is_gone) {
            return Some(crate::skipped::REMOVED);
        }
        let size = size.ok().filter(|size| *size > super::MAX_BYTES)?;
        if is_an_archive(path) {
            return Some("binary");
        }
        push(too_big, too_large(&shown(), size));
        Some("over the size limit")
    }

    fn is_an_archive(path: &Path) -> bool {
        const OFFICE: [&str; 6] = ["docx", "xlsx", "pptx", "odt", "ods", "odp"];
        let Some(name) = path.file_name().and_then(std::ffi::OsStr::to_str) else {
            return false;
        };
        let is_office = name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| OFFICE.iter().any(|known| ext.eq_ignore_ascii_case(known)));
        is_office || engine::name_skip(name) == Some("binary")
    }

    fn too_large(rel: &str, size: u64) -> String {
        format!(
            "{rel} is {} MiB, over the {} MiB that rasp spell reads, so it was not checked",
            size >> 20,
            super::MAX_BYTES >> 20
        )
    }

    fn lost(path: &Path, unread: &AtomicUsize) -> Option<&'static str> {
        let gone = path.symlink_metadata().as_ref().is_err_and(is_gone);
        if !gone {
            _ = unread.fetch_add(1, Ordering::Relaxed);
        }
        gone.then_some(crate::skipped::REMOVED)
    }

    fn is_gone(error: &std::io::Error) -> bool {
        error.kind() == std::io::ErrorKind::NotFound
    }

    fn push<T>(list: &std::sync::Mutex<Vec<T>>, item: T) {
        list.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(item);
    }

    fn unlocked<T>(list: std::sync::Mutex<Vec<T>>) -> Vec<T> {
        list.into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn unread_kind(rel: &str, policy: &Policy<'_>) -> Option<&'static str> {
        if !policy.check_files {
            return Some(engine::name_skip(rel).unwrap_or(LEFT_OUT_BY_TYPOS));
        }
        engine::is_encrypted(rel).then_some("encrypted")
    }

    fn readable(
        bytes: Vec<u8>,
        rel: &str,
        resolved: &Resolved<'_>,
    ) -> (Option<&'static str>, Option<Source>) {
        let is_odd = is_odd_utf16(&bytes);
        let source = decode(bytes, resolved.explicit, &resolved.policy);
        let reason = || {
            let is_source = crate::fmt::Kind::detect(rel).is_some()
                || crate::lang::Lang::detect(rel) != crate::lang::Lang::Text;
            if is_source {
                "contains a NUL byte"
            } else {
                "binary"
            }
        };
        ((is_odd || source.is_none()).then(reason), source)
    }

    fn diagnose(
        keeps: &Scope,
        path: &Path,
        rel: &str,
        level: Severity,
        resolved: &Resolved<'_>,
        source: Option<Source>,
    ) -> Vec<Diagnostic> {
        let mut diagnostics: Vec<Diagnostic> = file_name_typos(path, resolved)
            .into_iter()
            .map(|message| Diagnostic {
                rule: RULE.into(),
                severity: level,
                path: rel.into(),
                line: 1,
                column: 1,
                end_line: 1,
                end_column: 1,
                message: message.into(),
                source: None,
                fixable: false,
                unsafe_fix: false,
            })
            .collect();
        let Some(Source {
            text,
            raw,
            lossless,
        }) = source
        else {
            return diagnostics;
        };
        let mut found = find_in(
            keeps,
            rel,
            &text,
            raw.as_deref().unwrap_or(text.as_bytes()),
            resolved,
        );
        if !lossless {
            for finding in &mut found {
                finding.fix = None;
            }
        }
        diagnostics.extend(engine::to_diagnostics(rel, &text, tagged(found, level)));
        diagnostics
    }

    fn tagged(found: Vec<Finding>, level: Severity) -> Vec<(String, Severity, Finding)> {
        found
            .into_iter()
            .map(|finding| (RULE.to_owned(), level, finding))
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::{Locale, Policy, Resolved, Speller, Starts, Tree, find};

        fn tree(root: &std::path::Path) -> Tree {
            Tree::new(root, None).unwrap()
        }

        #[test]
        fn files_are_looked_for_while_the_types_are_read() {
            let dir = tempfile::tempdir().unwrap();
            let config = "[files]\nignore-hidden = false\nextend-exclude = [\"b\"]\n\n[type.none]\ncheck-file = false\n";
            std::fs::write(dir.path().join("typos.toml"), config).unwrap();
            let starts = Starts::new(dir.path(), &[], &tree(dir.path())).unwrap();
            let ([start], [place]) = (starts.list.as_slice(), starts.places.as_slice()) else {
                panic!("one start");
            };
            assert!(!place.ignores.hidden && place.ignores.git);
            assert!(start.skips(&dir.path().join("b")) && !start.skips(&dir.path().join("a")));
            let storage = typos_cli::policy::ConfigStorage::new();
            assert!(Speller::new(&storage, &starts).is_err());
        }

        #[test]
        fn finds_and_fixes_typos() {
            let word = ["t", "eh"].concat();
            let resolved = Resolved {
                policy: Policy::new(),
                locale: Locale::default(),
                explicit: false,
                config: 0,
            };
            let found = find(
                &crate::keep::Scope::default(),
                "a.rs",
                &format!("// this is {word} one that they use\nfn calculate() {{}}\n"),
                &resolved,
            );
            assert_eq!(found.len(), 1, "one typo");
            let fix = found.first().and_then(|f| f.fix.as_ref());
            assert_eq!(fix.map(|f| f.replacement.as_str()), Some("the"), "fix");
        }

        #[test]
        fn named_files_share_the_settings_of_the_nearest_folder_that_has_some() {
            let folder = tempfile::tempdir().unwrap();
            let root = folder.path().canonicalize().unwrap();
            for (name, text) in [
                ("typos.toml", "[default]\nlocale = \"en-us\"\n"),
                ("a/one.txt", ""),
                ("a/deep/two.txt", ""),
                ("b/typos.toml", "[default]\nlocale = \"en-gb\"\n"),
                ("b/three.txt", ""),
                ("b/deep/four.txt", ""),
            ] {
                let path = root.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            let files = ["a/one.txt", "a/deep/two.txt", "b/three.txt"];
            let mut paths: Vec<_> = files.iter().map(|name| root.join(name)).collect();
            paths.push(root.join("b/deep"));
            let storage = typos_cli::policy::ConfigStorage::new();
            let starts = Starts::new(&root, &paths, &tree(&root)).unwrap();
            let speller = Speller::new(&storage, &starts).unwrap();
            assert_eq!(starts.places.len(), 2);
            let locales = [
                ("a/one.txt", Some(("EnUs".to_owned(), true))),
                ("a/deep/two.txt", Some(("EnUs".to_owned(), true))),
                ("b/three.txt", Some(("EnGb".to_owned(), true))),
                ("b/deep/four.txt", Some(("EnGb".to_owned(), false))),
                ("b/typos.toml", None),
            ];
            for (name, expected) in locales {
                let policy = speller.policy(&root.join(name));
                let found = policy.map(|found| (format!("{:?}", found.locale), found.explicit));
                assert_eq!(found.ok(), expected, "{name}");
            }
            let starts =
                Starts::new(&root, &[root.join("a"), root.join("b/deep")], &tree(&root)).unwrap();
            let above = Speller::new(&storage, &starts).unwrap();
            let other = above.policy(&root.join("a/other/x.txt")).unwrap();
            assert_eq!(format!("{:?}", other.locale), "EnUs");
        }
    }
}
