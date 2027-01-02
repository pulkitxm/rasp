use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::shell_links::links_through;
use super::shell_places::Places;

pub(super) struct Script {
    pub(super) rel: String,
    pub(super) size: usize,
    sourced: BTreeSet<String>,
    mentioned: BTreeSet<String>,
    settings: Settings,
}

#[derive(Default, Clone)]
struct Settings {
    search: Vec<String>,
    may_hide_a_miss: bool,
    may_leave: bool,
}

impl Settings {
    fn of(text: &str) -> Self {
        let search = search_paths(text);
        Self {
            may_leave: search.iter().any(|path| Path::new(path).has_root()),
            search,
            may_hide_a_miss: text.contains("1091")
                || text.split("disable=").skip(1).any(|codes| {
                    let codes = codes.split_whitespace().next().unwrap_or_default();
                    codes.contains("all") || codes.contains('-')
                }),
        }
    }
}

impl Script {
    pub(super) fn new(rel: String, text: &str) -> Self {
        let text = text.replace("\\\r\n", "").replace("\\\n", "");
        let named = |lines: &mut dyn Iterator<Item = &str>| {
            lines
                .flat_map(|line| words(line).into_iter().chain(shell_words(line)))
                .filter(|path| {
                    let name = path.rsplit('/').next().unwrap_or_default();
                    !matches!(name, "" | "." | "..")
                })
                .collect()
        };
        let mut settings = Settings::of(&text);
        settings.may_leave |= text.lines().any(|line| {
            line.trim_start().starts_with('#')
                && line.contains("shellcheck")
                && line.contains("external-sources")
        });
        Self {
            size: text.len(),
            sourced: named(&mut text.lines().filter(|line| sources_a_file(line))),
            mentioned: named(&mut text.lines().filter(|line| line.contains(['/', '.']))),
            settings,
            rel,
        }
    }
}

const EDITOR_CONFIG: &str = ".editorconfig";

pub(super) const CONFIGS: [&str; 3] = [".shellcheckrc", "shellcheckrc", EDITOR_CONFIG];

const SCRIPT_FOLDER: &str = "SCRIPTDIR";

const BATCH: usize = 32;

const OFFICIAL_RUN: usize = 512;

const BATCH_BYTES: usize = 64 * 1024;

pub(super) struct Library {
    pub(super) scripts: Vec<Script>,
    sources: Vec<Vec<usize>>,
    followed: Vec<Vec<usize>>,
    may_miss: Vec<BTreeSet<String>>,
    search_folders: Vec<BTreeSet<String>>,
    places: Places,
    may_leave: bool,
}

type Costed = (usize, Vec<usize>);

type Links<'a> = (&'a str, Option<BTreeSet<PathBuf>>);

impl Library {
    pub(super) fn new(root: &Path, scripts: Vec<Script>) -> Self {
        let names: HashSet<&str> = scripts.iter().map(|script| name_of(&script.rel)).collect();
        let mut configured: HashMap<&str, Settings> = HashMap::new();
        for script in &scripts {
            _ = configured
                .entry(folder_of(&script.rel))
                .or_insert_with_key(|folder| configured_settings(&root.join(folder)));
        }
        let own = scripts.iter().map(|script| &script.settings);
        let personal = personal_settings();
        let searches = own
            .chain(configured.values())
            .chain(&personal)
            .any(|settings| !settings.search.is_empty())
            || scripts
                .iter()
                .flat_map(|script| &script.sourced)
                .any(|path| beside_the_script(path).is_some());
        let may_leave = personal.is_some()
            || configured.values().any(|settings| settings.may_leave)
            || scripts.iter().any(|script| script.settings.may_leave);
        let mut sources = Vec::with_capacity(scripts.len());
        let mut followed = Vec::with_capacity(scripts.len());
        let mut may_miss = Vec::with_capacity(scripts.len());
        let search_folders: Vec<BTreeSet<String>> = scripts
            .iter()
            .map(|script| {
                let folder = folder_of(&script.rel);
                let configured = configured.get(folder);
                let configured = configured.map(|settings| &settings.search);
                let personal = personal.iter().map(|settings| &settings.search);
                let settings = std::iter::once(&script.settings.search);
                let settings = settings.chain(configured).chain(personal);
                ["", folder]
                    .into_iter()
                    .map(str::to_owned)
                    .chain(settings.flatten().map(|path| from_folder(path, folder)))
                    .collect()
            })
            .collect();
        let places = Places::new(root, scripts.iter().map(|script| &*script.rel));
        for (script, folders) in scripts.iter().zip(&search_folders) {
            let folder = folder_of(&script.rel);
            let configured = configured.get(folder).cloned().unwrap_or_default();
            let may_hide_a_miss =
                personal.is_some() || script.settings.may_hide_a_miss || configured.may_hide_a_miss;
            let mentioned = script
                .mentioned
                .iter()
                .filter(|_| may_hide_a_miss)
                .filter(|path| path.contains('/') || names.contains(path.as_str()));
            let paths = script.sourced.iter().chain(mentioned.clone());
            may_miss.push(
                paths
                    .filter(|_| searches)
                    .filter(|path| path.contains(['/', '.']) || names.contains(path.as_str()))
                    .cloned()
                    .collect(),
            );
            let find = |paths: &mut dyn Iterator<Item = &String>| {
                let paths = paths.flat_map(|path| [Some(&**path), beside_the_script(path)]);
                places.named(folders.iter().map(String::as_str), paths.flatten())
            };
            let own = find(&mut script.sourced.iter());
            let all = find(&mut mentioned.chain(&script.sourced));
            sources.push(all.into_iter().collect());
            followed.push(own.into_iter().collect());
        }
        Self {
            scripts,
            sources,
            followed,
            may_miss,
            search_folders,
            places,
            may_leave,
        }
    }

