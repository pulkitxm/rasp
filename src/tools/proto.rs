use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result, anyhow, bail};
use etcetera::BaseStrategy as _;
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::needed::{is_below, left_out};
use super::{FileFailure, Found, run_tool_with};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;

pub(crate) static BUF: Tool = Tool {
    name: "buf",
    version: "1.76.0",
    env: "RASP_BUF",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Linux-x86_64",
            sha256: "a5207dc47826c273d84ce310b803e802c44d5de7d00e999ab3f240905696a0b8",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Linux-aarch64",
            sha256: "fdb1d5ab6aedbc5b87974e6266ac45c34335fc68675682809871185d0df8ed49",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Darwin-x86_64",
            sha256: "53ebb24b13a1d9073c1b0880d4becf506409188d5a7292c1b093c5fc51e2c4a6",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Darwin-arm64",
            sha256: "e911a56bc976944429e4435e754a7bcd2431354e797be622eeed891611f2664c",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Windows-x86_64.exe",
            sha256: "afa9d3ec29d0cfe48b6e93470b77391fe2416c24ed6428a39840fe55f1361a74",
            archive: Archive::Raw,
            member: "",
        },
    ],
};

pub(crate) fn is_proto(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "proto")
}

fn run(
    args: &[String],
    stdin: Option<&str>,
    dir: Option<&Path>,
    limits: crate::child::Limits,
) -> Result<Output> {
    static SETTINGS: OnceLock<Vec<(&str, PathBuf)>> = OnceLock::new();
    let binary = BUF.binary()?;
    let settings: Vec<(&str, &Path)> = SETTINGS
        .get_or_init(|| settings(&binary))
        .iter()
        .map(|(name, value)| (*name, value.as_path()))
        .collect();
    run_tool_with(&BUF, args, &settings, stdin, dir, limits)
}

fn settings(binary: &Path) -> Vec<(&'static str, PathBuf)> {
    let own = || own_folder().and_then(|folder| std::path::absolute(folder).ok());
    let mut settings = Vec::new();
    let mut path: Vec<PathBuf> = std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .collect();
    let diff = format!("diff{}", std::env::consts::EXE_SUFFIX);
    if !path.iter().any(|dir| dir.join(&diff).is_file())
        && let Some(folder) = own().map(|own| own.join("path"))
        && stand_in(binary, &folder, &diff).is_ok()
    {
        path.push(folder);
        settings.extend(std::env::join_paths(path).map(|path| ("PATH", path.into())));
    }
    if std::env::var_os("BUF_CACHE_DIR").is_none_or(|dir| dir.is_empty()) {
        let cache = etcetera::choose_base_strategy()
            .ok()
            .map(|base| base.cache_dir().join("buf"))
            .filter(|dir| dir.join("v3").is_dir() || writable(dir))
            .or_else(|| own().map(|own| own.join("cache")));
        settings.extend(cache.map(|cache| ("BUF_CACHE_DIR", cache)));
    }
    settings
}

fn own_folder() -> Option<PathBuf> {
    let installed = BUF.installed_path().ok();
    let beside = installed.as_deref().and_then(Path::parent);
    let cached = crate::cache::base_dir(Path::new("."))
        .and_then(|results| Some(results.parent()?.join(format!("buf-{}", BUF.version))));
    beside
        .map(Path::to_path_buf)
        .into_iter()
        .chain(cached)
        .find(|dir| writable(dir))
}

fn stand_in(binary: &Path, folder: &Path, name: &str) -> std::io::Result<()> {
    let target = folder.join(name);
    if target.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    let binary = binary.canonicalize()?;
    if std::fs::hard_link(&binary, &target).is_ok() || target.is_file() {
        return Ok(());
    }
    let staging = tempfile::tempdir_in(folder)?;
    let copy = staging.path().join(name);
    _ = std::fs::copy(binary, &copy)?;
    std::fs::rename(copy, target)
}

fn writable(dir: &Path) -> bool {
    std::fs::create_dir_all(dir).is_ok() && tempfile::tempfile_in(dir).is_ok()
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let name = path.file_name().context("proto file has no name")?;
    let args = [
        "format".to_owned(),
        format!("--stdin-filepath={}", name.to_string_lossy()),
    ];
    let output = run(
        &args,
        Some(text),
        path.parent(),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    complete(text, String::from_utf8(output.stdout)?)
}

const BATCH: usize = 256;
const ROUNDS: usize = 4;

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    files.par_chunks(BATCH).flat_map(format_batch).collect()
}

