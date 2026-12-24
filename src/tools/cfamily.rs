use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use anyhow::{Result, bail};

use twox_hash::XxHash3_128;

use super::managed::{Archive, Asset, Tool};
use super::tidy_commands::{
    DATABASE, Database, FLAGS, Flags, Folders, Given, Refusal, flags_file, system_folders,
    unknown_flags,
};
use super::tidy_sources::{
    INCLUDERS, Includers, Reach, Utf8Views, cleaned, is_a_system_header, is_header,
    other_languages, unescaped, unknown_to_clang, utf16_sources,
};
use super::tool_key::Key;
use super::{Found, run_bounded, run_tool};
use crate::cache::{Lookup, ResultCache};
#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CppLint {
    compile_commands: Option<String>,
    checks: Option<String>,
}
use crate::diagnostic::{Diagnostic, Severity};

pub(crate) static CLANG_FORMAT: Tool = Tool {
    name: "clang-format",
    version: "23.1.8",
    env: "RASP_CLANG_FORMAT",
    assets: &[
        Asset {
            target: "linux-gnu-x86_64",
            url: "https://files.pythonhosted.org/packages/1f/59/7b2f54f5ea4a46f6b89d9d514070202b5b75a7f7ca4c3da29376c1545bc3/clang_format-23.1.8-py2.py3-none-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl",
            sha256: "c19d177badee30701cdfc7d943102a806bf8455bd5061efda2082f68752ef843",
            archive: Archive::Zip,
            member: "clang_format/data/bin/clang-format",
        },
        Asset {
            target: "linux-gnu-aarch64",
            url: "https://files.pythonhosted.org/packages/d5/c0/7d76834f44f2fbad0f71be3a8e97ce18b6b21b98878397b064d167721658/clang_format-23.1.8-py2.py3-none-manylinux_2_26_aarch64.manylinux_2_28_aarch64.whl",
            sha256: "295ee5bbfbf2b6f7746656a424d78fbe9131bcd66939c686b4c0fdf790d618f5",
            archive: Archive::Zip,
            member: "clang_format/data/bin/clang-format",
        },
        Asset {
            target: "linux-musl-x86_64",
            url: "https://files.pythonhosted.org/packages/e1/7e/4fd2d3003dba589b3319aadeda80eec399bc87d15260fcc9a8f2d307890e/clang_format-23.1.8-py2.py3-none-musllinux_1_2_x86_64.whl",
            sha256: "83605a6511a2ff222ef54b08b9fc685727397c62acb3d81dd9cfaeed1acfb693",
            archive: Archive::ZipTree(&[
                "clang_format/data/bin/clang-format",
                "clang_format.libs/",
            ]),
            member: "clang_format/data/bin/clang-format",
        },
        Asset {
            target: "linux-musl-aarch64",
            url: "https://files.pythonhosted.org/packages/25/11/5e67782d31672123e4797c466a40916f706e34a2f5820af09243b0a3bbdb/clang_format-23.1.8-py2.py3-none-musllinux_1_2_aarch64.whl",
            sha256: "bbac8afb5fa4fcbda3cac625143fb45d0af3288c0c8b88412797a34f1da9aad7",
            archive: Archive::ZipTree(&[
                "clang_format/data/bin/clang-format",
                "clang_format.libs/",
            ]),
            member: "clang_format/data/bin/clang-format",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://files.pythonhosted.org/packages/b3/47/8878417bdf899c2c857ae7c355b3a3c872f25dbf3dd736f54b5921d80e7c/clang_format-23.1.8-py2.py3-none-macosx_10_9_x86_64.whl",
            sha256: "ada3873a68da6f65e04727427c3bf3e4f46f5f22954716f1cf3b15ebfd58a321",
            archive: Archive::Zip,
            member: "clang_format/data/bin/clang-format",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://files.pythonhosted.org/packages/0b/89/ccf3e3ae9069052af3e4a5e464d473b94900cf4b287d60489e485d4a73b5/clang_format-23.1.8-py2.py3-none-macosx_11_0_arm64.whl",
            sha256: "d2cf4a9b154dbd47f7524b534e2886a1e4b51f098257aac90a6e859155f08e83",
            archive: Archive::Zip,
            member: "clang_format/data/bin/clang-format",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://files.pythonhosted.org/packages/8a/e1/810fcf95de967f8c47a9bdbc0f40193da8f18682d330a4f808f9e6d7c177/clang_format-23.1.8-py2.py3-none-win_amd64.whl",
            sha256: "3d78c191de383c77c5e43d7405e15a2851220a1e2b99fb8626033612556d35f7",
            archive: Archive::Zip,
            member: "clang_format/data/bin/clang-format.exe",
        },
    ],
};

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
        if !dir.join(DATABASE).is_file() {
            bail!("no compile_commands.json in {}", dir.display());
        }
        return Ok(Some(dir));
    }
    if root.join(DATABASE).is_file() {
        return Ok(Some(root.to_path_buf()));
    }
    let mut builds: Vec<PathBuf> = std::fs::read_dir(root)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|dir| dir.join(DATABASE).is_file())
        .collect();
    builds.sort();
    Ok(builds.into_iter().next())
}