    pub(super) fn can_be_staged(&self) -> bool {
        !self.may_leave
            && self.scripts.iter().map(|script| script.size).sum::<usize>() > BATCH_BYTES
    }

    pub(super) fn fits_the_official_run(&self) -> bool {
        let all = (0..self.scripts.len()).collect();
        self.scripts.len() <= OFFICIAL_RUN && self.fits_one_command(&all)
    }

    pub(super) fn is_script(&self, rel: &str) -> bool {
        self.places.holds(rel)
    }

    pub(super) fn with_sources(&self, wanted: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
        self.closure(&self.sources, wanted).into_iter().collect()
    }

    pub(super) fn with_all_it_names(
        &self,
        wanted: impl IntoIterator<Item = usize> + Clone,
    ) -> BTreeSet<usize> {
        let all = self.with_all_it_may_source(wanted.clone());
        if self.fits_one_command(&all) {
            return all;
        }
        self.closure(&self.followed, wanted).into_iter().collect()
    }

    fn closure(
        &self,
        sources: &[Vec<usize>],
        wanted: impl IntoIterator<Item = usize>,
    ) -> Vec<usize> {
        let mut seen = vec![false; self.scripts.len()];
        let mut inputs = Vec::new();
        let mut pending: Vec<usize> = wanted.into_iter().collect();
        while let Some(at) = pending.pop() {
            if let Some(seen) = seen.get_mut(at).filter(|seen| !**seen) {
                *seen = true;
                inputs.push(at);
                pending.extend(sources.get(at).into_iter().flatten());
            }
        }
        inputs
    }

    pub(super) fn with_all_it_may_source(
        &self,
        wanted: impl IntoIterator<Item = usize>,
    ) -> BTreeSet<usize> {
        let mut inputs = self.with_sources(wanted);
        let mut looked_for = BTreeSet::new();
        loop {
            if inputs.len() == self.scripts.len() {
                return inputs;
            }
            let named = inputs.iter().filter_map(|at| self.may_miss.get(*at));
            let named: BTreeSet<&str> = named.flatten().map(String::as_str).collect();
            if named == looked_for {
                return inputs;
            }
            let found = self.found_by(&inputs, named.iter().copied());
            looked_for = named;
            inputs = self.with_sources(inputs.into_iter().chain(found));
        }
    }

    fn size(&self, at: usize) -> usize {
        self.scripts.get(at).map_or(0, |script| script.size)
    }

    pub(super) fn fits_one_command(&self, inputs: &BTreeSet<usize>) -> bool {
        let scripts = inputs.iter().filter_map(|at| self.scripts.get(*at));
        scripts.map(|script| script.rel.len() + 3).sum::<usize>() <= super::batches::ARGS_BYTES
    }

    pub(super) fn sourced_among(&self, inputs: &BTreeSet<usize>) -> BTreeSet<usize> {
        inputs
            .iter()
            .flat_map(|at| {
                let sources = self.sources.get(*at).into_iter().flatten().copied();
                sources.filter(move |source| source != at)
            })
            .filter(|source| inputs.contains(source))
            .collect()
    }

    #[cfg(target_os = "linux")]
    pub(super) fn searches(&self) -> BTreeSet<&String> {
        self.search_folders.iter().flatten().collect()
    }

