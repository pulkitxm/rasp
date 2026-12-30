use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;
use rayon::prelude::*;
use regex::Regex;

use super::fix::Plan;

const MODULES: [&str; 8] = ["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx"];
const COMPONENTS: [&str; 3] = ["vue", "svelte", "astro"];
const BUILT: [&str; 3] = ["js", "mjs", "cjs"];
const BUILD_FOLDERS: [&str; 4] = ["dist", "build", "out", "lib"];
const PROSE: [&str; 12] = [
    "md",
    "markdown",
    "txt",
    "rst",
    "adoc",
    "lock",
    "map",
    "snap",
    "tsbuildinfo",
    "log",
    "csv",
    "svg",
];
const LOCKS: [&str; 4] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "composer.lock",
];

const TASKS: [&str; 7] = ["yml", "yaml", "toml", "sh", "bash", "mk", "just"];
const TASK_FILES: [&str; 5] = [
    "makefile",
    "gnumakefile",
    "justfile",
    "dockerfile",
    "procfile",
];
const LISTS: [&str; 3] = ["pnpm-workspace", "dependabot", "renovate"];

struct Candidate {
    path: PathBuf,
    parts: Vec<String>,
    package: PathBuf,
}

impl Candidate {
    fn is_named_by(&self, token: &[String], is_absolute: bool) -> bool {
        let Some((last, above)) = token.split_last() else {
            return false;
        };
        let Some((name, folders)) = self.parts.split_last() else {
            return false;
        };
        let (stem, extension) = split(name);
        let same_folders = |above: &[String], folders: &[String]| {
            above
                .iter()
                .rev()
                .zip(folders.iter().rev())
                .all(|(one, other)| one == other)
        };
        let (token_stem, token_extension) = split(last);
        let is_file = last == name
            || (token_stem == stem
                && token_extension.is_some_and(|found| BUILT.contains(&found))
                && extension.is_some_and(|own| MODULES.contains(&own)));
        let is_known =
            extension.is_some_and(|own| MODULES.contains(&own) || COMPONENTS.contains(&own));
        let is_bare = !is_file && is_known && last == stem;
        if is_file || is_bare {
            if stem == "index" && above.is_empty() && !folders.is_empty() {
                return false;
            }
            if same_folders(above, folders) {
                return true;
            }
            let is_built = above
                .iter()
                .position(|folder| BUILD_FOLDERS.contains(&folder.as_str()))
                .and_then(|at| above.get(at + 1..));
            return is_built.is_some_and(|above| same_folders(above, folders))
                || (is_file && is_absolute);
        }
        stem == "index" && is_known && token.len() > 1 && same_folders(token, folders)
    }

    fn is_at(&self, path: &Path) -> bool {
        let without = self.path.with_extension("");
        self.path == path
            || without == path
            || without == path.join("index")
            || (BUILT.contains(&extension(path)) && without == path.with_extension(""))
    }
}

struct Names {
    top: PathBuf,
    candidates: Vec<Candidate>,
    by_stem: HashMap<String, Vec<usize>>,
    odd: Vec<(String, usize)>,
}

static TOKEN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_@~#./\\+-]*[\p{L}\p{N}_-]").ok());
static HANDLER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)handler["']?\s*[:=]\s*["']?([\w./-]+)\.\w+"#).ok());

fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
}

fn is_code(path: &Path) -> bool {
    MODULES.contains(&extension(path)) || COMPONENTS.contains(&extension(path))
}

fn split(name: &str) -> (&str, Option<&str>) {
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map_or((name, None), |(stem, extension)| (stem, Some(extension)))
}

fn parts(path: &str) -> Vec<String> {
    path.split(['/', '\\'])
        .filter(|part| !matches!(*part, "" | "." | ".." | "~" | "@" | "#"))
        .map(str::to_lowercase)
        .collect()
}

fn package_of(top: &Path, path: &Path) -> PathBuf {
    path.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(top))
        .find(|dir| dir.join("package.json").is_file())
        .unwrap_or(top)
        .to_path_buf()
}

