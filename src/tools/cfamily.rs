use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use anyhow::{Result, bail};
use rasp_cfamily::safe::Failure;
use rasp_cfamily::tool::Outcome;

use twox_hash::XxHash3_128;

use super::managed::{Archive, Asset, Tool};
use super::tool_key::Key;
use super::{FileFailure, Found, run_bounded, run_tool};
use crate::cache::{Lookup, ResultCache};
use crate::child::Stopped;
#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CppLint {
    compile_commands: Option<String>,
    checks: Option<String>,
}
use crate::diagnostic::{Diagnostic, Severity};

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
        r"^(.+?):(\d+):(\d+): (warning|error): (.*) \[([^\]]+?)(,-warnings-as-errors)?\]$",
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

fn unreadable_config(root: &Path, stderr: &str) -> Option<String> {
    let config = stderr
        .lines()
        .find_map(|line| line.strip_prefix("Error parsing "))?
        .rsplit_once(": ")?
        .0;
    let detail = stderr
        .lines()
        .filter_map(|line| line.strip_prefix(config))
        .find_map(|rest| rest.split_once("error: "))
        .map_or("it is not a valid configuration", |(_, message)| {
            message.trim()
        });
    let shown = crate::engine::relative(root, Path::new(config));
    Some(format!("{shown} could not be read: {detail}"))
}

fn has_config(folder: &Path) -> bool {
    folder
        .ancestors()
        .any(|dir| dir.join(".clang-tidy").is_file() || dir.join("_clang-tidy").is_file())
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

pub(crate) fn tidy_args(root: &Path, options: &CppLint) -> Result<(Vec<String>, bool)> {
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
    Ok((args, database.is_some()))
}

fn file_tail(file: &Path, tail: &[String], language: Option<&str>) -> Vec<String> {
    let mut args = tail.to_vec();
    if tail.is_empty() {
        return args;
    }
    if let Some(language) = language {
        args.extend(["-x".to_owned(), language.to_owned()]);
    }
    if is_cuda(file) {
        args.extend(["-nogpulib", "-Wno-pragma-once-outside-header"].map(str::to_owned));
    }
    args
}

fn is_cuda(file: &Path) -> bool {
    file.extension()
        .is_some_and(|extension| extension == "cu" || extension == "cuh")
}

fn is_part(file: &Path) -> bool {
    file.extension().is_some_and(|extension| extension == "h++")
}

const AS_CPP: Option<&str> = Some("c++-header");

struct Readings {
    first: Option<&'static str>,
    second: Option<&'static str>,
    after_errors: bool,
}

impl Readings {
    const fn only(first: Option<&'static str>) -> Self {
        Self {
            first,
            second: None,
            after_errors: false,
        }
    }

    fn of(file: &Path) -> Self {
        let extension = file.extension().and_then(std::ffi::OsStr::to_str);
        match extension {
            Some("cuh") => Self::only(Some("cuda")),
            Some("h++") => Self::only(AS_CPP),
            Some("h") => {
                let looks = looks_like(file);
                let is_cpp = looks == Looks::Cpp;
                Self {
                    first: AS_CPP.filter(|_| is_cpp),
                    second: AS_CPP.filter(|_| !is_cpp),
                    after_errors: looks != Looks::C,
                }
            }
            _ => Self::only(None),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Looks {
    C,
    MaybeCpp,
    Cpp,
}

fn looks_like(file: &Path) -> Looks {
    let has_twin = |extensions: &[&str]| {
        extensions
            .iter()
            .any(|extension| file.with_extension(extension).is_file())
    };
    if has_twin(&["c"]) {
        return Looks::C;
    }
    let text = std::fs::read(file).unwrap_or_default();
    match reads_as(&String::from_utf8_lossy(&text)) {
        None => Looks::C,
        Some(_) if has_twin(&["cc", "cpp", "cxx", "c++"]) => Looks::Cpp,
        Some(looks) => looks,
    }
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static COMMENT_OR_STRING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#"(?s)"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|/\*.*?\*/|//[^\n]*"#)
        .expect("valid comment pattern")
});

fn without_comments(text: &str) -> std::borrow::Cow<'_, str> {
    COMMENT_OR_STRING.replace_all(text, |found: &regex::Captures<'_>| match &found[0] {
        "\"C\"" => "\"C\"",
        comment if comment.starts_with('/') => " ",
        _ => "\"\"",
    })
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static CPP_ONLY: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r#"^\s*(?:namespace(?:\s+\w|\s*\{|\s*$)|template\s*<|class\s+\w|using\s+\w|(?:public|private|protected)\s*:|extern\s+"C")|\bstd::|\benum\s+(?:class|struct)\b"#,
    )
    .expect("valid C++ pattern")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static MAYBE_CPP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"^\s*#\s*include\s*<[a-z_]+>|\b(?:constexpr|explicit|noexcept|nullptr|virtual)\b",
    )
    .expect("valid pattern of what C and C++ share")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static C_LINKAGE_MACRO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?:_BEGIN_DECLS|BEGIN_C(?:_?DECLS)?|EXTERN_C_BEGIN)\b")
        .expect("valid C linkage pattern")
});