    pub(super) fn found_by<'a>(
        &self,
        inputs: &BTreeSet<usize>,
        missed: impl IntoIterator<Item = &'a str>,
    ) -> BTreeSet<usize> {
        let folders: BTreeSet<&String> = inputs
            .iter()
            .filter_map(|at| self.search_folders.get(*at))
            .flatten()
            .collect();
        let missed = missed.into_iter();
        let missed = missed.flat_map(|path| [Some(path), beside_the_script(path)]);
        let folders = folders.iter().map(|folder| folder.as_str());
        self.places.named(folders, missed.flatten())
    }

    pub(super) fn reached_by<'a>(
        &self,
        inputs: &BTreeSet<usize>,
        missed: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> BTreeSet<usize> {
        let mut by_script: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (script, path) in missed {
            _ = by_script.entry(script).or_default().insert(path);
        }
        if by_script.is_empty() {
            return BTreeSet::new();
        }
        let mut sourced_by = vec![Vec::new(); self.scripts.len()];
        for at in inputs {
            for source in self.sources.get(*at).into_iter().flatten() {
                if let Some(by) = sourced_by.get_mut(*source) {
                    by.push(*at);
                }
            }
        }
        by_script
            .into_iter()
            .flat_map(|(script, paths)| {
                let is_it = |at: &usize| self.scripts.get(*at).is_some_and(|it| it.rel == script);
                let from = inputs.iter().copied().find(is_it);
                let from = self.closure(&sourced_by, from).into_iter().collect();
                self.found_by(&from, paths)
            })
            .collect()
    }

    pub(super) fn links(&self, root: &Path) -> Vec<Links<'_>> {
        let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let scripts = self.scripts.par_iter().zip(&self.search_folders);
        scripts
            .map(|(script, folders)| {
                let links = links_through(root, &real_root, folders, &script.sourced);
                (&*script.rel, links)
            })
            .collect()
    }

    pub(super) fn is_script_on_disk(&self, path: &str) -> bool {
        self.places.is_on_disk(path)
    }

    fn costs(&self, sources: &[Vec<usize>]) -> Vec<usize> {
        (0..self.scripts.len())
            .into_par_iter()
            .map(|at| {
                let inputs = self.closure(sources, [at]);
                inputs.into_iter().map(|at| self.size(at)).sum()
            })
            .collect()
    }

    pub(super) fn staged_batches(&self, wanted: &[usize]) -> Vec<Vec<usize>> {
        let costs = self.costs(&self.followed);
        let cost = |at: usize| costs.get(at).copied().unwrap_or_default();
        let mut batches = pack(wanted, (BATCH, BATCH_BYTES), cost);
        batches.sort_by_cached_key(|batch| {
            std::cmp::Reverse(batch.iter().map(|at| cost(*at)).sum::<usize>())
        });
        batches
    }

    pub(super) fn batches(&self, wanted: impl IntoIterator<Item = usize>) -> Vec<Vec<usize>> {
        let costs = self.costs(&self.sources);
        let cost = |at: usize| costs.get(at).copied().unwrap_or_default();
        let work = |scripts: &mut dyn Iterator<Item = usize>| {
            scripts.fold((0, 0), |(all, own), at| {
                (all + cost(at), own + self.size(at))
            })
        };
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let weigh = |pieces: &[Vec<usize>]| -> Vec<(usize, usize)> {
            let pieces = pieces.par_iter();
            let inputs = pieces.map(|batch| self.with_all_it_may_source(batch.iter().copied()));
            inputs.map(|inputs| work(&mut inputs.into_iter())).collect()
        };
        let mut batches: Vec<Costed> = Vec::new();
        for related in self.related(wanted) {
            let once = work(&mut related.iter().copied());
            let mut limits = (BATCH, BATCH_BYTES);
            let pieces = loop {
                let mut pieces = pack(&related, limits, |at| self.size(at));
                let mut sent = weigh(&pieces);
                if pieces.len() > cores && !repeats_little(once, &sent) && pieces.len() <= 2 * cores
                {
                    let most = related.len().div_ceil(cores);
                    pieces = related.chunks(most).map(<[usize]>::to_vec).collect();
                    sent = weigh(&pieces);
                }
                if pieces.len() < 2
                    || repeats_little(once, &sent)
                    || pieces.len() <= cores && shortens(once, &sent)
                {
                    break sent.into_iter().map(|(all, _)| all).zip(pieces);
                }
                limits = (limits.0.saturating_mul(2), limits.1.saturating_mul(2));
            };
            batches.extend(pieces);
        }
        batches.sort_by_key(|(cost, _)| std::cmp::Reverse(*cost));
        batches.into_iter().map(|(_, batch)| batch).collect()
    }

    fn related(&self, wanted: impl IntoIterator<Item = usize>) -> Vec<Vec<usize>> {
        let mut group: Vec<usize> = (0..self.scripts.len()).collect();
        for (at, sources) in self.sources.iter().enumerate() {
            for source in sources {
                let (first, second) = (root_of(&group, at), root_of(&group, *source));
                if let Some(group) = group.get_mut(first.max(second)) {
                    *group = first.min(second);
                }
            }
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for at in wanted {
            groups.entry(root_of(&group, at)).or_default().push(at);
        }
        let (mut large, small): (Vec<_>, Vec<_>) = groups
            .into_values()
            .partition(|members| members.len() > BATCH);
        large.push(small.into_iter().flatten().collect());
        large
    }

    pub(super) fn large_sources(&self) -> BTreeSet<usize> {
        self.sources
            .iter()
            .enumerate()
            .flat_map(|(at, sources)| sources.iter().copied().filter(move |source| *source != at))
            .filter(|at| {
                self.scripts
                    .get(*at)
                    .is_some_and(|script| script.size > BATCH_BYTES)
            })
            .collect()
    }
}

fn root_of(group: &[usize], mut at: usize) -> usize {
    while let Some(next) = group.get(at).copied().filter(|next| *next != at) {
        at = next;
    }
    at
}

fn repeats_little(once: (usize, usize), sent: &[(usize, usize)]) -> bool {
    let little = |once: usize, sent: usize| sent <= once + once.div_euclid(2);
    let all = sent.iter().map(|(all, _)| all).sum();
    let own = sent.iter().map(|(_, own)| own).sum();
    little(once.0, all) && little(once.1, own)
}

fn shortens(once: (usize, usize), sent: &[(usize, usize)]) -> bool {
    let shorter = |once: usize, longest: Option<usize>| {
        longest.is_some_and(|longest| longest.saturating_mul(10) <= once.saturating_mul(7))
    };
    shorter(once.0, sent.iter().map(|(all, _)| *all).max())
        || shorter(once.1, sent.iter().map(|(_, own)| *own).max())
}

fn pack(
    members: &[usize],
    (most, bytes): (usize, usize),
    size: impl Fn(usize) -> usize,
) -> Vec<Vec<usize>> {
    let mut batches: Vec<(usize, Vec<usize>)> = Vec::new();
    for at in members {
        let size = size(*at);
        match batches.last_mut() {
            Some((sum, batch)) if batch.len() < most && *sum + size <= bytes => {
                *sum += size;
                batch.push(*at);
            }
            _ => batches.push((size, vec![*at])),
        }
    }
    batches.into_iter().map(|(_, batch)| batch).collect()
}

