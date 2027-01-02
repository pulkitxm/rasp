use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use anyhow::{Result, bail};
use rasp_cfamily::safe::Failure;
use rasp_cfamily::tool::Outcome;

use twox_hash::XxHash3_128;

use super::batches::Formatted;
use super::kept::Kept;
use super::managed::{Archive, Asset, Tool};
use super::tidy_commands::{
    DATABASE, Database, FLAGS, Flags, Folders, Given, Refusal, flags_file, system_folders,
    unknown_flags,
};
use super::tidy_sources::{
    Cpp, Includers, Reach, Twin, Utf8Views, cleaned, is_a_system_header, is_all_seen_by_c,
    is_header, other_languages, starts_as_cpp, twin, unescaped, unknown_to_clang, utf16_sources,
};
use super::tool_key::Key;
use super::{FileFailure, Found, run_bounded, run_tool, run_tool_with};
use crate::cache::{Later, Lookup, ResultCache};
use crate::child::Stopped;
#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CppLint {
    compile_commands: Option<String>,
    checks: Option<String>,
}
use crate::diagnostic::{Diagnostic, Severity};
use crate::text::Text;

pub(crate) static CLANG_TIDY: Tool = Tool {
    name: "clang-tidy",
    version: "23.1.7",
    env: "RASP_CLANG_TIDY",
    assets: &[
        Asset {
            target: "linux-gnu-x86_64",
            url: "https://files.pythonhosted.org/packages/9e/16/8a93d3254168e76815c67fa55a8ac5d6273ed679a47a2d9405d915bb06af/clang_tidy-23.1.7-py2.py3-none-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl",
            sha256: "214aa1dc4a7ddb08b526b12019dea94735b1ed965663b05919f2ad73da1a67ed",
            archive: Archive::ZipTree(&["clang_tidy/data/bin/clang-tidy", "clang_tidy/data/lib/"]),
            member: "clang_tidy/data/bin/clang-tidy",
        },
        Asset {
            target: "linux-gnu-aarch64",
            url: "https://files.pythonhosted.org/packages/65/92/16d78c4be8cb8ae0c4a36df1cfc12cee2adaa2edb2da3613a5a4fff48f7a/clang_tidy-23.1.7-py2.py3-none-manylinux_2_26_aarch64.manylinux_2_28_aarch64.whl",
            sha256: "70648c5a8a452bceb6f063d8a5f14bff2dd03ab79b13bbb331909ece9044ec3c",
            archive: Archive::ZipTree(&["clang_tidy/data/bin/clang-tidy", "clang_tidy/data/lib/"]),
            member: "clang_tidy/data/bin/clang-tidy",
        },
        Asset {
            target: "linux-musl-x86_64",
            url: "https://files.pythonhosted.org/packages/d5/65/d9e4c0ca4ea4930a84e6bc7e6188550a817de721ad302871f8d3b74f3b49/clang_tidy-23.1.7-py2.py3-none-musllinux_1_2_x86_64.whl",
            sha256: "c51d5edae9c4656e0620846f019f927fbc83fce8bafb4d25a1b6dee4609e553c",
            archive: Archive::ZipTree(&[
                "clang_tidy/data/bin/clang-tidy",
                "clang_tidy/data/lib/",
                "clang_tidy.libs/",
            ]),
            member: "clang_tidy/data/bin/clang-tidy",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://files.pythonhosted.org/packages/57/09/a176ea1c10d65c3999467ad7aa7fa990795ca8a4c933d5a34a772e1e4fa3/clang_tidy-23.1.7-py2.py3-none-macosx_10_9_x86_64.whl",
            sha256: "f9d8200f7eff62b9f66aea9efbb6641ae96d54a55ba1f2a3aee0f21113d3db88",
            archive: Archive::ZipTree(&["clang_tidy/data/bin/clang-tidy", "clang_tidy/data/lib/"]),
            member: "clang_tidy/data/bin/clang-tidy",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://files.pythonhosted.org/packages/0a/f6/73a789740819623e0915265652b89104c6ef85162da043f9a2f17c33c547/clang_tidy-23.1.7-py2.py3-none-macosx_11_0_arm64.whl",
            sha256: "86314492bb85505022c0ce734b19cfb1e85e0c3337974a93e8d6eed7200cf36d",
            archive: Archive::ZipTree(&["clang_tidy/data/bin/clang-tidy", "clang_tidy/data/lib/"]),
            member: "clang_tidy/data/bin/clang-tidy",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://files.pythonhosted.org/packages/8d/3f/b137a40cfd586f3565fdd3ef9bef8276596b98306bf7f1c4fec3ccea85b1/clang_tidy-23.1.7-py2.py3-none-win_amd64.whl",
            sha256: "c74bcd3cc490c777dce5ea3176907f19a5ff7b0fb106c5bdfbb45a2d2bb7fbe1",
            archive: Archive::ZipTree(&["clang_tidy/data/bin/clang-tidy", "clang_tidy/data/lib/"]),
            member: "clang_tidy/data/bin/clang-tidy.exe",
        },
    ],
};

const DEFAULT_CHECKS: &str = "clang-diagnostic-*,bugprone-*,-bugprone-easily-swappable-parameters";

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static DIAGNOSTIC: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"^(.+?):(\d+):(\d+): (warning|error): (.*) \[([^\]]+?)(?:,-warnings-as-errors)?\]$",
    )
    .expect("valid clang-tidy pattern")
});

fn compile_commands(root: &Path, options: &CppLint) -> Result<Option<PathBuf>> {
    if let Some(value) = &options.compile_commands {
        let path = root.join(value);
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).unwrap_or(path)
        };
        if !rasp_write::is_there(&dir.join(DATABASE)) {
            bail!("no compile_commands.json in {}", dir.display());
        }
        return Ok(Some(dir));
    }
    if rasp_write::is_there(&root.join(DATABASE)) {
        return Ok(Some(root.to_path_buf()));
    }
    let mut builds: Vec<PathBuf> = rasp_write::list(root)?
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|dir| rasp_write::is_there(&dir.join(DATABASE)) && !rasp_write::is_closed(dir))
        .collect();
    builds.sort();
    Ok(builds.into_iter().next())
}

const SEARCHED: usize = 500;

const BREAKS_THE_LINE: &str =
    "its path holds a line break, and the report of clang-tidy cannot be read then";

pub(crate) fn missing_headers(
    root: &Path,
    home: impl Fn(&str) -> Option<Arc<crate::config::Home>>,
    linted: &[PathBuf],
    found: &[Diagnostic],
) -> Option<String> {
    let files: BTreeSet<&str> = found
        .iter()
        .filter(|item| item.rule == COMPILE_ERROR && item.message.ends_with("file not found"))
        .map(|item| item.path.as_str())
        .collect();
    let files: Vec<&str> = files
        .into_iter()
        .filter(|path| {
            home(path).is_some_and(|home| {
                matches!(compile_commands(root, &home.config.lint.cpp), Ok(None))
            })
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    let settings = |path: &str| Some(format!("{:?}", home(path)?.config.lint.cpp));
    let mut together: BTreeMap<String, usize> = files
        .iter()
        .filter_map(|path| Some((settings(path)?, 0)))
        .collect();
    for file in linted {
        let file = crate::engine::relative(root, file);
        if is_c_family(&file)
            && let Some(count) = settings(&file).and_then(|all| together.get_mut(&all))
        {
            *count += 1;
        }
    }
    let files = crate::style::plural(files.len(), "file");
    let linted = together.into_values().max().unwrap_or_default();
    let search = if linted > SEARCHED {
        format!(
            "; rasp searches the project for them only when it lints at most {SEARCHED} C and C++ files, and this run has {}",
            crate::style::thousands(linted)
        )
    } else {
        String::new()
    };
    Some(format!(
        "clang-tidy could not find headers included in {files}, because there is no compile_commands.json with the include folders; CMake writes one with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON and Meson always does{search}"
    ))
}

fn config_folder(folder: &Path) -> Option<&Path> {
    folder.ancestors().find(|dir| {
        rasp_write::is_there(&dir.join(".clang-tidy"))
            || rasp_write::is_there(&dir.join("_clang-tidy"))
    })
}

fn config_without_removed_key(folder: &Path) -> Option<String> {
    let config = folder
        .ancestors()
        .map(|dir| dir.join(".clang-tidy"))
        .find(|config| rasp_write::is_there(config))?;
    let text = rasp_write::own_text(&config)?;
    let kept: String = text
        .split_inclusive('\n')
        .filter(|line| !line.starts_with("AnalyzeTemporaryDtors:"))
        .collect();
    let inherits = kept
        .lines()
        .filter_map(|line| line.strip_prefix("InheritParentConfig:"))
        .any(|value| value.trim_start().starts_with("true"));
    (kept.len() < text.len() && !kept.trim().is_empty() && !inherits).then_some(kept)
}

fn tidy_args(options: &CppLint) -> Vec<String> {
    let mut args = vec!["--quiet".to_owned(), "--allow-no-checks".to_owned()];
    if let Some(checks) = &options.checks {
        args.push(format!("--checks={checks}"));
    }
    args.push("--use-color=false".to_owned());
    args
}

fn sysroot() -> Option<&'static str> {
    static SDK: OnceLock<Option<String>> = OnceLock::new();
    SDK.get_or_init(|| {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let output = crate::child::unlimited(Command::new("xcrun").arg("--show-sdk-path")).ok()?;
        let path = String::from_utf8(output.stdout).ok()?.trim().to_owned();
        (output.status.success() && !path.is_empty()).then_some(path)
    })
    .as_deref()
}

const INCLUDES: [&str; 2] = ["--extra-arg=-Xclang", "--extra-arg=-H"];

const DRIVER: &str = "--extra-arg=-v";

const END_OF_OPTIONS: &str = "--";

const NO_INPUT: &str = "expected exactly one compiler job in ''";

const REMOVED_ARG: &str = "--removed-arg";

const ALIASES_OF_A_HEADER: &str = "-misc-unused-alias-decls";

const MACROS_OF_A_HEADER: [&str; 2] = ["--extra-arg=-Xclang", "--extra-arg=-Wno-unused-macros"];

pub(super) const COMPILE_ERROR: &str = "clang-tidy/clang-diagnostic-error";

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &CppLint,
    cache: bool,
) -> Result<super::lint_cache::Linted> {
    let base = tidy_args(options);
    let database = compile_commands(root, options)?;
    let flags = flags_file(root);
    let given = Given::read(root, files, database.as_deref(), &flags);
    let since = Later::from_now();
    let opened = if cache {
        open_cache(root, files, database.as_deref(), &(&base, &flags), &given)
    } else {
        None
    };
    let tidy = Tidy {
        root,
        base,
        adds_flags: given.adds_flags(),
        given,
        flags,
        database: Database::new(database),
        watching: opened.is_some(),
        searching: files.len() <= SEARCHED,
        views: Utf8Views::default(),
        includers: Includers::default(),
        whole: Mutex::default(),
        parts: Mutex::default(),
        without_cuda: Mutex::default(),
    };
    let merged = Merged::default();
    let failures = if let Some((results, inputs)) = opened {
        lint_cached(&tidy, files, (&results, &inputs, since), &merged)?
    } else {
        let mut all: Vec<(usize, &PathBuf)> = files.iter().enumerate().collect();
        all.sort_by_cached_key(|(_, file)| largest_first(file));
        bounded(all, |(at, file)| {
            let rel = crate::engine::relative(root, file);
            let run = tidy.check(&rel)?;
            let failure = run.file_failure(&rel);
            merged.add(at, run.found);
            Ok(failure)
        })?
    };
    let mut linted = super::lint_cache::Linted::from(merged.into_found());
    for failure in failures.into_iter().flatten() {
        if let Some(why) = waits_for(&failure.reason) {
            linted
                .skipped
                .push(crate::skipped::Skipped::new(&failure.path, why));
        } else {
            linted.failed.push(failure);
        }
    }
    linted.failed.sort_by(|a, b| a.path.cmp(&b.path));
    tidy.database.report(root, CLANG_TIDY.name, &mut linted);
    Ok(linted)
}