fn reads_as(text: &str) -> Option<Looks> {
    let code = without_comments(text.trim_start_matches('\u{feff}'));
    if C_LINKAGE_MACRO.is_match(&code) {
        return None;
    }
    let names_cpp = |line: &str| line.contains("cplusplus") || line.contains("c_plusplus");
    let mut conditions = Vec::new();
    let mut looks = Looks::C;
    for line in code.lines() {
        let directive = line
            .trim_start()
            .strip_prefix('#')
            .map_or("", str::trim_start);
        if directive.starts_with("if") {
            conditions.push(names_cpp(directive));
        } else if directive.starts_with("el") {
            if let Some(branch) = conditions.last_mut() {
                *branch = true;
            }
        } else if directive.starts_with("endif") {
            _ = conditions.pop();
        } else if conditions.contains(&true) {
            if line.contains("extern \"C\"") && names_cpp(&code) {
                return None;
            }
        } else if CPP_ONLY.is_match(line) {
            looks = Looks::Cpp;
        } else if looks == Looks::C && MAYBE_CPP.is_match(line) {
            looks = Looks::MaybeCpp;
        }
    }
    Some(looks)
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

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &CppLint,
    cache: bool,
) -> Result<super::lint_cache::Linted> {
    let (base, database) = tidy_args(root, options)?;
    let mut tail = Vec::new();
    if !database {
        tail.push("--".to_owned());
        if let Some(sdk) = sysroot() {
            tail.extend(["-isysroot".to_owned(), sdk.to_owned()]);
        }
    }
    let results = if cache {
        open_cache(root, files, options, &base)
    } else {
        ResultCache::off()
    };
    let merged = Merged::default();
    let failures = if results.enabled() {
        lint_cached(root, files, &base, &tail, &results, &merged)?
    } else {
        bounded(files.iter().enumerate().collect(), |(at, file)| {
            let rel = crate::engine::relative(root, file);
            let checked = check(root, file, &rel, &base, &tail, &[])?;
            merged.add(at, checked.run.found);
            Ok(checked.run.failure.or(checked.incomplete))
        })?
    };
    let mut linted = super::lint_cache::Linted::from(merged.into_found());
    linted.failed = one_for_cuda(failures.into_iter().flatten().collect());
    Ok(linted)
}

fn one_for_cuda(mut failures: Vec<FileFailure>) -> Vec<FileFailure> {
    failures.sort_by(|a, b| (&a.path, &a.reason).cmp(&(&b.path, &b.reason)));
    let is_cuda = |failure: &FileFailure| failure.reason == WITHOUT_CUDA;
    let more = failures.iter().filter(|failure| is_cuda(failure)).count();
    let mut is_first = true;
    failures.retain_mut(|failure| {
        if !is_cuda(failure) || more < 2 {
            return true;
        }
        if is_first {
            let others = crate::style::plural(more - 1, "more file");
            failure.path = format!("{} and {others}", failure.path);
        }
        std::mem::take(&mut is_first)
    });
    failures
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
    incomplete: Option<String>,
}