fn beside_the_script(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(SCRIPT_FOLDER)?;
    (rest.is_empty() || rest.starts_with('/') || cfg!(windows) && rest.starts_with('\\'))
        .then_some(rest)
}

fn from_folder(path: &str, folder: &str) -> String {
    let folder = if folder.is_empty() { "." } else { folder };
    beside_the_script(path).map_or_else(|| path.to_owned(), |rest| format!("{folder}{rest}"))
}

fn folder_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn name_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(rel, |(_, name)| name)
}

fn personal_settings() -> Option<Settings> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let homes = ["HOME", "USERPROFILE"].map(set).into_iter().flatten();
    let folders = homes.flat_map(|home| {
        let home = PathBuf::from(home);
        [home.join(".config"), home]
    });
    let others = ["XDG_CONFIG_HOME", "APPDATA"]
        .map(set)
        .into_iter()
        .flatten();
    let mut found: Vec<Settings> = folders
        .chain(others.map(PathBuf::from))
        .flat_map(|folder| settings_in(&folder))
        .collect();
    if let Some(options) = set("SHELLCHECK_OPTS") {
        let search = searched_by_options(&options.to_string_lossy());
        found.push(Settings {
            search,
            ..Settings::default()
        });
    }
    if cfg!(unix) && set("HOME").is_none() {
        found.push(Settings::default());
    }
    let first = found.pop()?;
    Some(found.into_iter().fold(first, |mut all, settings| {
        all.search.extend(settings.search);
        all
    }))
}

fn searched_by_options(options: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut words = options.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let long = word
            .strip_prefix("--so")
            .map(|long| long.split_once('=').map(|(_, value)| value));
        let short = word
            .strip_prefix('-')
            .and_then(|word| word.split_once('P'))
            .map(|(_, value)| Some(value).filter(|value| !value.is_empty()));
        let value = long.or(short);
        let value = value.and_then(|value| value.or_else(|| words.peek().copied()));
        let separators = if cfg!(windows) {
            [';', ';']
        } else {
            [':', ';']
        };
        found.extend(value.into_iter().flat_map(|value| {
            let folders = value.split(separators);
            folders.map(str::to_owned)
        }));
    }
    found
}

fn settings_in(folder: &Path) -> Vec<Settings> {
    let is_there = |name: &str| rasp_write::symlink_metadata(&folder.join(name)).is_ok();
    let read = |name: &str| rasp_write::own_file(&folder.join(name));
    let own = CONFIGS
        .into_iter()
        .filter(|name| *name != EDITOR_CONFIG && is_there(name))
        .map(|name| Settings::of(&String::from_utf8_lossy(&read(name).unwrap_or_default())));
    let for_editors = [EDITOR_CONFIG, "editorconfig.ini"]
        .into_iter()
        .filter(|name| is_there(name))
        .map(|name| read(name).map(|bytes| settings_for_editors(&String::from_utf8_lossy(&bytes))))
        .filter(|text| !text.as_ref().is_some_and(String::is_empty))
        .map(|text| Settings::of(&text.unwrap_or_default()));
    own.chain(for_editors).collect()
}

fn search_paths(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines() {
        for value in line.split("source-path=").skip(1) {
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            found.extend(quote.map_or_else(
                || value.split_whitespace().next(),
                |quote| value.split(quote).nth(1),
            ));
        }
    }
    found.into_iter().map(str::to_owned).collect()
}

fn configured_settings(folder: &Path) -> Settings {
    let mut all = Settings::default();
    let places = folder.ancestors();
    let mut has_nearer = false;
    for config in places.flat_map(|dir| CONFIGS.map(|name| dir.join(name))) {
        let is_own = !config.ends_with(EDITOR_CONFIG);
        let read = if is_own && has_nearer {
            rasp_write::read(&config).ok()
        } else {
            rasp_write::own_file(&config)
        };
        let Some(bytes) = read else {
            continue;
        };
        has_nearer |= is_own;
        let text = String::from_utf8_lossy(&bytes);
        let text = if config.ends_with(EDITOR_CONFIG) {
            settings_for_editors(&text)
        } else {
            text.into_owned()
        };
        let own = Settings::of(&text);
        all.may_leave |= own.may_leave || text.contains("external-sources");
        all.may_hide_a_miss |= own.may_hide_a_miss;
        all.search.extend(own.search);
    }
    all
}

pub(super) fn sets_shellcheck(config: &Path) -> bool {
    rasp_write::is_there(config)
        && (!config.ends_with(EDITOR_CONFIG)
            || rasp_write::own_file(config).is_some_and(|bytes| {
                !settings_for_editors(&String::from_utf8_lossy(&bytes)).is_empty()
            }))
}

fn settings_for_editors(text: &str) -> String {
    let settings: Vec<String> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("shellcheck.")?.split_once('='))
        .map(|(key, value)| format!("{}={}", key.trim(), value.trim()))
        .collect();
    settings.join("\n")
}

#[cfg(target_os = "linux")]
pub(super) fn may_source(line: &str) -> bool {
    line.contains("source") || dot_command(line).is_some()
}

#[cfg(target_os = "linux")]
pub(super) fn dot_command(line: &str) -> Option<usize> {
    lone_dots(line).next()
}

