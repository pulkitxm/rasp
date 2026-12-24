use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use anyhow::{Result, bail};

use twox_hash::XxHash3_128;

use super::managed::{Archive, Asset, Tool};
use super::tidy_sources::{Includers, Utf8Views, cleaned, opened, unknown_to_clang, utf16_sources};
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
        if !dir.join("compile_commands.json").is_file() {
            bail!("no compile_commands.json in {}", dir.display());
        }
        return Ok(Some(dir));
    }
    if root.join("compile_commands.json").is_file() {
        return Ok(Some(root.to_path_buf()));
    }
    let mut builds: Vec<PathBuf> = std::fs::read_dir(root)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|dir| dir.join("compile_commands.json").is_file())
        .collect();
    builds.sort();
    Ok(builds.into_iter().next())
}

pub(crate) fn missing_headers(
    root: &Path,
    config: &crate::config::Config,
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
    Some(format!(
        "clang-tidy could not find headers included in {files}, because there is no compile_commands.json with the include folders; CMake writes one with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON and Meson always does"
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

pub(crate) fn tidy_args(root: &Path, options: &CppLint) -> Result<(Vec<String>, Option<PathBuf>)> {
    let mut args = vec!["--quiet".to_owned(), "--allow-no-checks".to_owned()];
    if let Some(checks) = &options.checks {
        args.push(format!("--checks={checks}"));
    }
    let database = compile_commands(root, options)?;
    if let Some(dir) = &database {
        args.push("-p".to_owned());
        args.push(dir.to_string_lossy().into_owned());
    }
    args.push("--use-color=false".to_owned());
    Ok((args, database))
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

const INCLUDES: &str = "--extra-arg=-H";

const COMPILE_ERROR: &str = "clang-tidy/clang-diagnostic-error";

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &CppLint,
    cache: bool,
) -> Result<super::lint_cache::Linted> {
    let (base, database) = tidy_args(root, options)?;
    let results = if cache {
        open_cache(root, files, options, &base)
    } else {
        ResultCache::off()
    };
    let tidy = Tidy {
        root,
        base,
        database,
        views: Utf8Views::default(),
        includers: Includers::default(),
        whole: Mutex::default(),
        no_cuda: AtomicBool::new(false),
        listing: OnceLock::new(),
    };
    let merged = Merged::default();
    let failures = if results.enabled() {
        lint_cached(&tidy, files, &results, &merged)?
    } else {
        bounded(files.iter().enumerate().collect(), |(at, file)| {
            let rel = crate::engine::relative(root, file);
            let run = tidy.check(&rel, &[])?;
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
    Ok(linted)
}

fn open_cache(root: &Path, files: &[PathBuf], options: &CppLint, base: &[String]) -> ResultCache {
    let mut key = Key::new(format!("{base:?}{DEFAULT_CHECKS}{:?}", sysroot()));
    if key.tool(&CLANG_TIDY).is_none()
        || key
            .ancestors(files, &[".clang-tidy", "_clang-tidy"])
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
    ]);
    if let Ok(Some(dir)) = compile_commands(root, options) {
        key.file(dir.join("compile_commands.json"));
    }
    key.finish("lint-clang-tidy", |_, _| false)
        .map_or_else(ResultCache::off, |namespace| {
            ResultCache::open(root, "lint-clang-tidy", namespace)
        })
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Cached {
    found: Vec<Found>,
    deps: Vec<PathBuf>,
    bases: Vec<PathBuf>,
    missing: Vec<String>,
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
        let language = tidy.language(&rel);
        let name = language.map_or_else(|| rel.clone(), |language| format!("{rel}:{language}"));
        match results.lookup(file, &name, |cached: &Cached| {
            stamps.digest(&cached.deps, &cached.bases, &cached.missing) == cached.digest
        }) {
            Lookup::Hit(cached) => merged.add(at, cached.found),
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
    let extra = [INCLUDES.to_owned(), "--extra-arg=-v".to_owned()];
    let failures = bounded(misses, |(at, rel, pending)| {
        let run = tidy.check(&rel, &extra)?;
        if let Some(reason) = run.failure {
            merged.add(at, run.found);
            return Ok(Some((rel, reason)));
        }
        let pending = pending.filter(|_| run.main == rel && !tidy.lacks_cuda(&rel));
        let main = root.join(&run.main);
        let found = match (pending, watched(&run.stderr, &main, tidy.folder_of(&main))) {
            (Some(pending), Some((deps, bases))) => {
                let missing: Vec<String> = run
                    .found
                    .iter()
                    .filter(|item| item.rule == COMPILE_ERROR)
                    .filter_map(|item| NOT_FOUND.captures(&item.message)?.get(1))
                    .map(|name| name.as_str().to_owned())
                    .collect();
                let digest = stamps.digest(&deps, &bases, &missing);
                let cached = Cached {
                    found: run.found,
                    deps,
                    bases,
                    missing,
                    digest,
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
static COMPILATION_DIR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#""-fdebug-compilation-dir=((?:[^"\\]|\\.)*)""#)
        .expect("valid compilation dir pattern")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static NOT_FOUND: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new("^'(.+?)' file not found").expect("valid missing include pattern")
});

fn compiled_in(stderr: &str) -> impl Iterator<Item = PathBuf> {
    COMPILATION_DIR
        .captures_iter(stderr)
        .filter_map(|found| Some(PathBuf::from(unescaped(found.get(1)?.as_str()))))
        .filter(|folder| folder.is_absolute())
}

fn shared_parts(one: &Path, other: &Path) -> usize {
    one.components()
        .zip(other.components())
        .take_while(|(one, other)| one == other)
        .count()
}

fn watched(
    stderr: &str,
    main: &Path,
    folder: Option<&PathBuf>,
) -> Option<(Vec<PathBuf>, Vec<PathBuf>)> {
    let dir = folder.cloned().or_else(|| compiled_in(stderr).next())?;
    let mut bases = BTreeSet::new();
    let mut deps = vec![main.to_path_buf()];
    let mut listing = false;
    for line in stderr.lines() {
        if let Some(header) = header(line) {
            let header = dir.join(header);
            if !header.is_file() {
                return None;
            }
            deps.push(header);
        } else if line.starts_with("#include ") && line.ends_with("search starts here:") {
            listing = true;
        } else if line == "End of search list." {
            listing = false;
        } else if let Some(missing) = line
            .strip_prefix("ignoring nonexistent directory \"")
            .and_then(|rest| rest.strip_suffix('"'))
        {
            _ = bases.insert(dir.join(missing));
        } else if listing && let Some(entry) = line.strip_prefix(' ') {
            let entry = entry
                .strip_suffix(" (framework directory)")
                .or_else(|| entry.strip_suffix(" (headermap)"))
                .unwrap_or(entry);
            _ = bases.insert(dir.join(entry));
        }
    }
    deps.sort();
    deps.dedup();
    bases.extend(
        deps.iter()
            .filter_map(|dep| dep.parent().map(Path::to_path_buf)),
    );
    Some((deps, bases.into_iter().collect()))
}

#[derive(Default)]
struct Stamps(Mutex<HashMap<PathBuf, Option<(u64, u128)>>>);

impl Stamps {
    fn digest(&self, deps: &[PathBuf], bases: &[PathBuf], missing: &[String]) -> String {
        let mut memo = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut hasher = XxHash3_128::new();
        let mut visit = |path: &Path| {
            let stamp = memo.get(path).copied().unwrap_or_else(|| {
                let stamp = std::fs::metadata(path).ok().and_then(|meta| {
                    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                    Some((meta.len(), modified.as_nanos()))
                });
                _ = memo.insert(path.to_path_buf(), stamp);
                stamp
            });
            match stamp {
                Some((len, modified)) => {
                    hasher.write(&[1]);
                    hasher.write(&len.to_le_bytes());
                    hasher.write(&modified.to_le_bytes());
                }
                None => hasher.write(&[0]),
            }
        };
        for path in deps.iter().chain(bases) {
            visit(path);
        }
        for dep in deps {
            for base in bases {
                let Ok(rest) = dep.strip_prefix(base) else {
                    continue;
                };
                for shadow in bases {
                    visit(&shadow.join(rest));
                }
            }
        }
        for name in missing {
            for base in bases {
                visit(&base.join(name));
            }
        }
        format!("{:x}", hasher.finish_128())
    }
}

struct Run {
    main: String,
    found: Vec<Found>,
    stderr: String,
    error: Option<String>,
    failure: Option<String>,
    partial: bool,
}

#[derive(Default)]
struct Once {
    running: Mutex<()>,
    whole: OnceLock<Whole>,
}

const SOURCES_TRIED: usize = 3;

type Slot = Arc<Once>;

struct Whole {
    run: Run,
    files: BTreeSet<String>,
}

struct Tidy<'a> {
    root: &'a Path,
    base: Vec<String>,
    database: Option<PathBuf>,
    views: Utf8Views,
    includers: Includers,
    whole: Mutex<HashMap<(String, Option<PathBuf>), Slot>>,
    no_cuda: AtomicBool,
    listing: OnceLock<Listing>,
}

impl Tidy<'_> {
    fn language(&self, rel: &str) -> Option<&'static str> {
        if unknown_to_clang(rel).is_none() || self.listed(rel) {
            return None;
        }
        self.includers.language(self.root, rel)
    }

    fn listed(&self, rel: &str) -> bool {
        self.folder_of(&self.root.join(rel)).is_some()
    }

    fn listing(&self) -> Option<&Listing> {
        let database = self.database.as_ref()?;
        Some(self.listing.get_or_init(|| listing(database)))
    }

    fn folder_of(&self, file: &Path) -> Option<&PathBuf> {
        self.listing()?.files.get(file)
    }

    fn folders(&self, rel: &str, stderr: &str) -> Vec<PathBuf> {
        let listing = self.listing();
        let file = self.root.join(rel);
        let own = self.folder_of(&file);
        let ran_in: Vec<PathBuf> = if listing.is_some() {
            compiled_in(stderr).collect()
        } else {
            Vec::new()
        };
        let mut others: Vec<&PathBuf> = listing
            .into_iter()
            .flat_map(|listing| &listing.folders)
            .collect();
        others.sort_by_key(|folder| Reverse(shared_parts(folder, &file)));
        let folders = own.into_iter().chain(&ran_in).chain(others);
        let folders = folders.map(PathBuf::as_path);
        folders.chain([self.root]).map(Path::to_path_buf).collect()
    }

    fn check(&self, rel: &str, extra: &[String]) -> Result<Run> {
        self.language(rel).map_or_else(
            || self.run(rel, None, None, extra),
            |language| self.check_part(rel, language, extra),
        )
    }

    fn check_part(&self, rel: &str, language: &str, extra: &[String]) -> Result<Run> {
        let mut run = self.run(rel, Some(language), None, extra)?;
        if self.database.is_some() && run.error.as_ref().is_some_and(|error| of_c(error)) {
            let mut extra = extra.to_vec();
            extra.push("--extra-arg=-std=gnu++17".to_owned());
            run = self.run(rel, Some(language), None, &extra)?;
        }
        let error = run.error.take();
        let Some(error) = error.filter(|_| run.partial || run.failure.is_none()) else {
            return self.with_definitions(rel, run);
        };
        let mut tried = None;
        let mut failures = 0;
        let sources = if error.contains("file not found") {
            Vec::new()
        } else {
            self.includers.of(self.root, rel)
        };
        for source in sources {
            let whole = self.whole(&source, rel)?;
            let Some(whole) = whole.whole.get() else {
                continue;
            };
            let failed = whole.run.failure.as_ref().filter(|_| !whole.run.partial);
            let failed = failed.or(whole.run.error.as_ref());
            if failed.is_none() && whole.files.contains(rel) {
                let mut found = whole.run.found.clone();
                found.retain(|item| item.path == rel);
                return Ok(Run {
                    found,
                    failure: whole.run.failure.clone(),
                    main: source,
                    ..run
                });
            }
            if let Some(reason) = failed {
                if failures == 0 {
                    tried = Some((source, reason.clone()));
                }
                failures += 1;
                if failures == SOURCES_TRIED {
                    break;
                }
            } else {
                _ = tried.get_or_insert_with(|| (source, "it is left out there".to_owned()));
            }
        }
        run.found.clear();
        run.failure = Some(match tried {
            Some((source, reason)) => {
                format!("it does not compile on its own ({error}) or in {source} ({reason})")
            }
            None if error.contains("file not found") => {
                format!("it does not compile on its own ({error})")
            }
            None => {
                format!(
                    "it does not compile on its own ({error}) and no source file that rasp lints includes it by name"
                )
            }
        });
        Ok(run)
    }

    fn with_definitions(&self, rel: &str, mut run: Run) -> Result<Run> {
        if !run.found.iter().any(lacks_definition) {
            return Ok(run);
        }
        let mut sources = self.includers.of(self.root, rel);
        sources.truncate(SOURCES_TRIED);
        let Some(first) = sources.first().cloned() else {
            return Ok(run);
        };
        run.found.retain(|item| !lacks_definition(item));
        run.main.clone_from(&first);
        for source in sources {
            let whole = self.whole(&source, rel)?;
            let whole = whole.whole.get();
            let Some(whole) = whole.filter(|whole| {
                whole.run.error.is_none()
                    && (whole.run.partial || whole.run.failure.is_none())
                    && whole.files.contains(rel)
            }) else {
                continue;
            };
            let missing = whole.run.found.iter();
            run.found.extend(
                missing
                    .filter(|item| item.path == rel && lacks_definition(item))
                    .cloned(),
            );
            return Ok(run);
        }
        if run.failure.is_none() {
            run.partial = true;
            run.failure = Some(format!(
                "it does not define every function it uses, and {first}, which includes it, cannot be read"
            ));
        }
        Ok(run)
    }

    fn whole(&self, source: &str, part: &str) -> Result<Slot> {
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
                .entry((source.to_owned(), config))
                .or_default(),
        );
        let running = slot.running.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.whole.get().is_none() {
            let extra = [INCLUDES, "--header-filter=.*", "--exclude-header-filter="];
            let run = self.run(
                source,
                None,
                other.then_some(part),
                &extra.map(str::to_owned),
            )?;
            let files =
                included(self.root, &self.folders(source, &run.stderr), &run.stderr).collect();
            drop(slot.whole.set(Whole { run, files }));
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
        rel: &str,
        language: Option<&str>,
        config: Option<&Path>,
        extra: &[String],
        crashed: &BTreeSet<String>,
    ) -> Vec<String> {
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
            .chain(crashed.iter().map(|check| format!("-{check}")))
            .collect();
        if !checks.is_empty() {
            let checks = checks.join(",");
            args.push(if checks.starts_with("--checks=") {
                checks
            } else {
                format!("--checks={checks}")
            });
        }
        if self.lacks_cuda(rel) {
            args.extend(NO_CUDA.map(str::to_owned));
        }
        if let Some(overlay) = self.views.overlay() {
            args.push(format!("--vfsoverlay={}", overlay.display()));
        }
        if let Some(language) = language {
            args.push("--extra-arg=-Wno-pragma-once-outside-header".to_owned());
            if self.database.is_some() {
                args.extend([
                    "--extra-arg=-x".to_owned(),
                    format!("--extra-arg={language}"),
                ]);
            }
        }
        args.extend_from_slice(extra);
        if self.database.is_some() && !self.listed(rel) {
            args.push("--extra-arg=-v".to_owned());
        }
        args.push(rel.to_owned());
        if self.database.is_none() {
            args.push("--".to_owned());
            if let Some(language) = language {
                args.extend(["-x", language].map(str::to_owned));
            }
            if let Some(sdk) = sysroot() {
                args.extend(["-isysroot".to_owned(), sdk.to_owned()]);
            }
        }
        args
    }

    fn lacks_cuda(&self, rel: &str) -> bool {
        self.no_cuda.load(Ordering::Relaxed) && is_cuda(rel)
    }

    fn run(
        &self,
        rel: &str,
        language: Option<&str>,
        config_of: Option<&str>,
        extra: &[String],
    ) -> Result<Run> {
        let config = config_of.map(|part| self.config_of(part)).transpose()?;
        let config = config.as_ref().map(tempfile::NamedTempFile::path);
        let mut unread = BTreeSet::new();
        let mut crashed = BTreeSet::new();
        loop {
            let no_cuda = self.no_cuda.load(Ordering::Relaxed);
            let output = match run_tool(
                &CLANG_TIDY,
                &self.args(rel, language, config, extra, &crashed),
                None,
                Some(self.root),
                crate::child::Limits::per_file(1),
            ) {
                Ok(output) => output,
                Err(error) => {
                    let stopped = error.downcast::<crate::child::Stopped>()?;
                    return Ok(Run {
                        main: rel.to_owned(),
                        found: Vec::new(),
                        stderr: String::new(),
                        error: None,
                        failure: Some(stopped.to_string()),
                        partial: false,
                    });
                }
            };
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let folders = self.folders(rel, &stderr);
            if !no_cuda
                && self.database.is_none()
                && [&stdout, &stderr]
                    .iter()
                    .any(|text| text.contains(CUDA_MISSING))
            {
                self.no_cuda.store(true, Ordering::Relaxed);
                continue;
            }
            let mut shown = false;
            for path in [&stdout, &stderr]
                .into_iter()
                .flat_map(|text| utf16_sources(text))
                .map(|printed| printed_path(&folders, printed))
            {
                if unread.insert(path.clone()) {
                    shown |= self.views.add(&path)?;
                }
            }
            if shown {
                continue;
            }
            if let Some(check) = crashed_in(&output)
                && crashed.insert(check)
            {
                continue;
            }
            let mut run = self.read(rel, &folders, &output);
            if run.failure.is_none() && !crashed.is_empty() {
                run.partial = true;
                run.failure = Some(left_out(&crashed));
            }
            return Ok(run);
        }
    }

    fn read(&self, rel: &str, folders: &[PathBuf], output: &std::process::Output) -> Run {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let found: Vec<Found> = stdout
            .lines()
            .filter_map(|line| finding(self.root, folders, line))
            .collect();
        let unplaced = || {
            stdout
                .lines()
                .chain(stderr.lines())
                .find_map(|line| line.strip_prefix("error: "))
                .map(|error| {
                    error
                        .trim_end_matches(" [clang-diagnostic-error]")
                        .to_owned()
                })
        };
        let error = found.iter().find(|item| item.rule == COMPILE_ERROR);
        let placed = |item: &Found| format!("{}:{}: {}", item.path, item.line, item.message);
        let error = unplaced()
            .filter(|error| of_c(error))
            .or_else(|| error.map(placed))
            .or_else(unplaced);
        let failure = (found.is_empty() && !output.status.success()).then(|| {
            unplaced().unwrap_or_else(|| {
                if stderr.contains(STACK_DUMP) {
                    "clang-tidy crashed on it".to_owned()
                } else {
                    super::reason(output)
                }
            })
        });
        Run {
            main: rel.to_owned(),
            found,
            stderr,
            error,
            failure,
            partial: false,
        }
    }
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

fn of_c(error: &str) -> bool {
    error.contains("-std=") && error.contains("not allowed with 'C++'")
}

fn lacks_definition(found: &Found) -> bool {
    matches!(
        &*found.rule,
        "clang-tidy/clang-diagnostic-undefined-internal"
            | "clang-tidy/clang-diagnostic-undefined-inline"
    )
}

#[derive(serde::Deserialize)]
struct Compiled {
    directory: PathBuf,
    file: PathBuf,
}

#[derive(Default)]
struct Listing {
    files: BTreeMap<PathBuf, PathBuf>,
    folders: BTreeSet<PathBuf>,
}

fn listing(database: &Path) -> Listing {
    let text = std::fs::read(database.join("compile_commands.json")).unwrap_or_default();
    let entries: Vec<Compiled> = serde_json::from_slice(&text).unwrap_or_default();
    let mut listing = Listing::default();
    for entry in entries {
        let folder = cleaned(&database.join(entry.directory));
        let file = cleaned(&folder.join(entry.file));
        _ = listing.folders.insert(folder.clone());
        _ = listing.files.entry(file).or_insert(folder);
    }
    listing
}

fn printed_path(folders: &[PathBuf], printed: &str) -> PathBuf {
    let mut places = folders.iter().map(|folder| opened(&folder.join(printed)));
    let first = places.next().unwrap_or_else(|| PathBuf::from(printed));
    if first.is_file() {
        return first;
    }
    places.find(|place| place.is_file()).unwrap_or(first)
}

const CUDA_MISSING: &str = "cannot find CUDA installation";

const NO_CUDA: [&str; 2] = ["--extra-arg=-nocudainc", "--extra-arg=-nocudalib"];

fn is_cuda(rel: &str) -> bool {
    rel.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "cu" | "cuh"))
}

fn included(root: &Path, folders: &[PathBuf], stderr: &str) -> impl Iterator<Item = String> {
    stderr
        .lines()
        .filter_map(header)
        .map(|header| crate::engine::relative(root, &printed_path(folders, &header)))
}

fn header(line: &str) -> Option<String> {
    let escaped = line
        .strip_prefix('.')?
        .trim_start_matches('.')
        .strip_prefix(' ')?;
    Some(unescaped(escaped))
}

fn unescaped(printed: &str) -> String {
    let mut chars = printed.chars().peekable();
    let mut path = String::with_capacity(printed.len());
    while let Some(c) = chars.next() {
        let escaped = chars.next_if(|next| c == '\\' && matches!(next, '\\' | '"' | '$'));
        path.push(escaped.unwrap_or(c));
    }
    path
}

fn finding(root: &Path, folders: &[PathBuf], line: &str) -> Option<Found> {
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
        path: crate::engine::relative(root, &printed_path(folders, text(1))),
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