const NOT_ALONE: &str = "does not compile without the file that includes it";
const CLOCK: &str = "SOURCE_DATE_EPOCH";
const SDKS: [(&str, &str); 2] = [
    (WITHOUT_CUDA, "the CUDA toolkit"),
    ("cannot find ROCm device library", "ROCm"),
];

fn waits_for(reason: &str) -> Option<String> {
    if reason.starts_with(NOT_ALONE) {
        return Some(reason.to_owned());
    }
    SDKS.iter()
        .find(|(sign, _)| reason.contains(sign))
        .map(|(_, sdk)| format!("waiting for {sdk}, which it is written for"))
}

fn open_cache(
    root: &Path,
    files: &[PathBuf],
    database: Option<&Path>,
    settings: &(&Vec<String>, &Vec<String>),
    given: &Given,
) -> Option<(ResultCache, Inputs)> {
    let mut key = Key::new(format!(
        "{settings:?}{database:?}{DEFAULT_CHECKS}{:?}",
        sysroot()
    ));
    if given.reads_other_files()
        || key.tool(&CLANG_TIDY).is_none()
        || key
            .ancestors(files, &[".clang-tidy", "_clang-tidy", FLAGS])
            .is_none()
    {
        return None;
    }
    key.env(&[
        "CPATH",
        "C_INCLUDE_PATH",
        "CPLUS_INCLUDE_PATH",
        "OBJC_INCLUDE_PATH",
        "SDKROOT",
        "INCLUDE",
        CLOCK,
    ]);
    if let Some(dir) = database {
        for above in dir.ancestors() {
            key.files([above.join(DATABASE), above.join(FLAGS)]);
        }
    }
    let namespace = key.finish(CACHE, |_, _| false)?;
    let results = ResultCache::open(root, CACHE, namespace);
    results
        .enabled()
        .then_some((results, Inputs { key, namespace }))
}

const CACHE: &str = "lint-clang-tidy";

struct Inputs {
    key: Key,
    namespace: u128,
}

impl Inputs {
    fn are_the_same(&self) -> bool {
        self.key.has_the_same_tools()
            && self.key.finish(CACHE, |_, _| false) == Some(self.namespace)
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct Watched {
    deps: BTreeSet<PathBuf>,
    inner: BTreeSet<PathBuf>,
    bases: BTreeSet<PathBuf>,
    missing: BTreeSet<String>,
    run_in: BTreeSet<PathBuf>,
}

impl Watched {
    fn read(
        stderr: &str,
        main: PathBuf,
        folders: &Folders,
        found: &[Found],
        preincluding: bool,
    ) -> Option<Self> {
        if folders.known().is_empty() {
            return None;
        }
        let mut watched = Self {
            deps: BTreeSet::from([main]),
            run_in: folders.known().iter().cloned().collect(),
            ..Self::default()
        };
        let mut listing = false;
        let mut search: BTreeSet<PathBuf> = BTreeSet::new();
        for line in stderr.lines() {
            if let Some(header) = header(line) {
                watched.deps.extend(folders.each(&header));
            } else if line.starts_with("#include ") && line.ends_with("search starts here:") {
                listing = true;
            } else if line == "End of search list." {
                listing = false;
            } else if let Some(missing) = line
                .strip_prefix("ignoring nonexistent directory \"")
                .and_then(|rest| rest.strip_suffix('"'))
            {
                search.extend(folders.each(missing));
            } else if preincluding && !line.starts_with(' ') && !line.ends_with(':') {
                let header = unescaped(line);
                let headers = folders.each(&header).filter(|header| header.is_file());
                watched.deps.extend(headers);
            } else if listing && let Some(entry) = line.strip_prefix(' ') {
                let entry = entry
                    .strip_suffix(" (framework directory)")
                    .or_else(|| entry.strip_suffix(" (headermap)"))
                    .unwrap_or(entry);
                search.extend(folders.each(entry));
            }
        }
        watched.inner = watched
            .deps
            .iter()
            .filter_map(|dep| dep.parent())
            .flat_map(|folder| {
                folder
                    .ancestors()
                    .filter(|base| search.contains(*base))
                    .filter_map(|base| folder.strip_prefix(base).ok())
            })
            .filter(|inner| !inner.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .collect();
        watched.deps = shortened(std::mem::take(&mut watched.deps));
        watched.bases = shortened(search);
        watched.bases.extend(
            watched
                .deps
                .iter()
                .filter_map(|dep| dep.parent().map(Path::to_path_buf)),
        );
        watched.missing = found
            .iter()
            .filter(|item| item.rule == COMPILE_ERROR)
            .filter_map(|item| NOT_FOUND.captures(&item.message)?.get(1))
            .map(|name| name.as_str().to_owned())
            .collect();
        Some(watched)
    }

    fn with_embedded(mut self, root: &Path) -> Option<Self> {
        let mut embedded = Vec::new();
        for dep in self.deps.iter().filter(|dep| dep.starts_with(root)) {
            let bytes = rasp_write::read(dep).ok()?;
            if memchr::memmem::find(&bytes, b"embed").is_none() {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let Some(rest) = line.trim_start().strip_prefix('#') else {
                    continue;
                };
                if rest.contains("__has_embed") {
                    return None;
                }
                if let Some(rest) = rest.trim_start().strip_prefix("embed") {
                    let name = rest.trim_start().strip_prefix('"')?.split('"').next()?;
                    let file = dep.parent()?.join(name);
                    embedded.push(file.is_file().then_some(file)?);
                }
            }
        }
        self.deps.extend(embedded);
        Some(self)
    }

    fn held(&self, later: &mut Later) -> bool {
        self.deps.iter().all(|dep| later.held(dep))
            && self.run_in.iter().all(|folder| later.held(folder))
            && self.bases.iter().all(|base| {
                let mut inner = self.inner.iter().map(|inner| base.join(inner));
                (!base.is_dir() && later.held(base) || later.holds_the_same_names(base))
                    && inner.all(|folder| !folder.is_dir() || later.holds_the_same_names(&folder))
                    && self
                        .missing
                        .iter()
                        .all(|missing| later.held(&base.join(missing)))
            })
    }

    fn join(self, other: Self) -> Self {
        let mut all = self;
        all.deps.extend(other.deps);
        all.inner.extend(other.inner);
        all.bases.extend(other.bases);
        all.missing.extend(other.missing);
        all.run_in.extend(other.run_in);
        all
    }
}

fn shortened(paths: BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let mut folders: HashMap<PathBuf, PathBuf> = HashMap::new();
    paths
        .into_iter()
        .map(|path| {
            let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
                return path;
            };
            if !folder.components().any(|part| part == Component::ParentDir) {
                return path;
            }
            folders
                .entry(folder.to_path_buf())
                .or_insert_with(|| {
                    let short = cleaned(folder);
                    let real = |path: &Path| std::fs::canonicalize(path).ok();
                    if real(&short).is_some_and(|real_folder| real(folder) == Some(real_folder)) {
                        short
                    } else {
                        folder.to_path_buf()
                    }
                })
                .join(name)
        })
        .collect()
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Cached {
    blocks: Vec<String>,
    watched: Watched,
    includers: Option<Vec<String>>,
    cpp: Option<Cpp>,
    reach: BTreeMap<String, Reach>,
    refusal: Option<Refusal>,
    tree: Option<String>,
    twin: Option<Twin>,
    incomplete: Option<String>,
    digest: String,
}

fn lint_cached(
    tidy: &Tidy<'_>,
    files: &[PathBuf],
    (results, inputs, mut later): (&ResultCache, &Inputs, Later),
    merged: &Merged,
) -> Result<Vec<Option<FileFailure>>> {
    let root = tidy.root;
    let stamps = Stamps::default();
    let mut blocks = Blocks::of(results);
    let mut misses = Vec::new();
    let mut known = Vec::new();
    for (at, file) in files.iter().enumerate() {
        let rel = crate::engine::relative(root, file);
        let name = if tidy.searching {
            rel.clone()
        } else {
            format!("{rel}:unsearched")
        };
        let place = (name.as_str(), 0);
        let found = match results.lookup(file, place, |cached: &Cached| {
            stamps.digest(&cached.watched) == cached.digest
                && twin(file) == cached.twin
                && tidy.has_the_same_includes(&rel, cached)
        }) {
            Lookup::Hit(cached) if !blocks.add_to(merged, at, &cached.blocks) => {
                results.lookup(file, place, |_: &Cached| false)
            }
            found => found,
        };
        match found {
            Lookup::Hit(cached) => {
                if let Some(refusal) = cached.refusal {
                    tidy.database.refuse(&rel, refusal, false);
                }
                known.push(cached.incomplete.map(|reason| FileFailure {
                    tool: CLANG_TIDY.name,
                    path: rel,
                    reason,
                }));
            }
            Lookup::Miss(pending) => misses.push((
                at,
                rel,
                pending.map(|mut pending| {
                    pending.release_bytes();
                    pending
                }),
            )),
        }
    }
    misses.sort_by_cached_key(|(_, rel, _)| largest_first(&root.join(rel)));
    let quiet = (!misses.is_empty()).then(|| inputs.key.quiet(files));
    let fresh = Mutex::new(Vec::new());
    let blocks = Mutex::new(blocks);
    let failures = bounded(misses, |(at, rel, pending)| {
        let run = tidy.check(&rel)?;
        let failure = run.file_failure(&rel);
        if failure.is_some() && !(run.settled && run.refusal.is_none()) {
            merged.add(at, run.found);
            return Ok(failure);
        }
        if let (Some(pending), Some(watched)) = (pending, run.watched) {
            let cached = Cached {
                digest: String::new(),
                blocks: blocks
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .hold(&run.found),
                watched,
                tree: (run.includers.is_some() || run.cpp.is_some() || !run.reach.is_empty())
                    .then(|| tidy.includers.tree(root).to_owned()),
                includers: run.includers,
                cpp: run.cpp,
                reach: run.reach,
                refusal: run.refusal,
                twin: twin(&root.join(&rel)),
                incomplete: run.failure,
            };
            fresh.lock().unwrap_or_else(PoisonError::into_inner).push((
                root.join(&rel),
                pending,
                cached,
            ));
        }
        merged.add(at, run.found);
        Ok(failure)
    })?;
    if quiet.is_some_and(|mut quiet| quiet.held()) && inputs.are_the_same() {
        let fresh = fresh.into_inner().unwrap_or_else(PoisonError::into_inner);
        let same_tree = fresh.iter().all(|(.., cached)| cached.tree.is_none())
            || Includers::held(root, &mut later);
        blocks
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .keep();
        for (file, pending, mut cached) in fresh {
            if cached.twin == twin(&file)
                && cached.watched.held(&mut later)
                && (cached.tree.is_none() || same_tree)
            {
                cached.digest = stamps.digest(&cached.watched);
                results.store_unchanged(&file, pending, &cached);
            }
        }
    }
    drop(results.save());
    known.extend(failures);
    Ok(known)
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static NOT_FOUND: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new("^'(.+?)' file not found").expect("valid missing include pattern")
});

struct Blocks {
    results: ResultCache,
    known: HashSet<String>,
    held: BTreeMap<String, Kept>,
}

impl Blocks {
    fn of(results: &ResultCache) -> Self {
        Self {
            results: results.fork(0),
            known: HashSet::new(),
            held: BTreeMap::new(),
        }
    }

    fn add_to(&mut self, merged: &Merged, at: usize, names: &[String]) -> bool {
        let mut read = Vec::new();
        for name in names.iter().filter(|name| !self.known.contains(*name)) {
            let Some(block) = self.results.kept_by_name::<Kept>(name) else {
                return false;
            };
            read.push((name, block));
        }
        for (name, block) in read {
            _ = self.known.insert(name.clone());
            merged.add(at, block.into_found());
        }
        true
    }

    fn hold(&mut self, found: &[Found]) -> Vec<String> {
        let mut by_path: BTreeMap<&str, Vec<&Found>> = BTreeMap::new();
        for item in found {
            by_path.entry(&item.path).or_default().push(item);
        }
        by_path
            .into_values()
            .map(|found| {
                let block: Kept = found.into_iter().collect();
                let name = block.name();
                if !self.known.contains(&name) {
                    _ = self.held.entry(name.clone()).or_insert(block);
                }
                name
            })
            .collect()
    }

    fn keep(self) {
        for (name, block) in &self.held {
            self.results.keep_by_name(name, block);
        }
    }
}

#[derive(Default)]
struct Stamps(Mutex<HashMap<PathBuf, Option<u128>>>);

fn stamp(path: &Path) -> Option<u128> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let state = format!("{}:{}", meta.len(), modified.as_nanos());
    Some(XxHash3_128::oneshot(state.as_bytes()))
}

fn folder_stamp(path: &Path) -> Option<u128> {
    let mut states = vec![format!("{:?}", stamp(path)?)];
    let mut names = 0_u128;
    let entries = match rasp_write::list(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotADirectory => return None,
        entries => entries.unwrap_or_default(),
    };
    let links = entries
        .into_iter()
        .inspect(|entry| {
            let name = entry.file_name();
            names = names.wrapping_add(XxHash3_128::oneshot(name.as_encoded_bytes()));
        })
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()))
        .map(|entry| {
            let link = entry.path();
            format!(
                "{}{:?}{:?}",
                link.display(),
                std::fs::read_link(&link).ok(),
                stamp(&link)
            )
        });
    states.extend(links);
    states.push(format!("{names}"));
    states.sort_unstable();
    Some(XxHash3_128::oneshot(states.concat().as_bytes()))
}