const SEARCHED: usize = 500;

pub(crate) fn missing_headers(
    root: &Path,
    config: &crate::config::Config,
    linted: &[PathBuf],
    found: &[Diagnostic],
) -> Option<String> {
    let files: BTreeSet<&str> = found
        .iter()
        .filter(|item| item.rule == COMPILE_ERROR && item.message.ends_with("file not found"))
        .map(|item| item.path.as_str())
        .collect();
    if files.is_empty() || !matches!(compile_commands(root, &config.lint.cpp), Ok(None)) {
        return None;
    }
    let files = crate::style::plural(files.len(), "file");
    let linted = linted
        .iter()
        .filter(|file| is_c_family(&file.to_string_lossy()))
        .count();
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
    folder
        .ancestors()
        .find(|dir| dir.join(".clang-tidy").is_file() || dir.join("_clang-tidy").is_file())
}

fn config_without_removed_key(folder: &Path) -> Option<String> {
    let config = folder
        .ancestors()
        .map(|dir| dir.join(".clang-tidy"))
        .find(|config| config.is_file())?;
    let text = std::fs::read_to_string(config).ok()?;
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
        let output = Command::new("xcrun").arg("--show-sdk-path").output().ok()?;
        let path = String::from_utf8(output.stdout).ok()?.trim().to_owned();
        (output.status.success() && !path.is_empty()).then_some(path)
    })
    .as_deref()
}

const INCLUDES: [&str; 2] = ["--extra-arg=-Xclang", "--extra-arg=-H"];

const DRIVER: &str = "--extra-arg=-v";

const COMPILE_ERROR: &str = "clang-tidy/clang-diagnostic-error";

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
    let results = if cache {
        open_cache(root, files, database.as_deref(), &(&base, &flags), &given)
    } else {
        ResultCache::off()
    };
    let tidy = Tidy {
        root,
        base,
        given,
        flags,
        database: Database::new(database),
        watching: results.enabled(),
        searching: files.len() <= SEARCHED,
        views: Utf8Views::default(),
        includers: Includers::default(),
        whole: Mutex::default(),
    };
    let merged = Merged::default();
    let failures = if results.enabled() {
        lint_cached(&tidy, files, &results, &merged)?
    } else {
        bounded(files.iter().enumerate().collect(), |(at, file)| {
            let rel = crate::engine::relative(root, file);
            let run = tidy.check(&rel)?;
            merged.add(at, run.found);
            Ok(run.failure.map(|reason| (rel, reason)))
        })?
    };
    let mut linted = super::lint_cache::Linted::from(merged.into_found());
    linted.failed = failures
        .into_iter()
        .flatten()
        .map(|(path, reason)| super::FileFailure {
            tool: CLANG_TIDY.name,
            path,
            reason,
        })
        .collect();
    tidy.database.report(root, CLANG_TIDY.name, &mut linted);
    Ok(linted)
}