fn format_batch(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    let formatted = format_together(files).unwrap_or_default();
    files
        .par_iter()
        .enumerate()
        .map(|(index, (path, text))| {
            formatted
                .get(&index)
                .map_or_else(|| format(path, text), |after| complete(text, after.clone()))
        })
        .collect()
}

fn format_together(files: &[(&Path, &str)]) -> Result<HashMap<usize, String>> {
    let dir = tempfile::tempdir()?;
    let target = |index: usize| dir.path().join(format!("{index}.proto"));
    let mut left: BTreeSet<usize> = (0..files.len()).collect();
    for (index, (_, text)) in files.iter().enumerate() {
        std::fs::write(target(index), text)?;
    }
    for _ in 0..ROUNDS {
        if left.len() < 2 {
            break;
        }
        let output = run(
            &["format", "--write", "."].map(str::to_owned),
            None,
            Some(dir.path()),
            crate::child::Limits::per_batch(left.len()),
        )?;
        if output.status.success() {
            return left
                .into_iter()
                .map(|index| Ok((index, std::fs::read_to_string(target(index))?)))
                .collect();
        }
        let reason = String::from_utf8_lossy(&output.stderr);
        let broken: BTreeSet<usize> = reason.lines().filter_map(broken_file).collect();
        if broken.is_disjoint(&left) {
            bail!("{}", super::reason(&output));
        }
        for index in broken {
            _ = left.remove(&index);
            std::fs::remove_file(target(index))?;
        }
    }
    Ok(HashMap::new())
}

fn broken_file(line: &str) -> Option<usize> {
    let (name, _) = line.trim_start_matches("Failure: ").split_once(".proto:")?;
    name.parse().ok()
}

fn complete(text: &str, formatted: String) -> Result<String> {
    if let Some(word) = lost_word(text, &formatted) {
        bail!("buf format would drop `{word}`");
    }
    Ok(formatted)
}

fn lost_word<'text>(before: &'text str, after: &'text str) -> Option<&'text str> {
    let words = |text| str::split(text, |c: char| !c.is_alphanumeric() && c != '_');
    let mut kept: HashMap<&str, usize> = HashMap::new();
    for word in words(after) {
        *kept.entry(word).or_default() += 1;
    }
    words(before).filter(|word| !word.is_empty()).find(|word| {
        kept.get_mut(word)
            .and_then(|count| count.checked_sub(1).map(|left| *count = left))
            .is_none()
    })
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Module {
    dir: PathBuf,
    build_adds_imports: bool,
}

const BUILD_FILES: [&str; 4] = ["pom.xml", "build.gradle", "build.gradle.kts", "build.sbt"];

fn configured<'file>(root: &Path, file: &'file Path) -> Option<&'file Path> {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("buf.yaml").is_file() || dir.join("buf.work.yaml").is_file())
}

fn module(root: &Path, file: &Path) -> Module {
    let configured = configured(root, file);
    Module {
        dir: configured.map_or_else(|| source_folder(root, file), Path::to_path_buf),
        build_adds_imports: configured.is_none() && has_build_file(root, file),
    }
}

fn has_build_file(root: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .any(|dir| BUILD_FILES.iter().any(|name| dir.join(name).is_file()))
}

fn source_folder(root: &Path, file: &Path) -> PathBuf {
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| compile(r"(?m)^\s*package\s+([\w.]+)\s*;"));
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let first = |pattern: &Regex| Some(pattern.captures(&text)?.get(1)?.as_str().to_owned());
    let dir = file.parent().unwrap_or(root);
    let below_package = first(&PACKAGE).and_then(|package| {
        let folders: PathBuf = package.split('.').collect();
        dir.ends_with(&folders)
            .then(|| dir.ancestors().nth(folders.components().count()))?
    });
    let below_source_set = dir.ancestors().find(|dir| {
        dir.ancestors()
            .nth(2)
            .is_some_and(|sources| sources.ends_with("src"))
    });
    let imports: Vec<&str> = imports(&text).collect();
    [Some(dir), Some(root), below_source_set, below_package]
        .into_iter()
        .flatten()
        .filter(|dir| dir.starts_with(root))
        .max_by_key(|dir| {
            imports
                .iter()
                .filter(|import| dir.join(import).is_file())
                .count()
        })
        .unwrap_or(root)
        .to_path_buf()
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

#[derive(Deserialize)]
struct Annotation {
    path: String,
    start_line: usize,
    start_column: usize,
    end_line: usize,
    end_column: usize,
    #[serde(rename = "type")]
    kind: String,
    message: String,
}