impl Stamps {
    fn write(
        &self,
        hasher: &mut XxHash3_128,
        path: &Path,
        read: fn(&Path) -> Option<u128>,
    ) -> bool {
        let known = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .copied();
        let stamp = known.unwrap_or_else(|| {
            let stamp = read(path);
            _ = self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.to_path_buf(), stamp);
            stamp
        });
        hasher.write(&stamp.map_or([0; 16], u128::to_le_bytes));
        stamp.is_some()
    }

    fn digest(&self, watched: &Watched) -> String {
        let Watched {
            deps,
            inner,
            bases,
            missing,
            run_in,
        } = watched;
        let mut hasher = XxHash3_128::new();
        for dep in deps {
            _ = self.write(&mut hasher, dep, stamp);
        }
        let mut starts: BTreeMap<Component<'_>, Vec<&Path>> = BTreeMap::new();
        for folder in inner {
            if let Some(first) = folder.components().next() {
                starts.entry(first).or_default().push(folder);
            }
        }
        for base in bases {
            _ = self.write(&mut hasher, base, folder_stamp);
            for (first, folders) in &starts {
                if self.write(&mut hasher, &base.join(first), folder_stamp) {
                    for folder in folders {
                        _ = self.write(&mut hasher, &base.join(folder), folder_stamp);
                    }
                }
            }
            for name in missing {
                _ = self.write(&mut hasher, &base.join(name), stamp);
            }
        }
        for folder in run_in {
            hasher.write(format!("{:?}", std::fs::canonicalize(folder).ok()).as_bytes());
        }
        format!("{:x}", hasher.finish_128())
    }
}

#[derive(Clone, Copy)]
struct Request<'a> {
    rel: &'a str,
    flags: Flags,
    language: Option<&'static str>,
    config_of: Option<&'a str>,
    headers: bool,
    reach: Option<&'a Reach>,
}

struct Run {
    first: Option<Box<Self>>,
    reach: BTreeMap<String, Reach>,
    found: Vec<Found>,
    shared: Vec<Arc<[Found]>>,
    files: BTreeSet<String>,
    search: Vec<PathBuf>,
    watched: Option<Watched>,
    includers: Option<Vec<String>>,
    cpp: Option<Cpp>,
    refusal: Option<Refusal>,
    error: Option<String>,
    failure: Option<String>,
    partial: bool,
    settled: bool,
    refused: bool,
    ending: Ending,
    cuda: Cuda,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    Reached,
    CutOff,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cuda {
    Found,
    Missing,
}

impl Run {
    const fn failed(reason: String) -> Self {
        Self {
            first: None,
            reach: BTreeMap::new(),
            found: Vec::new(),
            shared: Vec::new(),
            files: BTreeSet::new(),
            search: Vec::new(),
            watched: None,
            includers: None,
            cpp: None,
            refusal: None,
            error: None,
            failure: Some(reason),
            partial: false,
            settled: false,
            refused: false,
            ending: Ending::Reached,
            cuda: Cuda::Found,
        }
    }

    fn file_failure(&self, rel: &str) -> Option<FileFailure> {
        self.failure.clone().map(|reason| FileFailure {
            tool: CLANG_TIDY.name,
            path: rel.to_owned(),
            reason,
        })
    }

    fn errors(&self) -> usize {
        self.found
            .iter()
            .filter(|item| item.rule == COMPILE_ERROR || REGISTER.contains(&item.rule.as_str()))
            .count()
    }

    fn is_part_of(&self, other: &Self) -> bool {
        let errors = |run: &Self| -> BTreeSet<(Text, usize, usize, Text)> {
            let found = run.found.iter().filter(|item| {
                item.rule == COMPILE_ERROR
                    || item.severity == Severity::Error && is_doubtful(&item.rule)
            });
            found
                .map(|item| {
                    let message = item.message.clone();
                    (item.path.clone(), item.line, item.column, message)
                })
                .collect()
        };
        let (own, all) = (errors(self), errors(other));
        own.len() < all.len() && own.is_subset(&all)
    }

    fn drop_errors(&mut self) {
        self.found.retain(|item| {
            item.severity != Severity::Error
                || item.rule != COMPILE_ERROR && !is_doubtful(&item.rule)
        });
        if let Some(first) = &mut self.first {
            first.drop_errors();
        }
    }

    fn reads_an_import_as_a_type_library(&self) -> bool {
        self.found
            .iter()
            .any(|item| item.rule == COMPILE_ERROR && item.message.starts_with(TYPE_LIBRARY))
    }

    fn is_worse(&self, other: &Self, likely: bool) -> bool {
        if self.ending != other.ending {
            return self.ending == Ending::CutOff;
        }
        let (missing, other_missing) = (self.missing().is_some(), other.missing().is_some());
        if missing != other_missing {
            return missing;
        }
        match self.errors().cmp(&other.errors()) {
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => !likely,
            std::cmp::Ordering::Greater => true,
        }
    }

    fn is_c_with_a_broken_library(&self, cpp: &Self) -> bool {
        let in_the_project = |run: &Self| {
            let mut found = run.found.iter();
            found.any(|item| item.rule == COMPILE_ERROR && Path::new(&item.path).is_relative())
        };
        self.errors() > 0
            && self.errors() < cpp.errors()
            && self.missing().is_none()
            && !in_the_project(self)
            && in_the_project(cpp)
            && !self
                .found
                .iter()
                .any(|item| item.message == "unknown type name 'namespace'")
    }