fn open_cache(
    root: &Path,
    files: &[PathBuf],
    database: Option<&Path>,
    settings: &(&Vec<String>, &Vec<String>),
    given: &Given,
) -> ResultCache {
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
        return ResultCache::off();
    }
    key.env(&[
        "CPATH",
        "C_INCLUDE_PATH",
        "CPLUS_INCLUDE_PATH",
        "OBJC_INCLUDE_PATH",
        "SDKROOT",
        "INCLUDE",
    ]);
    if let Some(dir) = database {
        for above in dir.ancestors() {
            key.files([above.join(DATABASE), above.join(FLAGS)]);
        }
    }
    key.finish("lint-clang-tidy", |_, _| false)
        .map_or_else(ResultCache::off, |namespace| {
            ResultCache::open(root, "lint-clang-tidy", namespace)
        })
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
    found: Vec<Found>,
    watched: Watched,
    includers: Option<Vec<String>>,
    cpp: Option<bool>,
    reach: BTreeMap<String, Reach>,
    refusal: Option<Refusal>,
    tree: Option<String>,
    digest: String,
}

fn lint_cached(
    tidy: &Tidy<'_>,
    files: &[PathBuf],
    results: &ResultCache,
    merged: &Merged,
) -> Result<Vec<Option<(String, String)>>> {
    let root = tidy.root;
    let stamps = Stamps::default();
    let mut misses = Vec::new();
    for (at, file) in files.iter().enumerate() {
        let rel = crate::engine::relative(root, file);
        let name = if tidy.searching {
            rel.clone()
        } else {
            format!("{rel}:unsearched")
        };
        match results.lookup(file, &name, |cached: &Cached| {
            stamps.digest(&cached.watched) == cached.digest
                && tidy.has_the_same_includes(&rel, cached)
        }) {
            Lookup::Hit(cached) => {
                if let Some(refusal) = cached.refusal {
                    tidy.database.refuse(&rel, refusal, false);
                }
                merged.add(at, cached.found);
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
    let failures = bounded(misses, |(at, rel, pending)| {
        let run = tidy.check(&rel)?;
        if let Some(reason) = run.failure {
            merged.add(at, run.found);
            return Ok(Some((rel, reason)));
        }
        let found = match (pending, run.watched) {
            (Some(pending), Some(watched)) => {
                let cached = Cached {
                    digest: stamps.digest(&watched),
                    found: run.found,
                    watched,
                    tree: (run.includers.is_some() || run.cpp.is_some() || !run.reach.is_empty())
                        .then(|| tidy.includers.tree(root).to_owned()),
                    includers: run.includers,
                    cpp: run.cpp,
                    reach: run.reach,
                    refusal: run.refusal,
                };
                results.store(pending, &cached);
                cached.found
            }
            _ => run.found,
        };
        merged.add(at, found);
        Ok(None)
    })?;
    drop(results.save());
    Ok(failures)
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static NOT_FOUND: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new("^'(.+?)' file not found").expect("valid missing include pattern")
});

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
    let links = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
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
    files: BTreeSet<String>,
    search: Vec<PathBuf>,
    watched: Option<Watched>,
    includers: Option<Vec<String>>,
    cpp: Option<bool>,
    refusal: Option<Refusal>,
    error: Option<String>,
    failure: Option<String>,
    partial: bool,
}

impl Run {
    const fn stopped(reason: String) -> Self {
        Self {
            first: None,
            reach: BTreeMap::new(),
            found: Vec::new(),
            files: BTreeSet::new(),
            search: Vec::new(),
            watched: None,
            includers: None,
            cpp: None,
            refusal: None,
            error: None,
            failure: Some(reason),
            partial: false,
        }
    }

    fn errors(&self) -> usize {
        self.found
            .iter()
            .filter(|item| item.rule == COMPILE_ERROR)
            .count()
    }

    fn is_worse(&self, other: &Self, likely: bool) -> bool {
        match self.errors().cmp(&other.errors()) {
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => !likely,
            std::cmp::Ordering::Greater => true,
        }
    }

    fn compile_error(&self) -> Option<&str> {
        self.error
            .as_deref()
            .filter(|_| self.partial || self.failure.is_none())
    }

    fn reads(&self) -> Result<(), &str> {
        let failed = self.failure.as_deref().filter(|_| !self.partial);
        failed.or(self.error.as_deref()).map_or(Ok(()), Err)
    }

    fn missing(&self) -> Option<&str> {
        self.found
            .iter()
            .filter(|item| item.rule == COMPILE_ERROR)
            .find_map(|item| NOT_FOUND.captures(&item.message)?.get(1))
            .map(|name| name.as_str())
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

#[derive(Default)]
struct Learned {
    crashed: BTreeSet<String>,
    unknown: BTreeSet<String>,
    many_errors: bool,
    no_cuda: bool,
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
    given: Given,
    searching: bool,
    views: Utf8Views,
    includers: Includers,
    whole: Mutex<Wholes>,
}

impl Tidy<'_> {
    fn check(&self, rel: &str) -> Result<Run> {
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
        let included = run.includers.as_ref().is_some_and(|all| !all.is_empty());
        let error = if unknown_to_clang(rel).is_some() {
            run.error.as_deref()
        } else {
            run.compile_error()
        };
        if error.is_none() || included || self.database.lists(self.root, rel) {
            return Ok(run);
        }
        let mut alone = self.read_as(rel, Flags::Alone)?;
        if alone.reads().is_ok() {
            alone.includers = alone.includers.or_else(|| run.includers.take());
            alone.cpp = alone.cpp.or(run.cpp);
            return Ok(alone.after(run.consulted()));
        }
        run.cpp = run.cpp.or(alone.cpp);
        run.includers = run.includers.or_else(|| alone.includers.take());
        let consulted = alone.consulted();
        Ok(run.after(consulted))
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
                    .is_none_or(|known| known == self.includers.has_cpp(root))
                && cached
                    .reach
                    .iter()
                    .all(|(rel, known)| *known == self.includers.reach(root, rel)))
    }

    fn read_as(&self, rel: &str, flags: Flags) -> Result<Run> {
        let run = self.read_alone_or_in_a_source(rel, flags)?;
        if is_header(rel) && run.found.iter().any(|item| undefined(item).is_some()) {
            return self.without_defined_elsewhere(run, rel, flags);
        }
        Ok(run)
    }

    fn without_defined_elsewhere(&self, mut run: Run, rel: &str, flags: Flags) -> Result<Run> {
        let sources = self.includers.of(self.root, rel);
        run.includers = Some(sources.clone());
        if sources.len() == INCLUDERS {
            return Ok(run);
        }
        let mut lacking = BTreeSet::new();
        let mut texts = BTreeSet::new();
        for source in sources {
            let whole = self.whole(&source, rel, flags)?;
            let Some(whole) = whole.whole.get() else {
                return Ok(run);
            };
            run = run.after(Consulted {
                watched: whole.watched.clone(),
                reach: whole.reach.clone(),
            });
            if whole.reads().is_err() {
                return Ok(run);
            }
            if whole.files.contains(rel) {
                lacking.extend(whole.found.iter().filter_map(undefined).map(str::to_owned));
                texts.extend(whole.files.iter().cloned());
                _ = texts.insert(source);
            }
        }
        let texts: Vec<String> = texts
            .iter()
            .filter_map(|rel| std::fs::read(self.root.join(rel)).ok())
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .collect();
        run.found.retain(|item| {
            undefined(item)
                .is_none_or(|name| lacking.contains(name) || !is_defined_in(name, &texts))
        });
        Ok(run)
    }

    fn read_alone_or_in_a_source(&self, rel: &str, flags: Flags) -> Result<Run> {
        let part = unknown_to_clang(rel).is_some();
        let alone = flags == Flags::Alone;
        let request = Request {
            rel,
            flags,
            language: (alone && part)
                .then(|| self.includers.language(self.root, rel))
                .flatten(),
            config_of: None,
            headers: false,
            reach: None,
        };
        let mut own = self.reaching(request)?;
        if part && alone {
            own.includers = Some(self.includers.of(self.root, rel));
        }
        if own.compile_error().is_none() || own.refusal.is_some() {
            return Ok(own.or_first());
        }
        if alone && !part {
            let (mut languages, likely) = other_languages(&self.root.join(rel));
            if !likely && !languages.is_empty() {
                let cpp = self.includers.has_cpp(self.root);
                own.cpp = Some(cpp);
                if !cpp {
                    languages = &[];
                }
            }
            let cpp = own.cpp;
            for language in languages {
                let mut run = self.reaching(Request {
                    language: Some(language),
                    ..request
                })?;
                if run.reads().is_ok() {
                    run.cpp = cpp;
                    return Ok(run.after(own.consulted()));
                }
                if run.compile_error().is_some() && !run.is_worse(&own, likely) {
                    own = run.after(own.consulted());
                    own.cpp = cpp;
                } else {
                    let consulted = run.consulted();
                    own = own.after(consulted);
                }
            }
        }
        self.read_in_a_source(own, rel, flags).map(Run::or_first)
    }

    fn reaching(&self, request: Request<'_>) -> Result<Run> {
        let mut own = self.run(request)?;
        if request.flags == Flags::Listed || !self.searching {
            return Ok(own);
        }
        let Some(missing) = own.missing().map(str::to_owned) else {
            return Ok(own);
        };
        let reach = self.includers.reach(self.root, request.rel);
        drop(own.reach.insert(request.rel.to_owned(), reach.clone()));
        let mut reach = reach;
        reach
            .names
            .retain(|name| !own.search.iter().any(|folder| folder.join(name).is_file()));
        if !reach.names.contains(&missing) {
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

    fn read_in_a_source(&self, mut own: Run, rel: &str, flags: Flags) -> Result<Run> {
        let part = unknown_to_clang(rel).is_some();
        let Some(error) = own.compile_error().map(str::to_owned) else {
            return Ok(own);
        };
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
                    let mut found = whole.found.clone();
                    found.retain(|item| item.path == rel);
                    return Ok(Run {
                        found,
                        failure: whole.failure.clone(),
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
        if !part {
            return Ok(own);
        }
        own.found.clear();
        own.failure = Some(match tried {
            Some((source, reason)) => {
                format!("it does not compile on its own ({error}) or in {source} ({reason})")
            }
            None if missing => format!("it does not compile on its own ({error})"),
            None => {
                format!(
                    "it does not compile on its own ({error}) and no source file here includes it"
                )
            }
        });
        Ok(own)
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
            drop(slot.whole.set(run));
        }
        drop(running);
        Ok(slot)
    }

    fn config_of(&self, rel: &str) -> Result<tempfile::NamedTempFile> {
        let file = tempfile::NamedTempFile::new()?;
        let folder = self.root.join(rel).parent().map(Path::to_path_buf);
        let Some(folder) = folder.as_deref().and_then(config_folder) else {
            std::fs::write(file.path(), format!("Checks: '{DEFAULT_CHECKS}'\n"))?;
            return Ok(file);
        };
        let mut args = vec!["--dump-config".to_owned()];
        args.extend(config_without_removed_key(folder).map(|config| format!("--config={config}")));
        args.extend([rel.to_owned(), "--".to_owned()]);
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
        let checks = set.or_else(|| (!configured).then(|| format!("--checks={DEFAULT_CHECKS}")));
        let checks: Vec<String> = checks
            .into_iter()
            .chain(learned.crashed.iter().map(|check| format!("-{check}")))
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
        if learned.many_errors {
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
        args.push(DRIVER.to_owned());
        let listed = self
            .database
            .dir()
            .filter(|_| request.flags == Flags::Listed);
        if let Some(dir) = listed {
            args.extend(["-p".to_owned(), dir.to_string_lossy().into_owned()]);
            args.push(rel.to_owned());
            return args;
        }
        args.extend([rel.to_owned(), "--".to_owned()]);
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
        let mut learned = Learned::default();
        loop {
            let output = match run_tool(
                &CLANG_TIDY,
                &self.args(request, config, found, &learned),
                None,
                Some(self.root),
                crate::child::Limits::per_file(1),
            ) {
                Ok(output) => output,
                Err(error) => {
                    let stopped = error.downcast::<crate::child::Stopped>()?;
                    return Ok(Run::stopped(stopped.to_string()));
                }
            };
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if request.flags == Flags::Listed
                && let Some(refusal) = Refusal::read(&stderr)
            {
                return Ok(Run {
                    refusal: Some(refusal),
                    ..Run::stopped(format!("{DATABASE} does not fit it"))
                });
            }
            if !learned.no_cuda
                && [&stdout, &stderr]
                    .iter()
                    .any(|text| text.contains(CUDA_MISSING))
            {
                learned.no_cuda = true;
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
            if !learned.many_errors
                && run
                    .failure
                    .as_deref()
                    .is_some_and(|reason| reason.contains("too many errors emitted"))
            {
                learned.many_errors = true;
                continue;
            }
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
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut found: Vec<Found> = stdout
            .lines()
            .filter_map(|line| finding(self.root, folders, line))
            .collect();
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
                .or_else(|| unread_config(self.root, &stderr))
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
        let failure = if failed && found.is_empty() {
            unplaced()
                .or_else(crashed)
                .or_else(|| (!only_warned()).then(|| super::reason(output)))
        } else if failed && placed.is_none() {
            unplaced().or_else(crashed)
        } else {
            unread_config(self.root, &stderr)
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
                    )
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
            partial: failure.is_some() && (!found.is_empty() || !failed),
            failure,
            found,
        }
    }
}

fn unread_config(root: &Path, stderr: &str) -> Option<String> {
    let line = stderr.lines().find_map(|line| {
        line.strip_prefix("Error parsing ")
            .or_else(|| line.strip_prefix("Can't read "))
    })?;
    let (path, _) = line.rsplit_once(": ")?;
    let path = Path::new(path);
    let shown = crate::engine::relative(root, path);
    (path.file_name()?.to_string_lossy().ends_with("clang-tidy"))
        .then(|| format!("{shown} cannot be read, so its settings were not used"))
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

fn undefined(found: &Found) -> Option<&str> {
    let rule = found.rule.strip_prefix("clang-tidy/clang-diagnostic-")?;
    if !matches!(rule, "undefined-internal" | "undefined-inline") {
        return None;
    }
    let (name, _) = found.message.split_once('\'')?.1.split_once('\'')?;
    Some(name.rsplit_once("::").map_or(name, |(_, name)| name))
}

fn is_defined_in(name: &str, texts: &[String]) -> bool {
    let name = regex::escape(name);
    regex::Regex::new(&format!(
        r"[\w>]\s*[\s*&]\s*(?:\w+::)*{name}\s*\([^;{{}}]*\)[^;{{}}]*\{{"
    ))
    .is_ok_and(|definition| texts.iter().any(|text| definition.is_match(text)))
}

fn is_doubtful(rule: &str) -> bool {
    matches!(
        rule.strip_prefix("clang-tidy/clang-diagnostic-"),
        Some(
            "implicit-function-declaration"
                | "implicit-int"
                | "int-conversion"
                | "incompatible-function-pointer-types"
                | "return-mismatch"
        )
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
    let file = tempfile::NamedTempFile::new()?;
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

fn finding(root: &Path, folders: &Folders, line: &str) -> Option<Found> {
    let caps = DIAGNOSTIC.captures(line)?;
    let text = |i: usize| caps.get(i).map_or("", |m| m.as_str());
    let number = |i: usize| text(i).parse().unwrap_or(1);
    let (line, column) = (number(2), number(3));
    Some(Found {
        rule: format!("clang-tidy/{}", text(6)),
        severity: if text(4) == "error" {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: crate::engine::relative(root, &folders.find(text(1))),
        line,
        column,
        end_line: line,
        end_column: column,
        message: text(5).to_owned(),
        fixes: Vec::new(),
    })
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
    path: String,
    line: usize,
    column: usize,
    rule: String,
    message: String,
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
                fixes: Vec::new(),
            })
            .collect()
    }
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

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    match files {
        [_, _, ..] => format_together(files),
        _ => None,
    }
    .unwrap_or_else(|| {
        files
            .iter()
            .map(|(path, text)| format(path, text))
            .collect()
    })
}

fn format_together(files: &[(&Path, &str)]) -> Option<Vec<Result<String>>> {
    let on_disk =
        |path: &Path, text: &str| std::fs::read(path).is_ok_and(|disk| disk == text.as_bytes());
    if !files.iter().all(|(path, text)| on_disk(path, text)) {
        return None;
    }
    let mut args = vec![
        "--output-replacements-xml".to_owned(),
        "--verbose".to_owned(),
    ];
    for (path, _) in files.iter().filter(|(_, text)| !text.is_empty()) {
        let name = path.to_str().filter(|name| !name.contains('\n'))?;
        args.push(name.to_owned());
    }
    if args.len() == 2 {
        return None;
    }
    let limits = crate::child::Limits::per_file(1);
    let output = run_tool(&CLANG_FORMAT, &args, None, None, limits).ok()?;
    if !output.status.success() {
        return None;
    }
    let notes = String::from_utf8(output.stderr).ok()?;
    let listed: Vec<&str> = notes
        .lines()
        .filter_map(|line| line.strip_prefix("Formatting [")?.split_once("] "))
        .map(|(_, path)| path)
        .collect();
    let edits = String::from_utf8(output.stdout).ok()?;
    let mut edits = edits.split("<?xml version='1.0'?>").skip(1);
    if edits.clone().count() != listed.len() {
        return None;
    }
    let mut listed = listed.into_iter().peekable();
    let formatted: Option<Vec<Result<String>>> = files
        .iter()
        .map(|(path, text)| {
            if !on_disk(path, text) {
                return None;
            }
            if listed.next_if(|name| path.to_str() == Some(name)).is_some() {
                return apply_edits(text, edits.next()?).map(Ok);
            }
            Some(if text.is_empty() {
                Ok(String::new())
            } else {
                format(path, text)
            })
        })
        .collect();
    formatted.filter(|_| listed.next().is_none())
}

fn apply_edits(text: &str, edits: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for edit in edits.split("<replacement ").skip(1) {
        let (place, rest) = edit.split_once('>')?;
        let (raw, _) = rest.split_once("</replacement>")?;
        let (offset, length) = place.split_once(' ')?;
        let number = |field: &str, name: &str| -> Option<usize> {
            field
                .strip_prefix(name)?
                .strip_prefix("='")?
                .strip_suffix('\'')?
                .parse()
                .ok()
        };
        let start = number(offset, "offset")?;
        out.push_str(text.get(done..start)?);
        out.push_str(&quick_xml::escape::unescape(raw).ok()?);
        done = start + number(length, "length")?;
    }
    out.push_str(text.get(done..)?);
    Some(out)
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let args = [format!("--assume-filename={}", path.display())];
    let output = run_tool(
        &CLANG_FORMAT,
        &args,
        Some(text),
        path.parent(),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[cfg(test)]
mod tests {
    use super::{Found, Merged, Severity};

    fn found(line: usize, severity: Severity) -> Found {
        Found {
            rule: "clang-tidy/bugprone-sizeof-expression".to_owned(),
            severity,
            path: "include/size.hpp".to_owned(),
            line,
            column: 1,
            end_line: line,
            end_column: 1,
            message: "suspicious".to_owned(),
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