fn lone_dots(line: &str) -> impl Iterator<Item = usize> {
    line.match_indices('.').map(|(at, _)| at).filter(|at| {
        let before = line.get(..*at).and_then(|text| text.chars().next_back());
        let after = line.get(at + 1..).and_then(|text| text.chars().next());
        before.is_none_or(|c| c.is_whitespace() || ";&|(){`\"'\\!".contains(c))
            && after.is_none_or(|c| c.is_whitespace() || "\"'\\<>".contains(c))
            && !takes_an_option(line.get(at + 1..).unwrap_or_default())
    })
}

const BEFORE_A_COMMAND: [&str; 12] = [
    "then", "do", "else", "elif", "if", "while", "until", "time", "command", "builtin", "exec",
    "eval",
];

fn sources_a_file(line: &str) -> bool {
    line.contains("source")
        || lone_dots(line).any(|at| {
            let text = line.get(..at).unwrap_or_default();
            let before = text.trim_end();
            before.len() == text.len()
                || before.is_empty()
                || before.ends_with(|c| ";&|(){`!".contains(c))
                || before.split_whitespace().next_back().is_some_and(|word| {
                    BEFORE_A_COMMAND.contains(&word)
                        || word.contains(['<', '>'])
                        || word.contains('=') && !word.starts_with('-')
                })
        })
}

fn takes_an_option(after: &str) -> bool {
    let word = after.split_whitespace().next().unwrap_or_default();
    word.strip_prefix('-')
        .is_some_and(|name| name.len() > 1 && name.starts_with(|c: char| c.is_ascii_alphabetic()))
}

fn skip_expansion(rest: &str) -> &str {
    let close = match rest.chars().next() {
        Some('{') => '}',
        Some('(') => ')',
        Some(c) if c == '_' || c.is_ascii_alphanumeric() => {
            return rest.trim_start_matches(|c: char| c == '_' || c.is_ascii_alphanumeric());
        }
        Some(c) if "@*#?!-$".contains(c) => return rest.get(1..).unwrap_or_default(),
        _ => return rest,
    };
    let open = if close == '}' { '{' } else { '(' };
    let mut depth = 0_usize;
    for (at, c) in rest.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return rest.get(at + 1..).unwrap_or_default();
            }
        }
    }
    ""
}

fn shell_words(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        rest = rest.get(c.len_utf8()..).unwrap_or_default();
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some('\''), c) => word.push(c),
            (_, '$') => rest = skip_expansion(rest),
            (_, '\\') => {
                if let Some(next) = rest.chars().next() {
                    word.push(next);
                    rest = rest.get(next.len_utf8()..).unwrap_or_default();
                }
            }
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c.is_whitespace() || ";&|()<>`".contains(c) => {
                found.push(std::mem::take(&mut word));
            }
            (_, c) => word.push(c),
        }
    }
    found.push(word);
    found
        .into_iter()
        .map(|word| {
            word.strip_prefix("source=")
                .map_or_else(|| word.clone(), str::to_owned)
        })
        .collect()
}