    fn errors_only_in_cpp(&self) -> usize {
        self.found
            .iter()
            .filter(|item| item.severity == Severity::Error && is_an_error_only_in_cpp(&item.rule))
            .count()
    }

    fn compile_error(&self) -> Option<&str> {
        self.error
            .as_deref()
            .filter(|_| self.partial || self.failure.is_none())
    }

    fn doubt(&self) -> Option<String> {
        self.found
            .iter()
            .filter(|_| self.failure.is_none())
            .find(|item| item.severity == Severity::Error && is_doubtful(&item.rule))
            .map(|item| format!("{}:{}: {}", item.path, item.line, item.message))
    }

    fn reads(&self) -> Result<(), &str> {
        let failed = self.failure.as_deref().filter(|_| !self.partial);
        failed.or(self.error.as_deref()).map_or(Ok(()), Err)
    }

    fn stopped(&self) -> Option<String> {
        self.failure
            .clone()
            .filter(|_| !self.partial && self.error.is_none())
    }

    fn left_open(mut self, stopped: Option<&str>) -> Self {
        if let Some(reason) = stopped {
            self.first = self
                .first
                .map(|first| Box::new(first.left_open(Some(reason))));
            self.failure = Some(reason.to_owned());
            self.partial = true;
        }
        self
    }

    fn all_missing(&self) -> impl Iterator<Item = &str> {
        self.found
            .iter()
            .filter(|item| item.rule == COMPILE_ERROR)
            .filter_map(|item| NOT_FOUND.captures(&item.message)?.get(1))
            .map(|name| name.as_str())
    }

    fn missing(&self) -> Option<&str> {
        self.all_missing().next()
    }

    fn only_lacks_headers(&self) -> bool {
        self.missing().is_some()
            && self
                .found
                .iter()
                .filter(|item| item.rule == COMPILE_ERROR || is_doubtful(&item.rule))
                .all(|item| NOT_FOUND.is_match(&item.message))
    }

    fn consulted(&mut self) -> Consulted {
        Consulted {
            watched: self.watched.take(),
            reach: std::mem::take(&mut self.reach),
        }
    }

    fn after(mut self, earlier: Consulted) -> Self {
        self.watched = self
            .watched
            .zip(earlier.watched)
            .map(|(this, other)| this.join(other));
        self.reach.extend(earlier.reach);
        self
    }

    fn or_first(mut self) -> Self {
        let Some(mut first) = self.first.take().filter(|_| self.compile_error().is_some()) else {
            return self;
        };
        first.includers = self.includers.take();
        first.cpp = self.cpp;
        first.after(self.consulted())
    }
}

struct Consulted {
    watched: Option<Watched>,
    reach: BTreeMap<String, Reach>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Limit {
    #[default]
    Kept,
    Lifted,
    LiftedOnceReached,
}

#[derive(Default)]
struct Learned {
    crashed: BTreeSet<String>,
    unknown: BTreeSet<String>,
    limit: Limit,
    no_cuda: bool,
    ends_options: bool,
}

#[derive(Default)]
struct Once {
    running: Mutex<()>,
    whole: OnceLock<Run>,
}

const SOURCES_TRIED: usize = 3;

type Slot = Arc<Once>;

type Wholes = HashMap<(String, Option<PathBuf>, Flags), Slot>;

struct Tidy<'a> {
    root: &'a Path,
    base: Vec<String>,
    database: Database,
    flags: Vec<String>,
    watching: bool,
    adds_flags: bool,
    given: Given,
    searching: bool,
    views: Utf8Views,
    includers: Includers,
    whole: Mutex<Wholes>,
    parts: Mutex<HashSet<Arc<[Found]>>>,
    without_cuda: Mutex<BTreeSet<PathBuf>>,
}

impl Tidy<'_> {
    fn place_of_cuda(&self, request: Request<'_>) -> Option<PathBuf> {
        (request.flags == Flags::Alone && is_cuda(request.rel)).then(|| {
            let file = self.root.join(request.config_of.unwrap_or(request.rel));
            let folder = file.parent().and_then(config_folder);
            folder.unwrap_or(self.root).to_path_buf()
        })
    }

    fn check(&self, rel: &str) -> Result<Run> {
        if rel.contains(['\n', '\r']) {
            return Ok(Run::failed(BREAKS_THE_LINE.to_owned()));
        }
        if self.database.dir().is_none() {
            return self.read_as(rel, Flags::Alone);
        }
        let refusal = if let Some(refusal) = self.database.unreadable() {
            refusal
        } else {
            let mut run = self.read_as(rel, Flags::Listed)?;
            let Some(refusal) = run.refusal.take() else {
                return self.without_its_neighbour(rel, run);
            };
            refusal
        };
        let mut run = self.read_as(rel, Flags::Alone)?;
        if let Some(error) = run.compile_error() {
            run.failure = Some(format!(
                "{DATABASE} {refusal}, and without a command it does not compile ({error})"
            ));
            run.found.clear();
        }
        if let (Refusal::Gone(folder), Some(watched)) = (&refusal, &mut run.watched) {
            _ = watched.run_in.insert(PathBuf::from(folder));
        }
        self.database
            .refuse(rel, refusal.clone(), run.failure.is_some());
        run.refusal = Some(refusal);
        Ok(run)
    }

    fn without_its_neighbour(&self, rel: &str, mut run: Run) -> Result<Run> {
        let included = run
            .includers
            .iter()
            .flatten()
            .any(|source| self.database.lists(self.root, source));
        let error = if unknown_to_clang(rel).is_some() {
            run.error.as_deref()
        } else {
            run.compile_error()
        };
        let of_a_library = run.reads_an_import_as_a_type_library();
        if error.is_none() || included && !of_a_library || self.database.lists(self.root, rel) {
            return Ok(run);
        }
        let mut alone = self.read_as(rel, Flags::Alone)?;
        let only_alone_imports = of_a_library && !alone.reads_an_import_as_a_type_library();
        if alone.reads().is_ok() || only_alone_imports && alone.stopped().is_none() {
            alone.includers = alone.includers.or_else(|| run.includers.take());
            alone.cpp = alone.cpp.or(run.cpp);
            return Ok(alone.after(run.consulted()));
        }
        run.cpp = run.cpp.or(alone.cpp);
        run.includers = run.includers.or_else(|| alone.includers.take());
        let consulted = alone.consulted();
        let stopped = alone
            .failure
            .filter(|_| run.failure.is_none() && (alone.partial || alone.error.is_none()));
        Ok(run.after(consulted).left_open(stopped.as_deref()))
    }

    fn has_the_same_includes(&self, rel: &str, cached: &Cached) -> bool {
        let root = self.root;
        cached
            .tree
            .as_ref()
            .is_none_or(|tree| tree == self.includers.tree(root))
            || (cached
                .includers
                .as_ref()
                .is_none_or(|known| *known == self.includers.of(root, rel))
                && cached
                    .cpp
                    .is_none_or(|known| known == self.includers.cpp(root, rel))
                && cached
                    .reach
                    .iter()
                    .all(|(rel, known)| *known == self.includers.reach(root, rel)))
    }

    fn read_as(&self, rel: &str, flags: Flags) -> Result<Run> {
        let run = self.read_in_its_language(rel, flags)?;
        if !is_header(rel) || run.reads().is_err() || !run.found.iter().any(lacks_definition) {
            return Ok(run);
        }
        self.with_definitions(run, rel, flags)
    }

    fn with_definitions(&self, mut own: Run, rel: &str, flags: Flags) -> Result<Run> {
        let sources = self.includers.of(self.root, rel);
        own.includers = Some(sources.clone());
        let mut failures = 0;
        for source in &sources {
            let whole = self.whole(source, rel, flags)?;
            let Some(whole) = whole.whole.get() else {
                continue;
            };
            own = own.after(Consulted {
                watched: whole.watched.clone(),
                reach: whole.reach.clone(),
            });
            if whole.reads().is_err() {
                failures += 1;
                if failures == SOURCES_TRIED {
                    break;
                }
            } else if whole.files.contains(rel) {
                own.found.retain(|item| {
                    !lacks_definition(item)
                        || whole
                            .shared
                            .iter()
                            .flat_map(|part| part.iter())
                            .any(|other| {
                                (&other.rule, &other.path, other.line)
                                    == (&item.rule, &item.path, item.line)
                            })
                });
                if !own.found.iter().any(lacks_definition) {
                    break;
                }
            }
        }
        Ok(own)
    }