fn lint_cached(
    root: &Path,
    files: &[PathBuf],
    base: &[String],
    tail: &[String],
    results: &ResultCache,
    merged: &Merged,
) -> Result<Vec<Option<FileFailure>>> {
    let stamps = Stamps::default();
    let mut misses = Vec::new();
    let mut known = Vec::new();
    for (at, file) in files.iter().enumerate() {
        let rel = crate::engine::relative(root, file);
        match results.lookup(file, &rel, |cached: &Cached| {
            stamps.digest(&cached.deps, &cached.bases, &cached.missing) == cached.digest
        }) {
            Lookup::Hit(cached) => {
                merged.add(at, cached.found);
                known.push(
                    cached
                        .incomplete
                        .map(|reason| failure_of(&rel, reason, false)),
                );
            }
            Lookup::Miss(pending) => misses.push((
                at,
                file,
                rel,
                pending.map(|mut pending| {
                    pending.release_bytes();
                    pending
                }),
            )),
        }
    }
    let extra = ["--extra-arg=-H".to_owned(), "--extra-arg=-v".to_owned()];
    let failures = bounded(misses, |(at, file, rel, pending)| {
        let Checked {
            run,
            missing,
            incomplete,
        } = check(root, file, &rel, base, tail, &extra)?;
        if run.failure.is_some() {
            merged.add(at, run.found);
            return Ok(run.failure);
        }
        let found = match (
            pending.filter(|_| !run.needs_cuda),
            watched(&run.stderr, &root.join(&rel)),
        ) {
            (Some(pending), Some((deps, bases))) => {
                let digest = stamps.digest(&deps, &bases, &missing);
                let cached = Cached {
                    found: run.found,
                    deps,
                    bases,
                    missing,
                    digest,
                    incomplete: incomplete.as_ref().map(|failure| failure.reason.clone()),
                };
                results.store(pending, &cached);
                cached.found
            }
            _ => run.found,
        };
        merged.add(at, found);
        Ok(incomplete)
    })?;
    drop(results.save());
    known.extend(failures);
    Ok(known)
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static COMPILATION_DIR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#""-fdebug-compilation-dir=([^"]*)""#)
        .expect("valid compilation dir pattern")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static NOT_FOUND: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new("^'(.+?)' file not found").expect("valid missing include pattern")
});