const NO_TARGET: &str = "no .proto files were targeted";

fn extends(text: &str) -> bool {
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix("extend")
            .is_some_and(|rest| rest.starts_with(char::is_whitespace) || rest.is_empty())
            || line.contains("{ extend ")
            || line.contains("; extend ")
            || line.contains("*/ extend ")
    })
}

fn stands_without_imports(message: &str, text: &str) -> bool {
    const STARTS: [&str; 6] = [
        "unexpected ",
        "encountered unmatched ",
        "syntax error",
        "enum type must define at least one value",
        "first value of open enum must be zero",
        "use of reserved ",
    ];
    STARTS.iter().any(|start| message.starts_with(start))
        || (message.starts_with("expected ") && !message.contains(" type"))
        || message.ends_with(" declared multiple times")
        || message == "field number out of range"
        || (message.ends_with(" used more than once") && !extends(text))
}

const NO_IMPORT: &str = "imported file does not exist";
const OUT_OF_REACH: [(&str, &str); 2] = [
    (
        "remote is unavailable",
        "waiting for modules from a buf registry that is not reachable",
    ),
    (
        "is a MessageSet",
        "in a module with a MessageSet, which buf cannot read",
    ),
];

fn out_of_reach(reason: &str) -> Option<&'static str> {
    OUT_OF_REACH
        .iter()
        .find(|(said, _)| reason.contains(said))
        .map(|(_, why)| *why)
}

#[derive(Deserialize)]
struct Settings {
    version: String,
    #[serde(default)]
    modules: Vec<ModuleSettings>,
    #[serde(default)]
    build: Build,
}

#[derive(Default, Deserialize)]
struct Build {
    #[serde(default)]
    excludes: Vec<String>,
}

#[derive(Deserialize)]
struct ModuleSettings {
    #[serde(default)]
    path: String,
    #[serde(default)]
    includes: Vec<String>,
    #[serde(default)]
    excludes: Vec<String>,
}

impl Settings {
    fn read(dir: &Path) -> Option<Self> {
        let is_inside_another = dir
            .ancestors()
            .skip(1)
            .any(|dir| dir.join("buf.yaml").exists());
        if is_inside_another || dir.join("buf.work.yaml").exists() {
            return None;
        }
        serde_yaml_ng::from_str(&crate::engine::read_text(dir.join("buf.yaml")).ok()?).ok()
    }

    fn leaves_out(&self, path: &str) -> bool {
        let holds = |folders: &[String]| folders.iter().any(|folder| is_below(path, folder));
        match self.version.as_str() {
            "v1" => holds(&self.build.excludes),
            "v2" => {
                !self.modules.is_empty()
                    && !self.modules.iter().any(|module| {
                        is_below(path, &module.path)
                            && !holds(&module.excludes)
                            && (module.includes.is_empty() || holds(&module.includes))
                    })
            }
            _ => false,
        }
    }
}

pub(super) const LEFT_OUT: &str = "left out by buf.yaml";

struct Scope<'a> {
    needed: Vec<&'a PathBuf>,
    excluded: Vec<&'a PathBuf>,
}

fn scopes<'a>(root: &Path, files: &'a [PathBuf]) -> impl Iterator<Item = Scope<'a>> {
    let mut modules: BTreeMap<Option<&Path>, Vec<&PathBuf>> = BTreeMap::new();
    for file in files {
        modules
            .entry(configured(root, file))
            .or_default()
            .push(file);
    }
    modules.into_iter().map(|(dir, files)| {
        let settings = dir.and_then(|dir| Some((dir, Settings::read(dir)?)));
        let (excluded, needed) = files.into_iter().partition(|file| {
            settings.as_ref().is_some_and(|(dir, settings)| {
                settings.leaves_out(&crate::engine::relative(dir, file))
            })
        });
        Scope { needed, excluded }
    })
}