fn top_of(base: &Path) -> PathBuf {
    base.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(base)
        .to_path_buf()
}

fn joined(dir: &Path, relative: &str) -> PathBuf {
    let mut path = dir.to_path_buf();
    for part in Path::new(&relative.replace('\\', "/")).components() {
        match part {
            Component::ParentDir => _ = path.pop(),
            Component::Normal(name) => path.push(name),
            _ => {}
        }
    }
    path
}

fn is_one_of(path: &Path, extensions: &[&str]) -> bool {
    extensions
        .iter()
        .any(|extension| path.with_added_extension(extension).is_file())
}

fn leads_somewhere(path: &Path) -> bool {
    let built = BUILT.contains(&extension(path)) && is_one_of(&path.with_extension(""), &MODULES);
    path.is_file()
        || built
        || is_one_of(path, &MODULES)
        || is_one_of(path, &COMPONENTS)
        || is_one_of(&path.join("index"), &MODULES)
}

impl Names {
    fn new(top: PathBuf, paths: &BTreeSet<PathBuf>) -> Self {
        let mut names = Self {
            top,
            candidates: Vec::new(),
            by_stem: HashMap::new(),
            odd: Vec::new(),
        };
        for path in paths {
            let relative = crate::engine::relative(&names.top, path);
            let parts = parts(&relative);
            let Some(last) = parts.last() else {
                continue;
            };
            let index = names.candidates.len();
            let stem = split(last).0.to_owned();
            let folder = parts.len().checked_sub(2).and_then(|at| parts.get(at));
            if stem == "index"
                && let Some(folder) = folder
            {
                names.by_stem.entry(folder.clone()).or_default().push(index);
            }
            names.by_stem.entry(stem).or_default().push(index);
            let plain = |name: &str| {
                name.chars()
                    .all(|c| c.is_alphanumeric() || "_@~#./+-".contains(c))
            };
            if !plain(&relative) {
                let from = relative
                    .rmatch_indices('/')
                    .nth(1)
                    .map_or(0, |(at, _)| at + 1);
                let tail = relative.get(from..).unwrap_or(&relative).to_owned();
                names.odd.push((tail, index));
            }
            names.candidates.push(Candidate {
                package: package_of(&names.top, path),
                path: path.clone(),
                parts,
            });
        }
        names
    }

    fn token(&self, from: &Path, token: &str, found: &mut BTreeSet<usize>) {
        if token.starts_with("//") {
            return;
        }
        let token = token.trim_end_matches('.');
        let parts = parts(token);
        let Some(last) = parts.last() else {
            return;
        };
        let has_folder = token.contains(['/', '\\']);
        if !has_folder && split(last).1.is_none() {
            return;
        }
        let known = [Some(last.as_str()), Some(split(last).0)];
        let mut candidates: Vec<usize> = known
            .iter()
            .flatten()
            .filter_map(|stem| self.by_stem.get(*stem))
            .flatten()
            .copied()
            .collect();
        candidates.sort_unstable();
        candidates.dedup();
        candidates.retain(|index| !found.contains(index));
        if candidates.is_empty() {
            return;
        }
        let is_relative = token.starts_with("./") || token.starts_with("../");
        let resolved = (is_relative && from.starts_with(&self.top))
            .then(|| joined(from.parent().unwrap_or(&self.top), token))
            .filter(|path| leads_somewhere(path));
        let package = is_code(from).then(|| package_of(&self.top, from));
        for index in candidates {
            let Some(candidate) = self.candidates.get(index) else {
                continue;
            };
            let by_name = || {
                package.as_ref().is_none_or(|own| *own == candidate.package)
                    && candidate.is_named_by(&parts, token.starts_with('/'))
            };
            let is_named = resolved
                .as_ref()
                .map_or_else(by_name, |path| candidate.is_at(path));
            if is_named {
                _ = found.insert(index);
            }
        }
    }