fn watched(stderr: &str, main: &Path) -> Option<(Vec<PathBuf>, Vec<PathBuf>)> {
    let dir = PathBuf::from(COMPILATION_DIR.captures(stderr)?.get(1)?.as_str());
    let mut bases = BTreeSet::new();
    let mut deps = vec![main.to_path_buf()];
    let mut listing = false;
    for line in stderr.lines() {
        if let Some(header) = line
            .strip_prefix('.')
            .map(|rest| rest.trim_start_matches('.'))
            .and_then(|rest| rest.strip_prefix(' '))
        {
            deps.push(dir.join(header));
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

const COMPILE_ERROR: &str = "clang-tidy/clang-diagnostic-error";
const MISSING_CODE: [&str; 3] = [
    COMPILE_ERROR,
    "clang-tidy/clang-diagnostic-implicit-function-declaration",
    "clang-tidy/clang-diagnostic-implicit-int",
];
const AFTER_MISSING_CODE: [&str; 3] = [
    "clang-tidy/clang-diagnostic-int-conversion",
    "clang-tidy/clang-diagnostic-incompatible-pointer-types",
    "clang-tidy/clang-diagnostic-incompatible-function-pointer-types",
];
const WITHOUT_CUDA: &str = "CUDA is not installed, so compile errors in CUDA code cannot be told from missing headers; install the CUDA toolkit or put its `ptxas` on PATH";
const NO_CUDA: &str = "error: cannot find CUDA installation;";

type CompileError = (String, usize, usize, String);

#[derive(Default)]
struct Run {
    found: Vec<Found>,
    errors: BTreeSet<CompileError>,
    needs_cuda: bool,
    stderr: String,
    failure: Option<FileFailure>,
    refused: bool,
    compiler_errors: BTreeSet<CompileError>,
}

impl Run {
    fn failed(stderr: String, failure: FileFailure) -> Self {
        Self {
            stderr,
            failure: Some(failure),
            ..Self::default()
        }
    }

    fn is_better_than(&self, other: &Self) -> bool {
        self.errors.len() < other.errors.len() && self.errors.is_subset(&other.errors)
    }

    fn is_c_of(&self, cpp: &Self) -> bool {
        let found = cpp.missing();
        let needs_cpp = self.missing().iter().any(|name| !found.contains(name))
            || self.includes_a_cpp_library();
        !needs_cpp
            && (cpp.errors.len() >= self.errors.len()
                || !cpp.compiler_errors.is_subset(&self.compiler_errors))
    }

    fn includes_a_cpp_library(&self) -> bool {
        self.errors.iter().any(|(path, _, _, message)| {
            message == "unknown type name 'namespace'" && Path::new(path).is_absolute()
        })
    }

    fn missing(&self) -> Vec<String> {
        self.errors
            .iter()
            .filter_map(|(.., message)| NOT_FOUND.captures(message)?.get(1))
            .map(|name| name.as_str().to_owned())
            .collect()
    }

    fn drop_errors(&mut self) {
        self.found.retain(|item| {
            !is_one_of(item, &MISSING_CODE) && !is_one_of(item, &AFTER_MISSING_CODE)
        });
    }
}

fn is_one_of(item: &Found, errors: &[&str]) -> bool {
    item.severity == Severity::Error && errors.contains(&item.rule.as_str())
}

fn spot(item: &Found) -> CompileError {
    (
        item.path.clone(),
        item.line,
        item.column,
        item.message.clone(),
    )
}

struct Checked {
    run: Run,
    missing: Vec<String>,
    incomplete: Option<FileFailure>,
}

fn failure_of(rel: &str, reason: String, stopped: bool) -> FileFailure {
    FileFailure {
        tool: CLANG_TIDY.name,
        path: rel.to_owned(),
        reason,
        stopped,
    }
}

fn check(
    root: &Path,
    file: &Path,
    rel: &str,
    base: &[String],
    tail: &[String],
    extra: &[String],
) -> Result<Checked> {
    let readings = if tail.is_empty() {
        Readings::only(None)
    } else {
        Readings::of(file)
    };
    let tidied = |language| tidy(root, rel, base, &file_tail(file, tail, language), extra);
    let mut run = tidied(readings.first)?;
    let mut missing = run.missing();
    let is_header = !tail.is_empty() && file.extension().is_some_and(|extension| extension == "h");
    if is_header && (run.refused || (readings.after_errors && !run.errors.is_empty())) {
        let mut second = tidied(readings.second)?;
        missing.extend(second.missing());
        let is_kept = if run.refused || second.refused {
            !second.refused
        } else if second.failure.is_some() {
            false
        } else if readings.second.is_some() {
            !run.is_c_of(&second)
        } else {
            second.is_better_than(&run)
        };
        if is_kept {
            std::mem::swap(&mut run, &mut second);
        } else if readings.second.is_some() && !second.refused && run.failure.is_none() {
            run.failure = second.failure.take();
        }
        run.stderr.push_str(&second.stderr);
    }
    let error = run
        .errors
        .iter()
        .min_by_key(|(_, line, column, _)| (line, column));
    let incomplete = error.and_then(|(.., message)| {
        if run.needs_cuda {
            return Some(WITHOUT_CUDA.to_owned());
        }
        (!tail.is_empty() && is_part(file))
            .then(|| format!("it does not compile without the file that includes it: {message}"))
    });
    if incomplete.is_some() {
        run.drop_errors();
    }
    Ok(Checked {
        run,
        missing,
        incomplete: incomplete.map(|reason| failure_of(rel, reason, false)),
    })
}

fn tidy(root: &Path, rel: &str, base: &[String], tail: &[String], extra: &[String]) -> Result<Run> {
    let mut args = base.to_vec();
    if let Some(config) = root.join(rel).parent().and_then(config_without_removed_key) {
        args.push(format!("--config={config}"));
    }
    let has_checks = args.iter().any(|arg| arg.starts_with("--checks="))
        || root.join(rel).parent().is_some_and(has_config);
    if !has_checks {
        args.push(format!("--checks={DEFAULT_CHECKS}"));
    }
    args.extend_from_slice(extra);
    args.push(super::argument(rel));
    args.extend_from_slice(tail);
    let output = match run_tool(
        &CLANG_TIDY,
        &args,
        None,
        Some(root),
        crate::child::Limits::per_file(1),
    ) {
        Ok(output) => output,
        Err(error) => {
            let stopped = error.downcast::<Stopped>()?;
            let failure = failure_of(rel, stopped.to_string(), true);
            return Ok(Run::failed(String::new(), failure));
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if let Some(reason) = unreadable_config(root, &stderr) {
        return Ok(Run::failed(stderr, failure_of(rel, reason, false)));
    }
    let needs_cuda = stdout.lines().any(|line| line.starts_with(NO_CUDA));
    let mut found = Vec::new();
    let mut errors = BTreeSet::new();
    let mut compiler_errors = BTreeSet::new();
    for line in stdout.lines() {
        let Some(caps) = DIAGNOSTIC.captures(line) else {
            continue;
        };
        let number = |i: usize| {
            caps.get(i)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1)
        };
        let (line, column) = (number(2), number(3));
        let mut file = PathBuf::new();
        for part in root
            .join(caps.get(1).map_or("", |m| m.as_str()))
            .components()
        {
            match part {
                std::path::Component::ParentDir => _ = file.pop(),
                std::path::Component::CurDir => {}
                part => file.push(part),
            }
        }
        let severity = if caps.get(4).is_some_and(|m| m.as_str() == "error") {
            Severity::Error
        } else {
            Severity::Warn
        };
        let path = crate::engine::relative(root, &file);
        let message = caps.get(5).map_or("", |m| m.as_str()).to_owned();
        if severity == Severity::Error && caps.get(7).is_none() {
            _ = compiler_errors.insert((path.clone(), line, column, message.clone()));
        }
        found.push(Found {
            rule: format!("clang-tidy/{}", caps.get(6).map_or("", |m| m.as_str())),
            severity,
            path,
            line,
            column,
            end_line: line,
            end_column: column,
            message,
            fixes: Vec::new(),
        });
        errors.extend(
            found
                .last()
                .filter(|item| is_one_of(item, &MISSING_CODE))
                .map(spot),
        );
    }
    let error = stdout
        .lines()
        .chain(stderr.lines())
        .filter(|line| !line.starts_with(NO_CUDA))
        .find_map(|line| line.strip_prefix("error: "));
    let failed = !output.status.success() && (error.is_some() || !needs_cuda);
    let reason = (found.is_empty() && failed).then(|| {
        error.map_or_else(
            || super::reason(&output),
            |error| {
                error
                    .trim_end_matches(" [clang-diagnostic-error]")
                    .to_owned()
            },
        )
    });
    let refused = stdout.lines().chain(stderr.lines()).any(|line| {
        line.starts_with("error: invalid argument") && line.contains(" not allowed with 'C")
    });
    Ok(Run {
        found,
        errors,
        needs_cuda,
        stderr,
        failure: reason.map(|reason| failure_of(rel, reason, false)),
        refused,
        compiler_errors,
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

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let limits = crate::child::Limits::per_file(1);
    let formatted = rasp_cfamily::safe::format(
        path,
        text,
        rasp_cfamily::budget::Limits {
            time: limits.time,
            memory: limits.memory,
            stack: None,
        },
    );
    match formatted {
        Ok(Outcome::Formatted(output)) => Ok(output),
        Ok(Outcome::Ignored) => Ok(text.to_owned()),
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
    use super::{
        Found, Looks, Merged, Readings, Severity, is_c_family, is_include_fragment, reads_as,
    };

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

    #[test]
    fn headers_get_the_languages_that_can_hold_them() {
        let dir = tempfile::tempdir().unwrap();
        for twin in ["vec.hpp", "table.c", "table.cpp", "size.cpp", "api.cpp"] {
            std::fs::write(dir.path().join(twin), "").unwrap();
        }
        let guarded = "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint size(void);\n";
        for (header, text) in [
            ("vec.h", "int size(void);\n"),
            ("alone.h", "namespace a {}\n"),
            ("table.h", "namespace a {}\n"),
            ("maybe.h", "struct a { int explicit; };\n"),
            ("api.h", guarded),
        ] {
            std::fs::write(dir.path().join(header), text).unwrap();
        }
        let (cpp, cuda) = (Some("c++-header"), Some("cuda"));
        for (file, first, second, after_errors) in [
            ("vec.h++", cpp, None, false),
            ("vec.cuh", cuda, None, false),
            ("vec.hpp", None, None, false),
            ("table.c", None, None, false),
            ("vec.h", None, cpp, false),
            ("alone.h", cpp, None, true),
            ("table.h", None, cpp, false),
            ("size.h", cpp, None, true),
            ("maybe.h", None, cpp, true),
            ("api.h", None, cpp, false),
        ] {
            let readings = Readings::of(&dir.path().join(file));
            assert_eq!(
                (readings.first, readings.second, readings.after_errors),
                (first, second, after_errors),
                "{file}"
            );
        }
    }

    #[test]
    fn headers_are_read_as_cpp_only_when_c_cannot_be() {
        for text in [
            "namespace demo {\n}\n",
            "template <typename T> T twice(T v);\n",
            "struct Point {\npublic:\n  int x;\n};\n",
            "int size(const std::string &s);\n",
            "\u{feff}namespace demo {}\n",
            "#define ANY \"*/*\"\nnamespace demo {}\n",
            "#define BEGIN_CLASS_MAP(x)\nnamespace demo {}\n",
            "enum class Color { Red };\n",
            "int explicit;\nnamespace demo {}\n",
        ] {
            assert_eq!(reads_as(text), Some(Looks::Cpp), "{text}");
        }
        for text in [
            "#include <stdint.h>\nint size(void);\n",
            "static const char *const kind = \"std::string\";\n",
            "\u{feff}#ifdef __cplusplus\nextern \"C\" {\n#endif\nint size(void);\n",
            "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint size(void);\n",
            "#define ANY \"*/*\"\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n/* a */\nint size(void);\n",
            "#if defined(__cplusplus)\n#define API extern \"C\"\n#endif\nclass Name;\n",
            "#if defined(c_plusplus) || defined(cplusplus)\nextern \"C\" {\n#endif\nclass Name;\n",
            "G_BEGIN_DECLS\nclass Name;\nG_END_DECLS\n",
            "BEGIN_C_DECLS\nclass Name;\nEND_C_DECLS\n",
            "__BEGIN_CDECLS\nclass Name;\n__END_CDECLS\n",
            "int go(int namespace) {\n  namespace = 1;\n}\n",
            "/*\nclass of service, see std::string\n*/\nint size(void);\n",
            "#if defined(__cplusplus)\n#if __cplusplus > 201100L\nnamespace demo {\n#endif\n#endif\n",
            "#ifndef A_H\n#if defined(_WIN32)\nint a;\n#elif defined(__cplusplus)\n#include <thread>\n#endif\n#endif\n",
            "#if IMPL == IMPL_C\nint a;\n#elif IMPL == IMPL_CPP\n#include <atomic>\n#else\nnamespace a {}\n#endif\n",
        ] {
            assert!(matches!(reads_as(text), None | Some(Looks::C)), "{text}");
        }
        for text in [
            "#include <vector>\nint size(void);\n",
            "constexpr int size = 1;\n",
            "struct a { int virtual; };\n",
        ] {
            assert_eq!(reads_as(text), Some(Looks::MaybeCpp), "{text}");
        }
    }
}