fn words(line: &str) -> Vec<String> {
    let mut plain = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('$') {
        plain.push_str(before);
        plain.push(' ');
        rest = after.trim_start_matches(|c: char| c == '_' || c.is_ascii_alphanumeric());
    }
    plain.push_str(rest);
    plain
        .split(|c: char| c.is_whitespace() || "\"'`(){}[];&|<>=\\,:*?#!".contains(c))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::{BATCH, BATCH_BYTES, Library, Script};

    fn library(scripts: &[(&str, &str)]) -> Library {
        let scripts = scripts
            .iter()
            .map(|(rel, text)| Script::new((*rel).to_owned(), text))
            .collect();
        Library::new(Path::new("."), scripts)
    }

    #[test]
    fn every_way_to_source_a_file_is_found() {
        for line in [
            ". ./lib.sh",
            "\t. lib.sh",
            "\\. \"$DIR/lib.sh\" --quiet",
            "source lib.sh",
            "builtin source '../a/lib.sh'",
            "[ -f lib.sh ] && . ${DIR}/lib.sh",
            "(. a/lib.sh)",
            "# shellcheck source=a/lib.sh",
            "# shellcheck source-path=SCRIPTDIR source=lib.sh",
            "x=`. lib.sh`",
            "'.' lib.sh",
            "true;. lib.sh\r",
            "if [ -f a ]; then . lib.sh; fi",
            "FAST=1 . lib.sh",
            "tar -c . && . lib.sh",
            ". -- lib.sh",
            ". -p lib lib.sh",
            "find . -name a.sh; . lib.sh",
        ] {
            assert!(
                Script::new(String::new(), line)
                    .sourced
                    .iter()
                    .any(|path| path.ends_with("lib.sh")),
                "{line}"
            );
        }
        for line in [
            "bash lib.sh",
            "./lib.sh",
            "echo 1.5 lib.sh",
            "cp a.b lib.sh",
            "tar -c . lib.sh",
            "find . -name lib.sh",
        ] {
            let script = Script::new(String::new(), line);
            assert!(script.sourced.is_empty(), "{line}");
        }
    }

    fn sources_of_the_first(scripts: &[(&str, &str)]) -> Vec<String> {
        let library = library(scripts);
        library
            .with_sources([0])
            .into_iter()
            .filter(|at| *at != 0)
            .map(|at| library.scripts[at].rel.clone())
            .collect()
    }

    #[test]
    fn a_source_is_the_file_shellcheck_would_open_and_not_its_namesakes() {
        for source in [
            ". ./lib.sh",
            ". lib.sh",
            ". ../a/lib.sh",
            ". \"$DIR/lib.sh\"",
            ". \"${DIR}/../a/lib.sh\"",
            ". \"$(dirname \"$0\")/lib.sh\"",
            ". a/lib.sh",
            ". ./'li'b.sh",
            ". \\\n  ./lib.sh",
            ". \\\r\n  ./lib.sh\r",
            ". ./l\\ib.sh",
            ". \"${DIR:-$(pwd)}/lib.sh\"",
            "# shellcheck source=a/lib.sh",
            "# shellcheck source=SCRIPTDIR/lib.sh",
        ] {
            let scripts = [
                ("a/run.sh", source),
                ("a/lib.sh", ""),
                ("b/lib.sh", ""),
                ("b/run.sh", ""),
            ];
            assert_eq!(sources_of_the_first(&scripts), ["a/lib.sh"], "{source}");
        }
        for source in [". ./b/lib.sh", ". /lib.sh", ". ../../../lib.sh"] {
            let scripts = [("a/run.sh", source), ("a/b.sh", ""), ("c/lib.sh", "")];
            assert_eq!(sources_of_the_first(&scripts), [""; 0], "{source}");
        }
    }

    fn reached(scripts: &[(&str, &str)], script: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in scripts {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let scripts: Vec<Script> = scripts
            .iter()
            .filter(|(rel, _)| !rel.ends_with("shellcheckrc"))
            .map(|(rel, text)| Script::new((*rel).to_owned(), text))
            .collect();
        let asked = scripts.iter().position(|it| it.rel == script).unwrap();
        let library = Library::new(dir.path(), scripts);
        let found = library.with_sources([asked]).into_iter();
        let found = found.filter(|at| *at != asked);
        let mut found: Vec<String> = found.map(|at| library.scripts[at].rel.clone()).collect();
        found.sort();
        found
    }

    #[test]
    fn a_path_is_looked_up_from_the_project_root() {
        for (path, expected) in [
            ("./lib/a.sh", &["lib/a.sh"][..]),
            ("lib/a.sh", &["lib/a.sh"]),
            (".//lib//a.sh", &["lib/a.sh"]),
            ("./lib/../lib/a.sh", &["lib/a.sh"]),
            ("x/a.sh", &[]),
            ("'a b.sh'", &["a b.sh"]),
            ("SCRIPTDIR/lib/a.sh", &["lib/a.sh"]),
        ] {
            let text = format!(". {path}");
            let scripts = [
                ("run.sh", text.as_str()),
                ("lib/a.sh", ""),
                ("a.sh", ""),
                ("a b.sh", ""),
            ];
            assert_eq!(reached(&scripts, "run.sh"), expected, "{path}");
        }
    }

    #[test]
    fn a_source_path_says_where_a_name_is_looked_up() {
        let lib = ("lib/v.sh", "");
        let other = ("other/v.sh", "");
        let rc = |text| (".shellcheckrc", text);
        let plain = ("bin/a.sh", ". v.sh");
        for (scripts, expected) in [
            (vec![plain], &[][..]),
            (vec![rc("source-path=lib\n"), plain], &["lib/v.sh"][..]),
            (vec![rc("source-path=\"lib\"\r\n"), plain], &["lib/v.sh"]),
            (
                vec![rc("source-path=SCRIPTDIR/../lib"), plain],
                &["lib/v.sh"],
            ),
            (vec![rc("source-path=../lib"), plain], &[]),
            (vec![rc("source-path=SCRIPTDIR"), plain], &[]),
            (
                vec![("bin/shellcheckrc", "source-path=other"), plain],
                &["other/v.sh"],
            ),
            (
                vec![(
                    "bin/a.sh",
                    "# shellcheck source-path=lib disable=SC2086\n. v.sh",
                )],
                &["lib/v.sh"],
            ),
        ] {
            let scripts = [scripts, vec![lib, other]].concat();
            assert_eq!(reached(&scripts, "bin/a.sh"), expected, "{scripts:?}");
        }
        for path in ["SCRIPTDIR/lib", "SCRIPTDIR/./lib/", "./lib"] {
            let text = format!("# shellcheck source-path={path}\n. ./v.sh");
            let scripts = [("a.sh", text.as_str()), lib, other];
            assert_eq!(reached(&scripts, "a.sh"), ["lib/v.sh"], "{path}");
        }
    }

    #[test]
    fn a_script_reads_what_the_scripts_that_it_reads_read() {
        let scripts = [
            ("a.sh", ". ./b.sh"),
            ("b.sh", ". ./c.sh\n. ./a.sh"),
            ("c.sh", ". ./b.sh"),
            ("d.sh", ". ./a.sh"),
        ];
        assert_eq!(reached(&scripts, "a.sh"), ["b.sh", "c.sh"]);
        assert_eq!(reached(&scripts, "d.sh"), ["a.sh", "b.sh", "c.sh"]);
        let scripts = [
            (".shellcheckrc", "source-path=SCRIPTDIR\n"),
            ("tools/a.sh", ". lib/b.sh"),
            ("tools/lib/b.sh", ". d.sh"),
            ("tools/lib/d.sh", ""),
        ];
        let expected = ["tools/lib/b.sh", "tools/lib/d.sh"];
        assert_eq!(reached(&scripts, "tools/a.sh"), expected);
    }

    #[test]
    fn many_scripts_that_read_a_file_of_their_own_name_are_not_linked() {
        let scripts: Vec<(String, &str)> = (0..300)
            .map(|at| (format!("p{at}/lib.sh"), ". \"$TOP/build/lib.sh\""))
            .collect();
        let scripts: Vec<(&str, &str)> = scripts
            .iter()
            .map(|(name, text)| (name.as_str(), *text))
            .collect();
        assert_eq!(reached(&scripts, "p1/lib.sh"), [""; 0]);
    }

    #[test]
    fn a_source_may_hold_any_character() {
        for name in [
            "my lib.sh",
            "a:b.sh",
            "a,b.sh",
            "a[1].sh",
            "a=b.sh",
            "\u{e9}'.sh",
        ]
        .into_iter()
        .filter(|name| cfg!(unix) || !name.contains(':'))
        {
            let source = format!("[ -z \"$x\" ] || . \"$DIR/{name}\"");
            let rel = format!("a/{name}");
            let scripts = [("a/run.sh", &*source), (&*rel, "")];
            assert_eq!(sources_of_the_first(&scripts), [&*rel], "{name}");
        }
        let directive = "# shellcheck source=\"a/my lib.sh\"";
        let scripts = [("a/run.sh", directive), ("a/my lib.sh", "")];
        assert_eq!(sources_of_the_first(&scripts), ["a/my lib.sh"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_source_reached_through_a_link_is_the_file_itself() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("z/l")).unwrap();
        std::fs::write(root.join("z/l/lib.sh"), "").unwrap();
        std::os::unix::fs::symlink("z/l", root.join("k")).unwrap();
        std::os::unix::fs::symlink("l/lib.sh", root.join("z/ln.sh")).unwrap();
        for source in [". k/lib.sh", ". z/ln.sh"] {
            let scripts = [("run.sh", source), ("z/l/lib.sh", "")]
                .map(|(rel, text)| Script::new(rel.to_owned(), text))
                .into();
            let library = Library::new(root, scripts);
            let found = library.with_sources([0]);
            assert_eq!(found, BTreeSet::from([0, 1]), "{source}");
        }
    }

    #[test]
    fn a_script_that_hides_a_missed_source_is_sent_with_all_it_names() {
        let split = "x=1\n. \"$(\n  dirname \"$0\"\n)/lib.sh\"\n";
        let scripts = |head: &str| {
            let source = format!("{head}{split}");
            sources_of_the_first(&[("a/run.sh", &source), ("a/lib.sh", ""), ("b/lib.sh", "")])
        };
        assert_eq!(scripts(""), [""; 0]);
        for head in [
            "# shellcheck disable=SC1091\n",
            "# shellcheck disable=all\n",
        ] {
            assert_eq!(scripts(head), ["a/lib.sh"], "{head}");
        }
    }

    #[test]
    fn a_script_that_hides_its_misses_is_told() {
        for codes in ["SC1091", "all", "SC1090-SC1099", "SC2086,SC1000-SC1100"] {
            let script = Script::new(String::new(), &format!("# shellcheck disable={codes}\n"));
            assert!(script.settings.may_hide_a_miss, "{codes}");
        }
    }

    #[test]
    fn many_folders_and_many_names_are_looked_up_at_once() {
        let lines = |lines: Vec<String>| lines.join("\n");
        let head = "# shellcheck source-path=SCRIPTDIR disable=SC1091\n";
        let scripts = |count: usize| {
            let list = lines((0..count).map(|at| format!("./p{at}/build.sh")).collect());
            let mut scripts = vec![("ci/all.sh".to_owned(), list)];
            for at in 0..count {
                let copies = (0..20).map(|copy| format!("cp src/a{at}_{copy}.c /usr/x{at}/{copy}"));
                let text = lines(copies.chain(["# run by ci/all.sh".to_owned()]).collect());
                scripts.push((format!("p{at}/build.sh"), text));
            }
            scripts.push(("other.sh".to_owned(), String::new()));
            (count, scripts)
        };
        let dir = tempfile::tempdir().unwrap();
        crate::growth::in_a_straight_line("scripts", 1000, scripts, |(count, scripts)| {
            let scripts = scripts
                .iter()
                .map(|(rel, text)| Script::new(rel.clone(), &format!("{head}{text}")))
                .collect();
            let library = Library::new(dir.path(), scripts);
            assert_eq!(library.with_all_it_may_source([1]).len(), count + 1);
        });
    }

    #[test]
    fn a_library_that_all_scripts_source_leaves_work_for_every_core() {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        for size in [10_000, 60_000, 200_000] {
            let mut scripts = vec![("lib/all.sh".to_owned(), "x".repeat(size))];
            scripts.extend((0..2000).map(|at| (format!("a/{at}.sh"), "../lib/all.sh".to_owned())));
            let text = |text: String| text.replace("../lib", "true\n. ../lib");
            let scripts = scripts
                .into_iter()
                .map(|(rel, script)| Script::new(rel, &text(script)))
                .collect();
            let library = Library::new(Path::new("."), scripts);
            let batches = library.batches(1..2001);
            assert!(batches.len() >= cores.min(4), "{size}: {}", batches.len());
        }
    }

    #[test]
    fn a_source_beside_the_first_script_is_found_from_another_folder() {
        let directive = "# shellcheck source-path=SCRIPTDIR disable=SC1091\n";
        let first = format!("{directive}. ./a/x.sh\n");
        let next = format!("{directive}. SCRIPTDIR/y.sh\n");
        let scripts = [
            ("lib/run.sh", &*first),
            ("a/x.sh", &*next),
            ("lib/y.sh", ""),
        ];
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in scripts {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let scripts = scripts
            .map(|(rel, text)| Script::new(rel.to_owned(), text))
            .into();
        let library = Library::new(dir.path(), scripts);
        let found = library.with_all_it_may_source([0]);
        assert_eq!(found, BTreeSet::from([0, 1, 2]));
    }

    #[test]
    fn a_source_path_among_the_options_is_read() {
        for options in ["-P a:b", "-xPa:b", "--source-path=a:b", "--source-p a:b -x"] {
            let options = if cfg!(windows) {
                options.replace("a:b", "a;b")
            } else {
                options.to_owned()
            };
            assert_eq!(
                super::searched_by_options(&options),
                ["a", "b"],
                "{options}"
            );
        }
        assert_eq!(super::searched_by_options("-x --shell=sh -S info"), [""; 0]);
    }

    #[test]
    fn thousands_of_namesakes_are_sent_once() {
        let text = "# This build.sh fetches the source and compiles it.\n";
        let names: Vec<String> = (0..2000).map(|at| format!("p{at}/build.sh")).collect();
        let mut scripts: Vec<_> = names.iter().map(|rel| (rel.as_str(), text)).collect();
        scripts.push(("a.sh", "# shellcheck source-path=SCRIPTDIR\n"));
        let library = library(&scripts);
        assert!(library.sources.iter().map(Vec::len).sum::<usize>() <= scripts.len());
        let batches = library.batches(0..scripts.len());
        assert_eq!(batches.iter().map(Vec::len).sum::<usize>(), scripts.len());
        let sent = batches
            .iter()
            .map(|batch| library.with_all_it_may_source(batch.iter().copied()).len());
        assert!(sent.sum::<usize>() <= 2 * scripts.len());
    }

    #[test]
    fn scripts_that_all_source_each_other_go_into_few_runs() {
        let scripts: Vec<(String, String)> = (0..100)
            .map(|at| {
                let next = (at + 1) % 100;
                let text = format!(". ./{next}/lib.sh\n{}", "a".repeat(16 * 1024));
                (format!("{at}/lib.sh"), text)
            })
            .collect();
        let mut scripts: Vec<_> = scripts
            .iter()
            .map(|(rel, text)| (rel.as_str(), text.as_str()))
            .collect();
        scripts.push(("other.sh", "true"));
        let library = library(&scripts);
        let batches = library.batches(0..scripts.len());
        assert!(batches.len() <= 2, "{batches:?}");
        let mut held: Vec<usize> = batches.into_iter().flatten().collect();
        held.sort_unstable();
        assert_eq!(held, (0..scripts.len()).collect::<Vec<_>>());
    }

    #[test]
    fn a_source_path_adds_a_folder_to_look_in() {
        for (path, found) in [
            ("shared", "shared/lib.sh"),
            ("'shared'", "shared/lib.sh"),
            ("SCRIPTDIR/../shared", "shared/lib.sh"),
        ] {
            let source = format!("# shellcheck source-path={path}\n. lib.sh\n");
            let scripts = [("a/run.sh", &*source), (found, ""), ("b/lib.sh", "")];
            let sources = sources_of_the_first(&scripts);
            assert_eq!(sources, [found], "{path}");
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a")).unwrap();
        std::fs::write(dir.path().join(".shellcheckrc"), "source-path=shared\n").unwrap();
        let scripts = ["a/run.sh", "shared/lib.sh"]
            .map(|rel| Script::new(rel.to_owned(), ". lib.sh"))
            .into();
        let library = Library::new(dir.path(), scripts);
        assert_eq!(library.with_sources([0]), BTreeSet::from([0, 1]));
    }

    #[test]
    fn a_batch_carries_everything_its_scripts_source() {
        let library = library(&[
            ("a.sh", ". ./b.sh"),
            ("b.sh", ". ./c.sh"),
            ("c.sh", ". ./a.sh"),
            ("d.sh", "echo b.sh"),
        ]);
        assert_eq!(library.with_sources([0]), BTreeSet::from([0, 1, 2]));
        let all = BTreeSet::from([0, 1, 2]);
        assert_eq!(library.sourced_among(&all), all);
        assert_eq!(library.with_sources([3]), BTreeSet::from([3]));
    }

    #[test]
    fn batches_hold_every_script_once_and_large_ones_alone() {
        let large = "a".repeat(BATCH_BYTES + 1);
        let mut scripts = vec![("large.sh".to_owned(), large)];
        scripts.extend((0..100).map(|at| (format!("{at}.sh"), "true\n".to_owned())));
        let scripts: Vec<(&str, &str)> = scripts
            .iter()
            .map(|(rel, text)| (rel.as_str(), text.as_str()))
            .collect();
        let library = library(&scripts);
        let batches = library.batches(0..scripts.len());
        assert_eq!(batches.first(), Some(&vec![0]));
        assert!(batches.iter().all(|batch| batch.len() <= BATCH));
        let mut held: Vec<usize> = batches.into_iter().flatten().collect();
        held.sort_unstable();
        assert_eq!(held, (0..scripts.len()).collect::<Vec<_>>());
    }

    #[test]
    fn only_a_large_script_that_another_one_sources_is_checked_first() {
        let large = format!(". ./large.sh\n{}", "a".repeat(BATCH_BYTES));
        let library = library(&[
            ("large.sh", &large),
            ("unused.sh", &large),
            ("user.sh", ". ./large.sh"),
        ]);
        assert_eq!(library.large_sources(), BTreeSet::from([0]));
    }
}