    fn in_text(&self, from: &Path, text: &str) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        for token in TOKEN.iter().flat_map(|token| token.find_iter(text)) {
            self.token(from, token.as_str(), &mut found);
        }
        for handler in HANDLER.iter().flat_map(|named| named.captures_iter(text)) {
            if let Some(named) = handler.get(1) {
                self.token(from, &format!("{}.js", named.as_str()), &mut found);
            }
        }
        for (name, index) in &self.odd {
            if text.contains(name.as_str()) {
                _ = found.insert(*index);
            }
        }
        found
    }

    fn paths(&self, found: BTreeSet<usize>) -> impl Iterator<Item = &PathBuf> {
        found
            .into_iter()
            .filter_map(|index| self.candidates.get(index))
            .map(|candidate| &candidate.path)
    }
}

fn is_silent(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    (PROSE.contains(&extension(Path::new(&name))) && name != "cmakelists.txt")
        || LOCKS.contains(&name.as_str())
        || name.ends_with("ignore")
        || name == "codeowners"
        || name == ".git"
        || [
            "tsconfig",
            "jsconfig",
            "knip.",
            ".knip",
            "sonar-project",
            "codecov",
            ".codecov",
        ]
        .iter()
        .any(|start| name.starts_with(start))
}

fn decoded(bytes: Vec<u8>) -> Option<String> {
    crate::engine::utf16(&bytes).or_else(|| {
        String::from_utf8(bytes).map_or_else(
            |error| {
                let bytes = error.as_bytes();
                (!bytes.contains(&0)).then(|| String::from_utf8_lossy(bytes).into_owned())
            },
            Some,
        )
    })
}

fn text_of(path: &Path) -> std::io::Result<Option<String>> {
    let kind = path.symlink_metadata()?;
    if kind.is_symlink() {
        let target = std::fs::read_link(path)?;
        return Ok(Some(target.to_string_lossy().replace('\\', "/")));
    }
    if !kind.is_file() || kind.len() > crate::skipped::MAX_BYTES {
        return Ok(None);
    }
    Ok(decoded(rasp_write::read(path)?).and_then(|text| without_silent_fields(path, text)))
}

fn without_silent_fields(path: &Path, text: String) -> Option<String> {
    if path.file_name().is_some_and(|name| name == "package.json")
        && let Ok(mut manifest) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(fields) = manifest.as_object_mut()
    {
        for silent in ["knip", "description", "eslintIgnore"] {
            drop(fields.remove(silent));
        }
        if fields.get("private").and_then(serde_json::Value::as_bool) == Some(true) {
            drop(fields.remove("files"));
        }
        return serde_json::to_string(&manifest).ok();
    }
    Some(text)
}

fn tracked_but_ignored(top: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    if !top.join(".git").exists() {
        return Ok(Vec::new());
    }
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--ignored",
        "--exclude-standard",
    ];
    let listed = match crate::hooks::git::look(top, &args) {
        Ok(listed) => listed.stdout,
        Err(error) => {
            let refused = error.downcast::<std::io::Error>().ok();
            return refused
                .filter(|error| !rasp_write::is_absent(error))
                .map_or_else(|| Ok(Vec::new()), Err);
        }
    };
    let is_searched = |path: &PathBuf| {
        !path
            .ancestors()
            .take_while(|dir| *dir != top)
            .any(|dir| dir.is_dir() && crate::engine::is_excluded_dir(top, dir))
    };
    Ok(crate::hooks::git::listed(&listed)
        .into_iter()
        .map(|name| top.join(name))
        .filter(is_searched)
        .collect())
}

fn failed(error: ignore::Error) -> Option<(PathBuf, std::io::Error)> {
    match error {
        ignore::Error::WithDepth { err, .. } => failed(*err),
        ignore::Error::WithPath { path, err } => err.into_io_error().map(|error| (path, error)),
        _ => None,
    }
}

type Unread = Vec<(PathBuf, std::io::Error)>;