pub(super) fn in_scope(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    scopes(root, files)
        .flat_map(|scope| {
            if scope.needed.is_empty() {
                scope.excluded
            } else {
                scope.needed
            }
        })
        .cloned()
        .collect()
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut modules: BTreeMap<Module, Vec<String>> = BTreeMap::new();
    for file in files {
        modules
            .entry(module(root, file))
            .or_default()
            .push(crate::engine::relative(root, file));
    }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        lint_module(root, &module, &wanted)
    }) {
        let run = run.map_err(|_| anyhow!("buf lint panicked"))??;
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
        linted.skipped.extend(run.skipped);
        linted.unlinted.extend(run.unlinted);
    }
    if let Some(first) = linted.skipped.first() {
        let count = linted.skipped.len();
        super::note(format!(
            "buf did not lint {}, for example {}, which is {}",
            crate::style::plural(count, "file"),
            first.path,
            first.reason
        ));
    }
    if linted.failed.is_empty() {
        let excluded = scopes(root, files).flat_map(|scope| scope.excluded);
        linted.skipped.extend(left_out(root, excluded, LEFT_OUT));
    }
    Ok(linted)
}

type Outcome<T> = std::result::Result<T, String>;

fn annotate(dir: &Path, only: &[String], files: usize) -> Result<Outcome<Vec<Annotation>>> {
    let mut args = vec!["lint".to_owned(), "--error-format=json".to_owned()];
    args.extend(only.iter().map(|file| format!("--path={file}")));
    let run = run(
        &args,
        None,
        Some(dir),
        crate::child::Limits::per_file(files),
    );
    let output = match run {
        Ok(output) => output,
        Err(error) => return Ok(Err(error.downcast::<crate::child::Stopped>()?.to_string())),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() && stdout.trim().is_empty() {
        let reason = super::reason(&output);
        if !only.is_empty() && reason.contains(NO_TARGET) {
            return Ok(Ok(Vec::new()));
        }
        return Ok(Err(reason));
    }
    stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut found: Annotation =
                serde_json::from_str(line).context("buf failed: its report cannot be read")?;
            found.path = crate::engine::relative(dir, &dir.join(&found.path));
            Ok(found)
        })
        .collect::<Result<_>>()
        .map(Ok)
}

fn broken_files(annotations: &[Annotation]) -> BTreeSet<String> {
    annotations
        .iter()
        .filter(|found| found.kind == "COMPILE")
        .map(|found| found.path.clone())
        .collect()
}

fn imports(text: &str) -> impl Iterator<Item = &str> {
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?m)^\s*import\s+(?:public\s+|weak\s+)?["']([^"']+)["']"#));
    IMPORT
        .captures_iter(text)
        .filter_map(|import| Some(import.get(1)?.as_str()))
}

fn broken_import(
    dir: &Path,
    file: &Path,
    broken: &BTreeSet<String>,
    known: &mut HashMap<PathBuf, Option<String>>,
) -> Option<String> {
    if let Some(found) = known.get(file) {
        return found.clone();
    }
    drop(known.insert(file.to_path_buf(), None));
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let found = imports(&text).find_map(|import| {
        let imported = file
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(dir))
            .map(|folder| folder.join(import))
            .find(|imported| imported.is_file())?;
        let name = crate::engine::relative(dir, &imported);
        if broken.contains(&name) {
            Some(name)
        } else {
            broken_import(dir, &imported, broken, known)
        }
    });
    drop(known.insert(file.to_path_buf(), found.clone()));
    found
}

struct Rest {
    unread: Vec<(String, String)>,
    refused: Option<(String, Vec<String>)>,
}

impl From<Vec<(String, String)>> for Rest {
    fn from(unread: Vec<(String, String)>) -> Self {
        Self {
            unread,
            refused: None,
        }
    }
}

fn annotate_rest(dir: &Path, files: &[String], annotations: &mut Vec<Annotation>) -> Result<Rest> {
    loop {
        let broken = broken_files(annotations);
        let mut known = HashMap::new();
        let mut rest = Vec::new();
        let mut unread = Vec::new();
        for file in files.iter().filter(|file| !broken.contains(*file)) {
            match broken_import(dir, &dir.join(file), &broken, &mut known) {
                Some(cause) => unread.push((file.clone(), cause)),
                None => rest.push(file.clone()),
            }
        }
        if rest.is_empty() {
            return Ok(Rest::from(unread));
        }
        let found = match annotate(dir, &rest, rest.len())? {
            Ok(found) => found,
            Err(reason) => {
                return Ok(Rest {
                    unread,
                    refused: Some((reason, rest)),
                });
            }
        };
        let failed = broken_files(&found);
        if let Some(cause) = failed.first().filter(|_| failed.is_subset(&broken)) {
            unread.extend(rest.into_iter().map(|file| (file, cause.clone())));
            return Ok(Rest::from(unread));
        }
        annotations.extend(found);
        if failed.is_empty() {
            return Ok(Rest::from(unread));
        }
    }
}