    fn read_in_its_language(&self, rel: &str, flags: Flags) -> Result<Run> {
        let part = unknown_to_clang(rel).is_some();
        let alone = flags == Flags::Alone;
        let path = self.root.join(rel);
        let cpp = (alone && starts_as_cpp(&path)).then(|| self.includers.cpp(self.root, rel));
        let first_as_cpp = cpp.is_some_and(|cpp| cpp != Cpp::WhenClean);
        let request = Request {
            rel,
            flags,
            language: (alone && part)
                .then(|| self.includers.language(self.root, rel))
                .flatten()
                .or_else(|| first_as_cpp.then_some("c++-header")),
            config_of: None,
            headers: false,
            reach: None,
        };
        let mut own = self.reaching(request)?;
        own.cpp = cpp;
        if part && alone {
            own.includers = Some(self.includers.of(self.root, rel));
            own.cpp = Some(self.includers.cpp(self.root, rel));
        }
        if own.refused && alone && !part {
            let others: Vec<Option<&'static str>> = if first_as_cpp {
                vec![None]
            } else {
                other_languages(&path).0.iter().copied().map(Some).collect()
            };
            for language in others {
                let mut run = self.reaching(Request {
                    language,
                    ..request
                })?;
                if run.refused {
                    own = own.after(run.consulted());
                    continue;
                }
                own = run.after(own.consulted());
                own.cpp = cpp;
                return self.read_with_its_error(own, rel, flags);
            }
        }
        let includers = (first_as_cpp && own.errors_only_in_cpp() > 0)
            .then(|| self.includers.of(self.root, rel));
        let is_free_of_cpp = |all: &Vec<String>| {
            all.iter()
                .filter_map(|source| Path::new(source).extension())
                .all(|ext| ext == "c" || ext == "h")
        };
        let may_be_c = includers.as_ref().is_some_and(is_free_of_cpp) && is_all_seen_by_c(&path);
        own.includers = own.includers.or_else(|| includers.clone());
        if own.compile_error().is_none() && !may_be_c || own.refusal.is_some() {
            return match own.doubt().filter(|_| is_header(rel)) {
                Some(error) => self.read_in_a_source(own, rel, flags, &error),
                None => Ok(own),
            }
            .map(Run::or_first);
        }
        let mut stopped = None;
        if first_as_cpp {
            let mut run = self.reaching(Request {
                language: None,
                ..request
            })?;
            stopped = run.stopped();
            let is_better = !run.refused
                && (run.reads().is_ok()
                    || run.compile_error().is_some()
                        && (run.is_part_of(&own)
                            || run.is_c_with_a_broken_library(&own) && is_all_seen_by_c(&path)));
            if is_better {
                std::mem::swap(&mut run, &mut own);
            }
            own = own.after(run.consulted());
            own.cpp = cpp;
            own.includers = includers;
            if own.reads().is_ok() {
                return Ok(own.left_open(stopped.as_deref()));
            }
        } else if alone && !part {
            let (mut languages, likely) = other_languages(&path);
            if !languages.is_empty() {
                let cpp = self.includers.cpp(self.root, rel);
                own.cpp = Some(cpp);
                if matches!(cpp, Cpp::Never | Cpp::WhenLikely) && !likely {
                    languages = &[];
                }
            }
            let cpp = own.cpp;
            for language in languages {
                let mut run = self.reaching(Request {
                    language: Some(language),
                    ..request
                })?;
                let clean = run.reads().is_ok();
                let new_errors = run.errors_only_in_cpp();
                if clean
                    && (new_errors == 0 || new_errors < own.errors() || !is_all_seen_by_c(&path))
                {
                    run.cpp = cpp;
                    return Ok(run.after(own.consulted()));
                }
                if !clean
                    && !run.refused
                    && run.compile_error().is_some()
                    && (!matches!(cpp, Some(Cpp::Never | Cpp::WhenClean))
                        || *language == "objective-c-header")
                    && !run.is_worse(&own, likely)
                {
                    own = run.after(own.consulted());
                    own.cpp = cpp;
                } else {
                    stopped = stopped.or_else(|| run.stopped());
                    let consulted = run.consulted();
                    own = own.after(consulted);
                }
            }
        }
        let own = own.left_open(stopped.as_deref());
        self.read_with_its_error(own, rel, flags)
    }

    fn objective(&self, request: Request<'_>) -> Option<&'static str> {
        if request.flags == Flags::Listed || !is_header(request.rel) {
            return None;
        }
        let names_cpp = |flag: &String| {
            let language = flag.strip_prefix("-x").unwrap_or(flag);
            matches!(language, "c++" | "c++-header")
        };
        let is_cpp = match request.language {
            Some("c-header") => false,
            Some("c++-header") => true,
            Some(_) => return None,
            None => {
                Path::new(request.rel)
                    .extension()
                    .is_some_and(|ext| ext != "h")
                    || self.flags.iter().any(names_cpp)
            }
        };
        Some(if is_cpp {
            "objective-c++-header"
        } else {
            "objective-c-header"
        })
    }

    fn reaching(&self, request: Request<'_>) -> Result<Run> {
        let mut own = self.searched(request)?;
        if !own.reads_an_import_as_a_type_library() {
            return Ok(own);
        }
        let Some(language) = self.objective(request) else {
            return Ok(own);
        };
        let mut run = self.searched(Request {
            language: Some(language),
            ..request
        })?;
        if run.refused || run.stopped().is_some() {
            return Ok(own.after(run.consulted()));
        }
        Ok(run.after(own.consulted()))
    }

    fn searched(&self, request: Request<'_>) -> Result<Run> {
        let mut own = self.run(request)?;
        if request.flags == Flags::Listed || !self.searching {
            return Ok(own);
        }
        if own.missing().is_none() {
            return Ok(own);
        }
        let reach = self.includers.reach(self.root, request.rel);
        drop(own.reach.insert(request.rel.to_owned(), reach.clone()));
        let mut reach = reach;
        reach
            .names
            .retain(|name| !own.search.iter().any(|folder| folder.join(name).is_file()));
        if !own.all_missing().any(|name| reach.names.contains(name)) {
            return Ok(own);
        }
        let run = self.run(Request {
            reach: Some(&reach),
            ..request
        })?;
        let mut run = run.after(own.consulted());
        if run.compile_error().is_some() && !run.only_lacks_headers() {
            run.first = Some(Box::new(Run {
                watched: run.watched.clone(),
                reach: run.reach.clone(),
                ..own
            }));
        }
        Ok(run)
    }

    fn read_with_its_error(&self, own: Run, rel: &str, flags: Flags) -> Result<Run> {
        match own.compile_error().map(str::to_owned) {
            Some(error) => self.read_in_a_source(own, rel, flags, &error),
            None => Ok(own),
        }
        .map(Run::or_first)
    }

    fn read_in_a_source(&self, mut own: Run, rel: &str, flags: Flags, error: &str) -> Result<Run> {
        let part = unknown_to_clang(rel).is_some();
        let missing = flags == Flags::Alone && error.contains("file not found");
        let sources = if missing {
            Vec::new()
        } else {
            self.includers.of(self.root, rel)
        };
        if !missing {
            own.includers = Some(sources.clone());
        }
        let mut tried = None;
        let mut stopped = None;
        let mut failures = 0;
        for source in &sources {
            let whole = self.whole(source, rel, flags)?;
            let Some(whole) = whole.whole.get() else {
                continue;
            };
            own = own.after(Consulted {
                watched: whole.watched.clone(),
                reach: whole.reach.clone(),
            });
            match whole.reads() {
                Ok(()) if whole.files.contains(rel) => {
                    let fragments = self.includers.fragments(self.root, rel);
                    let found = whole
                        .shared
                        .iter()
                        .flat_map(|part| part.iter())
                        .filter(|item| item.path == rel || fragments.contains(item.path.as_str()))
                        .cloned()
                        .collect();
                    return Ok(Run {
                        found,
                        failure: own
                            .failure
                            .filter(|reason| reason.contains(UNREAD))
                            .or_else(|| whole.failure.clone()),
                        partial: whole.partial,
                        error: None,
                        first: None,
                        ..own
                    });
                }
                Ok(()) => {
                    _ = tried.get_or_insert_with(|| (source, "it is left out there".to_owned()));
                }
                Err(reason) => {
                    stopped = stopped.or_else(|| whole.stopped());
                    if failures == 0 {
                        tried = Some((source, reason.to_owned()));
                    }
                    failures += 1;
                    if failures == SOURCES_TRIED {
                        break;
                    }
                }
            }
        }
        if own.cuda == Cuda::Missing {
            own.drop_errors();
            own.failure = Some(WITHOUT_CUDA.to_owned());
            own.error = None;
            own.first = None;
            return Ok(own);
        }
        if !part {
            if stopped.is_some() {
                own.drop_errors();
            }
            return Ok(own.left_open(stopped.as_deref()));
        }
        own.settled = flags == Flags::Alone && stopped.is_none();
        own.found.clear();
        own.failure = Some(match tried {
            Some((source, reason)) => {
                format!("it does not compile on its own ({error}) or in {source} ({reason})")
            }
            None if missing => format!("{NOT_ALONE} ({error})"),
            None => format!("{NOT_ALONE}, and no source file here does ({error})"),
        });
        Ok(own)
    }

    fn shared(&self, found: &[Found]) -> Vec<Arc<[Found]>> {
        let mut parts = self.parts.lock().unwrap_or_else(PoisonError::into_inner);
        found
            .chunk_by(|one, next| one.path == next.path)
            .map(|part| {
                parts.get(part).cloned().unwrap_or_else(|| {
                    let part: Arc<[Found]> = part.into();
                    _ = parts.insert(Arc::clone(&part));
                    part
                })
            })
            .collect()
    }

    fn whole(&self, source: &str, part: &str, flags: Flags) -> Result<Slot> {
        let folder = |rel: &str| {
            let path = self.root.join(rel);
            path.parent().and_then(config_folder).map(Path::to_path_buf)
        };
        let config = folder(part);
        let other = config != folder(source);
        let slot = Arc::clone(
            self.whole
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry((source.to_owned(), config, flags))
                .or_default(),
        );
        let running = slot.running.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.whole.get().is_none() {
            let mut run = self.reaching(Request {
                rel: source,
                flags,
                language: None,
                config_of: other.then_some(part),
                headers: true,
                reach: None,
            })?;
            run.first = None;
            run.shared = self.shared(&std::mem::take(&mut run.found));
            drop(slot.whole.set(run));
        }
        drop(running);
        Ok(slot)
    }

    fn config_of(&self, rel: &str) -> Result<tempfile::NamedTempFile> {
        let file = crate::crash::file()?;
        let folder = self.root.join(rel).parent().map(Path::to_path_buf);
        let Some(folder) = folder.as_deref().and_then(config_folder) else {
            std::fs::write(file.path(), format!("Checks: '{DEFAULT_CHECKS}'\n"))?;
            return Ok(file);
        };
        let mut args = vec!["--dump-config".to_owned()];
        args.extend(config_without_removed_key(folder).map(|config| format!("--config={config}")));
        args.extend([super::argument(rel), "--".to_owned()]);
        let limits = crate::child::Limits::per_file(1);
        let output = run_tool(&CLANG_TIDY, &args, None, Some(self.root), limits)?;
        std::fs::write(file.path(), &output.stdout)?;
        Ok(file)
    }

    fn args(
        &self,
        request: Request<'_>,
        config: Option<&Path>,
        found: Option<&Path>,
        learned: &Learned,
    ) -> Vec<String> {
        let rel = request.rel;
        let mut args = self.base.clone();
        let folder = self.root.join(rel).parent().map(Path::to_path_buf);
        if let Some(config) = config {
            args.push(format!("--config-file={}", config.display()));
        } else if let Some(config) = folder.as_deref().and_then(config_without_removed_key) {
            args.push(format!("--config={config}"));
        }
        let set = args
            .iter()
            .position(|arg| arg.starts_with("--checks="))
            .map(|at| args.remove(at));
        let configured = config.is_some() || folder.as_deref().and_then(config_folder).is_some();
        let chosen = configured || set.is_some();
        let checks = set.or_else(|| (!configured).then(|| format!("--checks={DEFAULT_CHECKS}")));
        let checks: Vec<String> = checks
            .into_iter()
            .chain(learned.crashed.iter().map(|check| format!("-{check}")))
            .chain((chosen && is_header(rel)).then(|| ALIASES_OF_A_HEADER.to_owned()))
            .collect();
        if !checks.is_empty() {
            let checks = checks.join(",");
            args.push(if checks.starts_with("--checks=") {
                checks
            } else {
                format!("--checks={checks}")
            });
        }
        if learned.no_cuda {
            args.extend(NO_CUDA.map(str::to_owned));
        }
        if let Some(overlay) = self.views.overlay() {
            args.push(format!("--vfsoverlay={}", overlay.display()));
        }
        args.extend(
            learned
                .unknown
                .iter()
                .map(|flag| format!("--removed-arg={flag}")),
        );
        if learned.limit != Limit::Kept {
            args.push("--extra-arg=-ferror-limit=0".to_owned());
        }
        if request.headers {
            args.extend(["--header-filter=.*", "--exclude-header-filter="].map(str::to_owned));
        }
        if request.headers || self.watching {
            args.extend(INCLUDES.map(str::to_owned));
        }
        if self.watching && self.given.includes_headers() {
            let listing = ["-header-include-file", "-"];
            args.extend(
                listing
                    .iter()
                    .flat_map(|arg| ["-Xclang", arg])
                    .map(|arg| format!("--extra-arg={arg}")),
            );
        }
        if is_header(rel) {
            args.extend(MACROS_OF_A_HEADER.map(str::to_owned));
        }
        args.push(DRIVER.to_owned());
        let listed = self
            .database
            .dir()
            .filter(|_| request.flags == Flags::Listed);
        if let Some(dir) = listed {
            if let Some(language) = unknown_to_clang(rel) {
                args.push(format!("--extra-arg-before=-x{language}"));
                args.extend(OUTSIDE_HEADER.map(|flag| format!("--extra-arg={flag}")));
            }
            if self.adds_flags && !learned.ends_options {
                args.push(format!("{REMOVED_ARG}={END_OF_OPTIONS}"));
            }
            args.extend(["-p".to_owned(), dir.to_string_lossy().into_owned()]);
            args.push(super::argument(rel));
            return args;
        }
        args.extend([super::argument(rel), "--".to_owned()]);
        if let Some(sdk) = sysroot() {
            args.extend(["-isysroot".to_owned(), sdk.to_owned()]);
        }
        args.extend(self.flags.iter().cloned());
        args.extend(found.map(|file| format!("--config={}", file.display())));
        if let Some(language) = request.language {
            args.extend(["-x".to_owned(), language.to_owned()]);
        }
        if is_header(rel) {
            args.extend(OUTSIDE_HEADER.map(str::to_owned));
        }
        args
    }

    fn run(&self, request: Request<'_>) -> Result<Run> {
        let config = request
            .config_of
            .map(|part| self.config_of(part))
            .transpose()?;
        let config = config.as_ref().map(tempfile::NamedTempFile::path);
        let found = request.reach.map(found_folders).transpose()?;
        let found = found.as_ref().map(tempfile::NamedTempFile::path);
        let mut unread = BTreeSet::new();
        let place = self.place_of_cuda(request);
        let without_cuda = || {
            self.without_cuda
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let mut learned = Learned {
            no_cuda: place
                .as_ref()
                .is_some_and(|place| without_cuda().contains(place)),
            ..Learned::default()
        };
        loop {
            let clock = [(CLOCK, Path::new("0"))];
            let is_set = std::env::var_os(CLOCK).is_some();
            let output = match run_tool_with(
                &CLANG_TIDY,
                &self.args(request, config, found, &learned),
                if is_set { &[] } else { &clock },
                None,
                Some(self.root),
                crate::child::Limits::per_file(1),
            ) {
                Ok(output) => output,
                Err(error) => {
                    let stopped = error.downcast::<Stopped>()?;
                    return Ok(Run::failed(stopped.to_string()));
                }
            };
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if request.flags == Flags::Listed
                && let Some(refusal) = Refusal::read(&stderr)
            {
                return Ok(Run {
                    refusal: Some(refusal),
                    ..Run::failed(format!("{DATABASE} does not fit it"))
                });
            }
            if !learned.no_cuda
                && [&stdout, &stderr]
                    .iter()
                    .any(|text| text.contains(CUDA_MISSING))
            {
                learned.no_cuda = true;
                without_cuda().extend(place.clone());
                continue;
            }
            if request.flags == Flags::Listed
                && self.adds_flags
                && !learned.ends_options
                && ([&stdout, &stderr]
                    .iter()
                    .any(|text| text.contains(NO_INPUT))
                    || lacks_removed_arg(&stderr))
            {
                learned.ends_options = true;
                continue;
            }
            let folders = Folders::read(self.root, &stderr);
            let mut again = false;
            for path in [&stdout, &stderr]
                .into_iter()
                .flat_map(|text| utf16_sources(&folders, text))
            {
                if unread.insert(path.clone()) {
                    again |= self.views.add(&path)?;
                }
            }
            for flag in [&stdout, &stderr]
                .into_iter()
                .flat_map(|text| unknown_flags(text))
                .filter(|flag| !self.given.passes(flag, &stderr))
            {
                again |= learned.unknown.insert(flag);
            }
            if !self.given.passes_folders() {
                for flag in folders.renamed(self.given.renames_folders()) {
                    again |= learned.unknown.insert(flag);
                }
            }
            if again {
                continue;
            }
            if let Some(check) = crashed_in(&output)
                && learned.crashed.insert(check)
            {
                continue;
            }
            let mut run = self.read(request, &output, &folders, &learned);
            if learned.limit == Limit::Kept {
                learned.limit = match run.failure.as_deref() {
                    None if run.ending == Ending::CutOff => Limit::LiftedOnceReached,
                    Some(reason) if reason.contains(TOO_MANY_ERRORS) => Limit::Lifted,
                    _ => Limit::Kept,
                };
                if learned.limit != Limit::Kept {
                    continue;
                }
            }
            run.refused = [&stdout, &stderr]
                .into_iter()
                .flat_map(|text| unknown_flags(text))
                .any(|flag| flag.starts_with("-std=") && !self.given.passes(&flag, &stderr));
            if run.failure.is_none() && !learned.crashed.is_empty() {
                run.partial = true;
                run.failure = Some(left_out(&learned.crashed));
            }
            return Ok(run);
        }
    }

    fn read(
        &self,
        request: Request<'_>,
        output: &std::process::Output,
        folders: &Folders,
        learned: &Learned,
    ) -> Run {
        let stdout = printed(self.root, &output.stdout);
        let stderr = printed(self.root, &output.stderr);
        let mut found: Vec<Found> = stdout
            .lines()
            .filter_map(|line| finding(self.root, folders, line))
            .collect();
        let unread = unread_config(self.root, &stderr);
        if unread.is_some() {
            found.clear();
        }
        let unplaced = || {
            stdout
                .lines()
                .chain(stderr.lines())
                .filter(|line| !unknown_flags(line).any(|flag| self.given.passes(&flag, &stderr)))
                .filter_map(|line| line.strip_prefix("error: "))
                .find_map(|error| match error.rsplit_once(" [clang-diagnostic-") {
                    Some((text, tag)) => tag.starts_with("error").then(|| text.to_owned()),
                    None => Some(error.to_owned()),
                })
        };
        let only_warned = || {
            stdout
                .lines()
                .any(|line| line.starts_with("error: ") && line.contains(" [clang-diagnostic-"))
        };
        let crashed = || {
            stderr
                .contains(STACK_DUMP)
                .then(|| "clang-tidy crashed on it".to_owned())
        };
        let placed = found
            .iter()
            .find(|item| {
                item.rule == COMPILE_ERROR || (request.reach.is_some() && is_doubtful(&item.rule))
            })
            .map(|item| format!("{}:{}: {}", item.path, item.line, item.message));
        let failed = !output.status.success();
        let failure = if unread.is_some() {
            unread
        } else if failed && found.is_empty() {
            unplaced()
                .or_else(crashed)
                .or_else(|| (!only_warned()).then(|| super::reason(output)))
        } else if failed && placed.is_none() {
            unplaced().or_else(crashed)
        } else if !failed && !is_a_report(&stdout) {
            Some("clang-tidy printed something that is no report".to_owned())
        } else {
            None
        };
        if request.reach.is_some() {
            found.retain(|item| item.rule == COMPILE_ERROR || Path::new(&item.path).is_relative());
        }
        let files = if request.headers {
            included(self.root, folders, &stderr, request.reach)
        } else {
            BTreeSet::new()
        };
        Run {
            first: None,
            reach: BTreeMap::new(),
            watched: (self.watching && !learned.no_cuda && !is_cuda(request.rel))
                .then(|| {
                    let main = self.root.join(request.rel);
                    Watched::read(
                        &stderr,
                        main,
                        folders,
                        &found,
                        self.given.includes_headers(),
                    )?
                    .with_embedded(self.root)
                })
                .flatten(),
            files,
            search: searched(&stderr)
                .map(|entry| self.root.join(entry))
                .collect(),
            includers: None,
            cpp: None,
            refusal: None,
            error: placed.or_else(unplaced),
            partial: failure.is_some() && !found.is_empty(),
            settled: false,
            refused: false,
            ending: if learned.limit == Limit::LiftedOnceReached || stdout.contains(TOO_MANY_ERRORS)
            {
                Ending::CutOff
            } else {
                Ending::Reached
            },
            cuda: if learned.no_cuda {
                Cuda::Missing
            } else {
                Cuda::Found
            },
            failure,
            found,
            shared: Vec::new(),
        }
    }
}

const UNREAD: &str = "could not be read: ";

const TOO_MANY_ERRORS: &str = "too many errors emitted";

fn is_a_report(stdout: &str) -> bool {
    let is_finding = |line: &str| {
        line.ends_with(']') && (line.contains("warning: ") || line.contains("error: "))
    };
    stdout.trim().is_empty() || stdout.lines().any(is_finding)
}

fn lacks_removed_arg(stderr: &str) -> bool {
    stderr
        .lines()
        .any(|line| line.contains("Unknown command line argument") && line.contains(REMOVED_ARG))
}

fn unread_config(root: &Path, stderr: &str) -> Option<String> {
    let line = stderr.lines().find_map(|line| {
        line.strip_prefix("Error parsing ")
            .or_else(|| line.strip_prefix("Can't read "))
    })?;
    let (config, _) = line.rsplit_once(": ")?;
    let path = Path::new(config);
    let detail = stderr
        .lines()
        .filter_map(|line| line.strip_prefix(config))
        .find_map(|rest| rest.split_once("error: "))
        .map_or("it is not a valid configuration", |(_, message)| {
            message.trim()
        });
    let shown = crate::engine::relative(root, path);
    (path.file_name()?.to_string_lossy().ends_with("clang-tidy"))
        .then(|| format!("{shown} {UNREAD}{detail}"))
}

const STACK_DUMP: &str = "Stack dump:";

fn crashed_in(output: &std::process::Output) -> Option<String> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let (_, dump) = stderr
        .split_once(STACK_DUMP)
        .filter(|_| !output.status.success())?;
    let (_, matcher) = dump.split_once("ASTMatcher: ")?;
    let (check, _) = matcher.split_once('\'')?.1.split_once('\'')?;
    Some(check.to_owned())
}