fn searched(top: &Path) -> (Vec<PathBuf>, Unread) {
    let start = top.to_path_buf();
    let mut walk = rasp_grep::ignore::WalkBuilder::new(top);
    _ = walk.hidden(false).filter_entry(move |entry| {
        !entry.file_type().is_some_and(|kind| kind.is_dir())
            || entry.depth() == 0
            || (entry.file_name() != ".git"
                && !crate::engine::is_excluded_dir(&start, entry.path()))
    });
    let mut unread = Vec::new();
    let mut paths =
        crate::survey::files_below_with(&walk, |_| true, |error| unread.extend(failed(error)));
    match tracked_but_ignored(top) {
        Ok(more) => paths.extend(more),
        Err(error) => unread.push((top.to_path_buf(), error)),
    }
    (paths, unread)
}

fn named_in(top: &Path, names: &Names, unused: &HashSet<&PathBuf>) -> (BTreeSet<PathBuf>, Unread) {
    let (mut paths, mut unread) = searched(top);
    paths.retain(|path| !is_silent(path) && !unused.contains(path));
    let look = |path: &PathBuf| -> Result<Vec<PathBuf>, (PathBuf, std::io::Error)> {
        let text = text_of(path).map_err(|error| (path.clone(), error))?;
        Ok(text.map_or_default(|text| names.paths(names.in_text(path, &text)).cloned().collect()))
    };
    let looked: Vec<_> = if rasp_write::has_workers() {
        paths.par_iter().map(look).collect()
    } else {
        paths.iter().map(look).collect()
    };
    let mut found = BTreeSet::new();
    for held in looked {
        match held {
            Ok(held) => found.extend(held),
            Err(error) => unread.push(error),
        }
    }
    unread.retain(|(_, error)| error.kind() != std::io::ErrorKind::NotFound);
    (found, unread)
}

fn imports(text: &str, name: &str) -> bool {
    ['"', '\'', '`'].iter().any(|quote| {
        [format!("{quote}{name}{quote}"), format!("{quote}{name}/")]
            .iter()
            .any(|written| text.contains(written.as_str()))
    })
}

fn holds_tasks(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    let is_a_task_file = TASKS.contains(&extension(Path::new(&name)))
        || TASK_FILES
            .iter()
            .any(|known| split(&name).0 == *known || name == *known);
    is_a_task_file && !is_silent(path) && !LISTS.iter().any(|list| name.starts_with(list))
}

fn runs(text: &str, command: &str) -> bool {
    text.match_indices(command).any(|(at, _)| {
        let (before, rest) = text.split_at(at);
        let after = rest.strip_prefix(command).unwrap_or_default();
        let starts = before.ends_with(".bin/")
            || !before.ends_with(|c: char| c.is_alphanumeric() || "_-@/.".contains(c));
        let next = after.trim_start_matches([' ', '\t']);
        let ends = after.is_empty() || after.starts_with([' ', '\t', '\r', '\n', '"', '\'', '`']);
        starts && ends && !next.starts_with([':', '='])
    })
}

fn hold_what_tasks_run(plan: &mut Plan, top: &Path) -> (usize, Unread) {
    if plan.dependencies.is_empty() {
        return (0, Vec::new());
    }
    let (paths, _) = searched(top);
    let mut texts = Vec::new();
    let mut unread = Vec::new();
    for path in paths.into_iter().filter(|path| holds_tasks(path)) {
        match text_of(&path) {
            Ok(text) => texts.extend(text),
            Err(error) => unread.push((path, error)),
        }
    }
    let before = plan.dependencies.len();
    plan.dependencies.retain(|(manifest, _, name)| {
        let from = manifest.parent().unwrap_or(top);
        let commands = super::find_manifest(from, top, name).map_or_else(
            || BTreeSet::from([super::binaries::last_segment(name)]),
            |package| super::binaries::binary_names(name, package.get("bin")),
        );
        let is_run = |text: &String| commands.iter().any(|command| runs(text, command));
        !texts.iter().any(is_run)
    });
    (before - plan.dependencies.len(), unread)
}

#[derive(Debug, Default)]
pub(crate) struct Held {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) run_by_tasks: usize,
    pub(crate) by_unread: bool,
}