type Unresolved = BTreeMap<String, usize>;

fn is_certain(dir: &Path, found: &Annotation, unresolved: &Unresolved) -> bool {
    !unresolved.contains_key(&found.path)
        || std::fs::read_to_string(dir.join(&found.path))
            .is_ok_and(|text| stands_without_imports(&found.message, &text))
}

impl Module {
    fn name(&self, root: &Path) -> String {
        Some(crate::engine::relative(root, &self.dir))
            .filter(|folder| !folder.is_empty())
            .unwrap_or_else(|| "the project".to_owned())
    }

    fn unresolved(&self, annotations: &[Annotation]) -> Unresolved {
        annotations
            .iter()
            .filter(|found| self.build_adds_imports && found.message == NO_IMPORT)
            .map(|found| (found.path.clone(), found.start_line))
            .collect()
    }

    fn refuse(&self, root: &Path, files: Vec<String>, reason: String, linted: &mut Linted) {
        if let Some(why) = out_of_reach(&reason) {
            linted
                .skipped
                .extend(files.iter().map(|file| Skipped::new(file, why)));
        } else {
            linted.unlinted.extend(files);
            linted.failed.push(failure(self.name(root), reason));
        }
    }

    fn unread(
        &self,
        root: &Path,
        wanted: &[String],
        (file, cause): (String, String),
        annotations: &[Annotation],
        linted: &mut Linted,
    ) {
        let unresolved = self.unresolved(annotations);
        let needed = crate::engine::relative(root, &self.dir.join(&cause));
        let file = crate::engine::relative(root, &self.dir.join(&file));
        let error = annotations
            .iter()
            .find(|found| found.path == cause && is_certain(&self.dir, found, &unresolved));
        if unresolved.contains_key(&cause) && error.is_none() {
            linted.skipped.push(Skipped::new(
                &file,
                format!("waiting for an import that the build adds to {needed}"),
            ));
        } else if wanted.contains(&needed) {
            linted.skipped.push(Skipped::new(
                &file,
                format!("not reached, because it imports a file with an error ({needed})"),
            ));
        } else if let Some(error) = error {
            linted.failed.push(failure(
                file,
                format!(
                    "it needs {needed}, which has an error in line {}: {}",
                    error.start_line, error.message
                ),
            ));
        }
    }
}

const fn failure(path: String, reason: String) -> FileFailure {
    FileFailure {
        tool: "buf",
        path,
        reason,
    }
}

fn lint_module(root: &Path, module: &Module, wanted: &[String]) -> Result<Linted> {
    let dir = &module.dir;
    let mut linted = Linted::default();
    let mut annotations = match annotate(dir, &[], wanted.len())? {
        Ok(annotations) => annotations,
        Err(reason) => {
            module.refuse(root, wanted.to_vec(), reason, &mut linted);
            return Ok(linted);
        }
    };
    if !broken_files(&annotations).is_empty() {
        let files: Vec<String> = wanted
            .iter()
            .map(|file| crate::engine::relative(dir, &root.join(file)))
            .collect();
        let rest = annotate_rest(dir, &files, &mut annotations)?;
        if let Some((reason, files)) = rest.refused {
            let files = files
                .iter()
                .map(|file| crate::engine::relative(root, &dir.join(file)))
                .collect();
            module.refuse(root, files, reason, &mut linted);
        }
        for unread in rest.unread {
            module.unread(root, wanted, unread, &annotations, &mut linted);
        }
    }
    let unresolved = module.unresolved(&annotations);
    for annotation in &annotations {
        let path = crate::engine::relative(root, &dir.join(&annotation.path));
        if !wanted.contains(&path) || !is_certain(dir, annotation, &unresolved) {
            continue;
        }
        linted.found.push(Found {
            rule: format!("buf/{}", annotation.kind),
            severity: Severity::Error,
            path,
            line: annotation.start_line.max(1),
            column: annotation.start_column.max(1),
            end_line: annotation.end_line.max(1),
            end_column: annotation.end_column.max(1),
            message: annotation.message.clone(),
            fixes: Vec::new(),
        });
    }
    for (path, line) in unresolved {
        let path = crate::engine::relative(root, &dir.join(path));
        if wanted.contains(&path) && linted.found.iter().all(|item| item.path != path) {
            linted.skipped.push(Skipped::new(
                &path,
                format!(
                    "waiting for an import that its build adds (line {line} names a file that is not in {})",
                    module.name(root)
                ),
            ));
        }
    }
    Ok(linted)
}