fn left_out(crashed: &BTreeSet<String>) -> String {
    let checks: Vec<&str> = crashed.iter().map(String::as_str).collect();
    format!(
        "clang-tidy crashes on it in {}, so only the other checks ran",
        checks.join(", ")
    )
}

const WITHOUT_CUDA: &str = "CUDA is not installed";

const CUDA_MISSING: &str = "cannot find CUDA installation";

const NO_CUDA: [&str; 2] = ["--extra-arg=-nocudainc", "--extra-arg=-nocudalib"];

fn is_cuda(rel: &str) -> bool {
    rel.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "cu" | "cuh"))
}

const OUTSIDE_HEADER: [&str; 2] = [
    "-Wno-pragma-once-outside-header",
    "-Wno-pragma-system-header-outside-header",
];

const TYPE_LIBRARY: &str = "#import of type library";

const REGISTER: [&str; 2] = [
    "clang-tidy/clang-diagnostic-register",
    "clang-tidy/clang-diagnostic-deprecated-register",
];

fn lacks_definition(found: &Found) -> bool {
    matches!(
        &*found.rule,
        "clang-tidy/clang-diagnostic-undefined-internal"
            | "clang-tidy/clang-diagnostic-undefined-inline"
    )
}

fn is_doubtful(rule: &str) -> bool {
    matches!(
        rule.strip_prefix("clang-tidy/clang-diagnostic-"),
        Some(
            "implicit-function-declaration"
                | "implicit-int"
                | "int-conversion"
                | "incompatible-pointer-types"
                | "incompatible-function-pointer-types"
                | "return-mismatch"
        )
    )
}