fn remove_nothing(plan: &mut Plan) -> Held {
    plan.files.clear();
    plan.exports.clear();
    plan.dependencies.clear();
    Held {
        by_unread: true,
        ..Held::default()
    }
}

pub(crate) fn hold(plan: &mut Plan, cwd: &Path) -> Result<Held> {
    let tree = crate::config::Tree::new(cwd, None)?;
    let excluded = |path: &Path| -> Result<bool> {
        let home = tree.home(path.parent().unwrap_or(cwd))?;
        let ignored = |walk: &mut rasp_grep::ignore::WalkBuilder| {
            _ = walk.add_custom_ignore_filename(".raspignore");
        };
        Ok(path.starts_with(cwd)
            && (home.excludes(path) || crate::engine::is_left_out(cwd, path, ignored)))
    };
    let mut left = BTreeMap::new();
    let changed = plan.exports.iter().map(|removal| &removal.path);
    let manifests = plan.dependencies.iter().map(|(path, _, _)| path);
    let unused = plan.files.iter().map(|(path, _)| path);
    for path in unused.chain(changed).chain(manifests) {
        if !left.contains_key(path) {
            _ = left.insert(path.clone(), excluded(path)?);
        }
    }
    let is_left = |path: &PathBuf| left.get(path) == Some(&true);
    plan.exports.retain(|removal| !is_left(&removal.path));
    plan.dependencies.retain(|(path, _, _)| !is_left(path));
    let top = top_of(cwd);
    let (run_by_tasks, unread) = hold_what_tasks_run(plan, &top);
    let mut by_unread = false;
    for (path, error) in unread {
        if !excluded(&path)? {
            crate::skipped::unread(&path, &error);
            by_unread = true;
        }
    }
    if by_unread {
        return Ok(remove_nothing(plan));
    }
    if plan.files.is_empty() {
        return Ok(Held {
            run_by_tasks,
            ..Held::default()
        });
    }
    let unused: HashSet<&PathBuf> = plan.files.iter().map(|(path, _)| path).collect();
    let mut wanted: BTreeSet<PathBuf> = unused.iter().map(|path| (*path).clone()).collect();
    wanted.extend(plan.exports.iter().map(|removal| removal.path.clone()));
    let names = Names::new(top.clone(), &wanted);
    let (wanted, unread) = named_in(&top, &names, &unused);
    for (path, error) in unread {
        if !excluded(&path)? {
            crate::skipped::unread(&path, &error);
            by_unread = true;
        }
    }
    if by_unread {
        return Ok(remove_nothing(plan));
    }
    let mut stays: BTreeSet<PathBuf> = BTreeSet::new();
    let mut used: BTreeSet<PathBuf> = BTreeSet::new();
    let mut packages: BTreeSet<String> = BTreeSet::new();
    let mut next: Vec<PathBuf> = wanted
        .into_iter()
        .chain(
            unused
                .iter()
                .filter(|path| is_left(path))
                .map(|path| (*path).clone()),
        )
        .filter(|path| unused.contains(path))
        .collect();
    while let Some(path) = next.pop() {
        if !stays.insert(path.clone()) {
            continue;
        }
        let Ok(Some(text)) = text_of(&path) else {
            continue;
        };
        for (_, _, name) in &plan.dependencies {
            if imports(&text, name) {
                _ = packages.insert(name.clone());
            }
        }
        for found in names.paths(names.in_text(&path, &text)) {
            if unused.contains(found) {
                next.push(found.clone());
            } else {
                _ = used.insert(found.clone());
            }
        }
    }
    let held = stays.iter().filter(|path| !is_left(path));
    let files = held.cloned().collect();
    plan.files.retain(|(path, _)| !stays.contains(path));
    plan.exports.retain(|removal| !used.contains(&removal.path));
    plan.dependencies
        .retain(|(_, _, name)| !packages.contains(name));
    Ok(Held {
        files,
        run_by_tasks,
        by_unread,
    })
}