fn is_an_error_only_in_cpp(rule: &str) -> bool {
    matches!(
        rule.strip_prefix("clang-tidy/clang-diagnostic-"),
        Some("address-of-temporary" | "c++11-narrowing" | "reserved-user-defined-literal")
    )
}

fn searched(stderr: &str) -> impl Iterator<Item = &str> {
    stderr
        .lines()
        .skip_while(|line| !line.starts_with("#include "))
        .take_while(|line| *line != "End of search list.")
        .filter_map(|line| line.strip_prefix(' '))
}

fn found_folders(reach: &Reach) -> Result<tempfile::NamedTempFile> {
    let quoted = |flag: &str| {
        let flag = flag.replace('\\', r"\\").replace('"', "\\\"");
        format!("\"{flag}\"\n")
    };
    let folders = reach.folders.iter().flat_map(|folder| {
        let sign = if folder.starts_with(['@', '$']) {
            "./"
        } else {
            ""
        };
        [quoted("-idirafter"), quoted(&format!("{sign}{folder}"))]
    });
    let names = reach
        .names
        .iter()
        .map(|name| quoted(&format!("--no-system-header-prefix={name}")));
    let file = crate::crash::file()?;
    std::fs::write(file.path(), folders.chain(names).collect::<String>())?;
    Ok(file)
}

fn included(
    root: &Path,
    folders: &Folders,
    stderr: &str,
    reach: Option<&Reach>,
) -> BTreeSet<String> {
    let mut hidden: Vec<PathBuf> = system_folders(stderr)
        .map(|folder| folders.find(&folder))
        .collect();
    for shown in reach.iter().flat_map(|reach| &reach.folders) {
        let shown = cleaned(&root.join(shown));
        hidden.retain(|folder| *folder != shown);
    }
    let is_shown = |header: &PathBuf| {
        header.starts_with(root)
            && !hidden.iter().any(|folder| header.starts_with(folder))
            && !is_a_system_header(header)
    };
    stderr
        .lines()
        .filter_map(header)
        .map(|header| folders.find(&header))
        .filter(is_shown)
        .map(|header| crate::engine::relative(root, &header))
        .collect()
}

fn header(line: &str) -> Option<String> {
    let escaped = line
        .strip_prefix('.')?
        .trim_start_matches('.')
        .strip_prefix(' ')?;
    Some(unescaped(escaped))
}

fn printed<'a>(root: &Path, text: &'a [u8]) -> Cow<'a, str> {
    let root = root.as_os_str().as_encoded_bytes();
    if !root.contains(&b'\n') {
        return String::from_utf8_lossy(text);
    }
    let folder = [root, b"/"].concat();
    let mut plain = Vec::with_capacity(text.len());
    let mut from = 0;
    for at in memchr::memmem::find_iter(text, &folder) {
        plain.extend_from_slice(text.get(from..at).unwrap_or_default());
        from = at + folder.len();
    }
    plain.extend_from_slice(text.get(from..).unwrap_or_default());
    Cow::Owned(String::from_utf8_lossy(&plain).into_owned())
}

fn finding(root: &Path, folders: &Folders, line: &str) -> Option<Found> {
    let caps = DIAGNOSTIC.captures(line)?;
    let text = |i: usize| caps.get(i).map_or("", |m| m.as_str());
    let number = |i: usize| text(i).parse().unwrap_or(1);
    let (line, column) = (number(2), number(3));
    Some(Found {
        rule: format!("clang-tidy/{}", text(6)).into(),
        severity: if text(4) == "error" {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: crate::engine::relative(root, &folders.find(text(1))).into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: text(5).into(),
        has_fix: false,
        fixes: Vec::new(),
    })
}

fn largest_first(file: &Path) -> std::cmp::Reverse<u64> {
    std::cmp::Reverse(std::fs::metadata(file).map_or(0, |meta| meta.len()))
}

fn bounded<T: Send, R: Send>(
    items: Vec<T>,
    work: impl Fn(T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    run_bounded(items, cores, work)
        .into_iter()
        .map(|result| result.map_err(|_| anyhow::anyhow!("clang-tidy panicked"))?)
        .collect()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
    path: Text,
    line: usize,
    column: usize,
    rule: Text,
    message: Text,
}

#[derive(Default)]
struct Merged(Mutex<BTreeMap<Spot, (usize, Severity)>>);

impl Merged {
    fn add(&self, at: usize, found: Vec<Found>) {
        let mut spots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for item in found {
            let spot = Spot {
                path: item.path,
                line: item.line,
                column: item.column,
                rule: item.rule,
                message: item.message,
            };
            let first = spots.entry(spot).or_insert((at, item.severity));
            if at < first.0 {
                *first = (at, item.severity);
            }
        }
        drop(spots);
    }

    fn into_found(self) -> Vec<Found> {
        self.0
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .into_iter()
            .map(|(spot, (_, severity))| Found {
                rule: spot.rule,
                severity,
                path: spot.path,
                line: spot.line,
                column: spot.column,
                end_line: spot.line,
                end_column: spot.column,
                message: spot.message,
                has_fix: false,
                fixes: Vec::new(),
            })
            .collect()
    }
}

pub(crate) fn is_include_fragment(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "inl" | "ipp"))
}

pub(crate) fn is_c_family(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext,
            "c" | "h"
                | "cc"
                | "cpp"
                | "cxx"
                | "c++"
                | "hh"
                | "hpp"
                | "hxx"
                | "h++"
                | "ipp"
                | "inl"
                | "mm"
                | "cu"
                | "cuh"
        )
    })
}

const LARGE_TEXT: usize = 512 * 1024;
const LARGE_TOGETHER: usize = 4 * 1024 * 1024;

struct Room {
    held: Mutex<usize>,
    freed: Condvar,
}

struct Place<'a> {
    room: &'a Room,
    bytes: usize,
}

impl Room {
    const fn new() -> Self {
        Self {
            held: Mutex::new(0),
            freed: Condvar::new(),
        }
    }

    fn enter(&self, bytes: usize) -> Option<Place<'_>> {
        if bytes <= LARGE_TEXT {
            return None;
        }
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let is_full = |held: &mut usize| *held > 0 && *held + bytes > LARGE_TOGETHER;
        let mut held = self
            .freed
            .wait_while(held, is_full)
            .unwrap_or_else(PoisonError::into_inner);
        *held += bytes;
        drop(held);
        Some(Place { room: self, bytes })
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let held = self.room.held.lock();
        *held.unwrap_or_else(PoisonError::into_inner) -= self.bytes;
        self.room.freed.notify_all();
    }
}

static ROOM: Room = Room::new();

pub(crate) fn format(path: &Path, text: &str) -> Result<Formatted> {
    let _place = ROOM.enter(text.len());
    let limits = crate::child::Limits::per_file(1);
    let formatted = rasp_cfamily::safe::format_and_tell(
        path,
        text,
        rasp_cfamily::budget::Limits {
            time: limits.time,
            memory: limits.memory,
            stack: None,
        },
    );
    match formatted {
        Ok(formatted) => Ok(Formatted {
            text: match formatted.outcome {
                Outcome::Formatted(output) => output,
                Outcome::Ignored => text.to_owned(),
            },
            settled: formatted.comes_back,
            passes: 1,
        }),
        Err(Failure::Spent(spent)) => {
            const NAME: &str = "the C formatter";
            Err(Stopped::new(NAME, spent)
                .map_or_else(|| anyhow::anyhow!("{NAME} {spent}"), Into::into))
        }
        Err(Failure::Refused(reason)) => bail!("{reason}"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};

    use super::{
        Found, LARGE_TEXT, LARGE_TOGETHER, Merged, Room, Severity, Stamps, Watched, is_c_family,
        is_include_fragment, shortened,
    };

    #[test]
    fn large_files_are_formatted_with_little_beside_them() {
        let room = Room::new();
        let most = Mutex::new((0, 0));
        let sizes = [LARGE_TOGETHER * 2, LARGE_TEXT * 4, LARGE_TEXT * 3];
        std::thread::scope(|scope| {
            for bytes in sizes.into_iter().cycle().take(24) {
                let (room, most) = (&room, &most);
                drop(scope.spawn(move || {
                    let place = room.enter(bytes);
                    assert!(place.is_some());
                    let held = *room.held.lock().unwrap();
                    assert!(held == bytes || held <= LARGE_TOGETHER, "{held}");
                    let mut most = most.lock().unwrap();
                    *most = (most.0.max(held), most.1 + 1);
                }));
            }
        });
        assert_eq!(*most.lock().unwrap(), (LARGE_TOGETHER * 2, 24));
        assert_eq!(*room.held.lock().unwrap(), 0);

        let _huge = room.enter(LARGE_TOGETHER * 2);
        assert!(room.enter(LARGE_TEXT).is_none());
    }

    fn include_folders(
        folders: usize,
        headers: usize,
    ) -> (tempfile::TempDir, Vec<PathBuf>, Watched) {
        let dir = tempfile::tempdir().unwrap();
        let bases: Vec<PathBuf> = (0..folders)
            .map(|at| dir.path().join(format!("Include {at}")))
            .collect();
        for base in &bases {
            std::fs::create_dir_all(base.join("sub")).unwrap();
        }
        let deps: BTreeSet<PathBuf> = (0..headers)
            .map(|at| bases[at % folders].join(format!("sub/Header{at}.h")))
            .collect();
        for dep in &deps {
            std::fs::write(dep, "").unwrap();
        }
        let watched = Watched {
            deps,
            inner: BTreeSet::from([PathBuf::from("sub")]),
            bases: bases.iter().cloned().collect(),
            ..Watched::default()
        };
        (dir, bases, watched)
    }

    fn digest(watched: &Watched) -> String {
        Stamps::default().digest(watched)
    }

    fn places_held(stamps: Stamps) -> usize {
        let held = stamps.0.into_inner();
        held.unwrap_or_else(PoisonError::into_inner).len()
    }

    #[test]
    fn headers_that_are_not_in_a_folder_take_no_memory() {
        let (_dir, _, mut watched) = include_folders(40, 400);
        watched.missing = BTreeSet::from(["gone.h".to_owned()]);
        let stamps = Stamps::default();
        drop(stamps.digest(&watched));
        assert_eq!(places_held(stamps), 400 + 3 * 40);
    }

    #[test]
    fn a_folder_under_many_names_is_held_once() {
        let (_dir, bases, mut watched) = include_folders(4, 8);
        let mut spelled = bases.clone();
        for _ in 0..3 {
            spelled = spelled
                .iter()
                .flat_map(|base| (0..4).map(move |at| base.join(format!("../Include {at}"))))
                .collect();
        }
        let named = spelled.iter().map(|base| base.join("sub/Header1.h"));
        watched.deps = shortened(named.collect());
        watched.bases = shortened(spelled.into_iter().collect());
        assert_eq!((watched.deps.len(), watched.bases.len()), (4, 4));
        let before = digest(&watched);
        assert_eq!(digest(&watched), before);
        std::fs::remove_file(bases[1].join("sub/Header1.h")).unwrap();
        assert_ne!(digest(&watched), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_entered_is_not_the_build_folder() {
        use std::os::unix::fs::PermissionsExt as _;

        use super::{CppLint, DATABASE, compile_commands};

        let dir = tempfile::tempdir().unwrap();
        let [closed, build] = ["a", "b"].map(|name| dir.path().join(name));
        for folder in [&closed, &build] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(build.join(DATABASE), "[]").unwrap();
        let mode = std::fs::Permissions::from_mode;
        std::fs::set_permissions(&closed, mode(0o000)).unwrap();
        let found = compile_commands(dir.path(), &CppLint::default());
        std::fs::set_permissions(&closed, mode(0o755)).unwrap();
        assert_eq!(found.unwrap(), Some(build));
    }

    #[test]
    fn a_header_map_that_changes_changes_the_digest() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join("project.hmap");
        let watched = Watched {
            bases: BTreeSet::from([map.clone()]),
            ..Watched::default()
        };
        let absent = digest(&watched);
        std::fs::write(&map, "a").unwrap();
        let first = digest(&watched);
        assert_ne!(first, absent);
        std::fs::write(&map, "ab").unwrap();
        assert_ne!(digest(&watched), first);
    }

    #[test]
    fn a_header_that_could_be_included_changes_the_digest() {
        let (dir, _, mut watched) = include_folders(3, 5);
        watched.missing = ["sub/gone.h", "sub/\u{dc}nder.h"]
            .map(ToOwned::to_owned)
            .into();
        let mut before = digest(&watched);
        for new in [
            "Include 0/sub/Header1.h",
            "Include 1/sub/gone.h",
            "Include 2/sub/\u{dc}nder.h",
        ] {
            std::fs::write(dir.path().join(new), "int x;").unwrap();
            let after = digest(&watched);
            assert_ne!(after, before, "{new}");
            before = after;
        }
    }

    #[cfg(unix)]
    fn link(from: &std::path::Path, to: &std::path::Path) {
        std::os::unix::fs::symlink(from, to).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_makes_another_known_header_win_changes_the_digest() {
        let (_dir, bases, mut watched) = include_folders(3, 0);
        let folder = |at: usize| bases[at].join("sub/deep");
        for at in [1, 2] {
            std::fs::create_dir_all(folder(at)).unwrap();
            std::fs::write(folder(at).join("near.h"), "").unwrap();
        }
        watched.deps = BTreeSet::from([folder(1).join("near.h")]);
        watched.inner = BTreeSet::from([PathBuf::from("sub/deep")]);
        let absent = digest(&watched);
        link(&folder(2), &folder(0));
        let to_third = digest(&watched);
        std::fs::remove_file(folder(0)).unwrap();
        link(&folder(1), &folder(0));
        let to_second = digest(&watched);
        assert_ne!(to_third, absent);
        assert_ne!(to_second, absent);
        assert_ne!(to_second, to_third);
    }

    #[cfg(unix)]
    #[test]
    fn a_way_up_from_a_link_that_loops_leads_nowhere() {
        let (dir, bases, _) = include_folders(1, 0);
        std::fs::write(bases[0].join("near.h"), "").unwrap();
        let door = dir.path().join("door");
        std::fs::create_dir_all(&door).unwrap();
        let watched = Watched {
            bases: BTreeSet::from([door.join("../Include 0")]),
            missing: BTreeSet::from(["near.h".to_owned()]),
            ..Watched::default()
        };
        let before = digest(&watched);
        std::fs::remove_dir(&door).unwrap();
        link(&door, &door);
        assert_ne!(digest(&watched), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_way_up_from_a_linked_folder_leaves_its_target() {
        let (dir, bases, _) = include_folders(1, 0);
        let linked = dir.path().join("link");
        link(&bases[0].join("sub"), &linked);
        let watched = Watched {
            bases: BTreeSet::from([linked]),
            missing: BTreeSet::from(["../near.h".to_owned()]),
            ..Watched::default()
        };
        let before = digest(&watched);
        std::fs::write(dir.path().join("near.h"), "").unwrap();
        assert_eq!(digest(&watched), before);
        std::fs::write(bases[0].join("near.h"), "").unwrap();
        assert_ne!(digest(&watched), before);
    }

    #[test]
    fn the_largest_file_is_linted_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut files: Vec<_> = [("a.c", 1), ("b.c", 300), ("c.c", 20)]
            .into_iter()
            .map(|(name, size)| {
                let path = dir.path().join(name);
                std::fs::write(&path, " ".repeat(size)).unwrap();
                path
            })
            .collect();
        files.sort_by_cached_key(|file| super::largest_first(file));
        assert!(
            files
                .iter()
                .map(|file| file.file_name().unwrap())
                .eq(["b.c", "c.c", "a.c"])
        );
    }

    #[test]
    fn include_fragments_are_formatted_but_not_linted_on_their_own() {
        for name in ["examples/testcard.inl", "detail/impl.ipp"] {
            assert!(is_c_family(name), "{name}");
            assert!(is_include_fragment(name), "{name}");
        }
        for name in [
            "main.c",
            "api.h",
            "lib.cpp",
            "view.mm",
            "inl",
            "dir.inl/file.c",
        ] {
            assert!(!is_include_fragment(name), "{name}");
        }
    }

    fn found(line: usize, severity: Severity) -> Found {
        Found {
            rule: "clang-tidy/bugprone-sizeof-expression".into(),
            severity,
            path: "include/size.hpp".into(),
            line,
            column: 1,
            end_line: line,
            end_column: 1,
            message: "suspicious".into(),
            has_fix: false,
            fixes: Vec::new(),
        }
    }

    #[test]
    fn a_header_is_read_the_way_clang_escapes_it() {
        let read = |line| super::header(line).unwrap();
        assert_eq!(read(". ./a.h"), "./a.h");
        assert_eq!(read(r"... .\\sub\\a.inl"), r".\sub\a.inl");
        assert_eq!(read(r". \\\\?\\C:\\work dir\\a.h"), r"\\?\C:\work dir\a.h");
        assert_eq!(read(r#". ./odd\"name.h"#), r#"./odd"name.h"#);
        assert_eq!(read(r". .\plain\a.h"), r".\plain\a.h");
        assert!(super::header("warning: x").is_none());
    }

    #[test]
    fn a_shared_finding_is_held_once_with_the_severity_of_the_first_file() {
        let merged = Merged::default();
        merged.add(2, vec![found(7, Severity::Warn), found(3, Severity::Warn)]);
        merged.add(1, vec![found(7, Severity::Error)]);
        merged.add(3, vec![found(7, Severity::Warn)]);
        let kept: Vec<(usize, Severity)> = merged
            .into_found()
            .into_iter()
            .map(|item| (item.line, item.severity))
            .collect();
        assert_eq!(kept, [(3, Severity::Warn), (7, Severity::Error)]);
    }
}
