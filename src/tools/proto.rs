use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, LazyLock, OnceLock};

use anyhow::{Context as _, Result, anyhow, bail};
use etcetera::BaseStrategy as _;
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::proto_cycles::{Cycles, Imports};
use super::proto_names::{self, Source};
use super::proto_roots::{self, Group, Lost, Roots};
use super::tidy_sources::cleaned;
use super::{FileFailure, Found, run_tool_with, shown};
use crate::diagnostic::Severity;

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
pub(super) struct Module {
    dir: PathBuf,
    configured: bool,
    build_adds_imports: bool,
}

pub(super) const CONFIGS: [&str; 2] = ["buf.yaml", "buf.work.yaml"];

const BUILD_FILES: [&str; 4] = ["pom.xml", "build.gradle", "build.gradle.kts", "build.sbt"];

fn module(root: &Path, roots: &Roots, file: &Path) -> Arc<Module> {
    roots.module(file, || find_module(root, roots, file))
}

fn find_module(root: &Path, roots: &Roots, file: &Path) -> Module {
    let configured = file
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| CONFIGS.iter().any(|name| dir.join(name).is_file()));
    Module {
        dir: configured.map_or_else(|| source_folder(root, roots, file), Path::to_path_buf),
        configured: configured.is_some(),
        build_adds_imports: configured.is_none() && has_build_file(root, file),
    }
}

fn has_build_file(root: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .any(|dir| BUILD_FILES.iter().any(|name| dir.join(name).is_file()))
}

fn source_folder(root: &Path, roots: &Roots, file: &Path) -> PathBuf {
    let source = roots.read(file);
    let dir = file.parent().unwrap_or(root);
    let below_package = source.package().and_then(|package| {
        let folders: PathBuf = package.split('.').collect();
        dir.ends_with(&folders)
            .then(|| dir.ancestors().nth(folders.components().count()))?
    });
    let below_source_set = dir.ancestors().find(|dir| {
        dir.ancestors()
            .nth(2)
            .is_some_and(|sources| sources.ends_with("src"))
    });
    let resolved = |folder: &Path| {
        source
            .imports
            .iter()
            .filter(|import| roots.holds(folder, &import.name))
            .count()
    };
    let best = [Some(dir), Some(root), below_source_set, below_package]
        .into_iter()
        .flatten()
        .filter(|folder| folder.starts_with(root))
        .max_by_key(|folder| resolved(folder))
        .unwrap_or(root);
    if let Some(proven) = below_package.filter(|proven| *proven != best && proven.starts_with(root))
        && roots.imported_from(file).as_deref() == Some(proven)
    {
        return proven.to_path_buf();
    }
    if resolved(best) > 0 || below_package == Some(best) {
        return best.to_path_buf();
    }
    roots
        .imported_from(file)
        .unwrap_or_else(|| best.to_path_buf())
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

#[derive(Clone, Deserialize)]
struct Annotation {
    path: String,
    start_line: usize,
    start_column: usize,
    end_line: usize,
    end_column: usize,
    #[serde(rename = "type")]
    kind: String,
    message: String,
    #[serde(skip)]
    beside_a_circle: bool,
}

impl Annotation {
    fn place(&self) -> (&str, usize, usize, &str, &str) {
        (
            &self.path,
            self.start_line,
            self.start_column,
            &self.kind,
            &self.message,
        )
    }

    fn is_same(&self, other: &Self) -> bool {
        let key = |found: &Self| (found.start_line, found.start_column);
        self.path == other.path && key(self) == key(other) && self.message == other.message
    }
}

const NO_TARGET: &str = "no .proto files were targeted";
const NO_IMPORT: &str = "imported file does not exist";

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let roots = Roots::new(root);
    let mut modules: BTreeMap<Arc<Module>, Vec<String>> = BTreeMap::new();
    for file in files {
        modules
            .entry(module(root, &roots, file))
            .or_default()
            .push(crate::engine::relative(root, file));
    }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        lint_module(root, &roots, &module, wanted)
    }) {
        let run = run.map_err(|_| anyhow!("buf lint panicked"))??;
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
    }
    Ok(linted)
}

type Outcome<T> = std::result::Result<T, String>;

const LONGEST: usize = if cfg!(windows) { 24_000 } else { 500_000 };

fn fits(paths: &[String], longest: usize) -> bool {
    let long: usize = paths.iter().map(|path| path.len() + "--path= ".len()).sum();
    long <= longest
}

fn selection(dir: &Path, only: &[String], longest: usize) -> Vec<String> {
    if fits(only, longest) {
        return only.to_vec();
    }
    let chosen: BTreeSet<PathBuf> = only.iter().map(|file| dir.join(file)).collect();
    let folders: BTreeSet<&Path> = chosen
        .iter()
        .flat_map(|file| file.ancestors().skip(1))
        .filter(|folder| folder.starts_with(dir))
        .collect();
    let modules = folders
        .into_iter()
        .filter(|folder| CONFIGS.iter().any(|name| folder.join(name).is_file()))
        .map(Path::to_path_buf)
        .chain(proto_roots::named_folders(dir));
    let left_out = proto_roots::every(dir);
    let mixed: BTreeSet<PathBuf> = left_out
        .difference(&chosen)
        .filter_map(|file| file.parent().map(Path::to_path_buf))
        .chain(modules)
        .flat_map(|folder| {
            folder
                .ancestors()
                .map(Path::to_path_buf)
                .collect::<Vec<_>>()
        })
        .collect();
    let whole = |file: &PathBuf| {
        let folders = file.ancestors().take_while(|folder| *folder != dir);
        folders
            .take_while(|folder| !mixed.contains(*folder))
            .last()
            .map(|folder| crate::engine::relative(dir, folder))
    };
    let paths: BTreeSet<String> = chosen.iter().filter_map(whole).collect();
    paths.into_iter().collect()
}

fn annotate(
    roots: &Roots,
    dir: &Path,
    only: &[String],
    files: usize,
) -> Result<Outcome<Vec<Annotation>>> {
    let paths = selection(dir, only, LONGEST);
    if !fits(&paths, LONGEST) {
        let reason = format!("the paths of {files} files are too long for one run of buf");
        return Ok(Err(reason));
    }
    let mut args = vec!["lint".to_owned(), "--error-format=json".to_owned()];
    args.extend(paths.iter().map(|file| {
        if file.contains([',', '"', '\n', '\r']) {
            format!("--path=\"{}\"", file.replace('"', "\"\""))
        } else {
            format!("--path={file}")
        }
    }));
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
                serde_json::from_str(line).context("buf printed invalid JSON")?;
            found.path = crate::engine::relative(dir, &dir.join(&found.path));
            Ok(found)
        })
        .collect::<Result<_>>()
        .map(|found| Ok(with_settled_cycles(roots, dir, found)))
}

const UNKNOWN: &str = "cannot find";

const CYCLE: &str = "detected cyclic import while importing ";

fn with_settled_cycles(roots: &Roots, dir: &Path, mut found: Vec<Annotation>) -> Vec<Annotation> {
    let named = |found: &Annotation| dir.join(&found.path);
    let (circles, others): (Vec<&Annotation>, Vec<&Annotation>) = found
        .iter()
        .partition(|found| found.message.starts_with(CYCLE));
    let Some(sample) = circles.first().map(|found| (*found).clone()) else {
        return found;
    };
    let reported = circles.into_iter().map(named).collect();
    let others = others.into_iter().map(named).collect();
    let cycles = Cycles::find(roots, dir, &reported, &others);
    let standing = |found: &Annotation| stands_beside_a_circle(&roots.read(&named(found)), found);
    found.retain_mut(|found| {
        found.beside_a_circle = cycles.unread.contains(&named(found));
        !found.beside_a_circle || standing(found)
    });
    found.extend(cycles.links.into_iter().map(|link| Annotation {
        path: link.path,
        start_line: link.line,
        start_column: link.start,
        end_line: link.line,
        end_column: link.end,
        message: format!(
            "{CYCLE}\"{}\", so errors that may come from its imports are not reported",
            link.import
        ),
        beside_a_circle: false,
        ..sample.clone()
    }));
    found.sort_by(|one, other| one.place().cmp(&other.place()));
    found.dedup_by(|one, other| one.place() == other.place());
    found
}

const SHAKY: [&str; 6] = [
    CYCLE,
    UNKNOWN,
    "file imported multiple times",
    "expected ",
    "mismatched types",
    "extension with",
];

const SCALAR: &str = "found scalar type";

fn stands_beside_a_circle(source: &Source, found: &Annotation) -> bool {
    let message = &found.message;
    let is_shaky = SHAKY.iter().any(|start| message.starts_with(start));
    (!is_shaky || message.contains(SCALAR))
        && quoted(found)
            .is_none_or(|name| source.declares_twice(name) || !source.declares_named(name))
}

fn broken_files(annotations: &[Annotation]) -> BTreeSet<String> {
    annotations
        .iter()
        .filter(|found| found.kind == "COMPILE" && !found.beside_a_circle)
        .map(|found| found.path.clone())
        .collect()
}

#[derive(Default)]
struct Rest {
    found: Vec<Annotation>,
    unread: Vec<(String, String)>,
    failed: Vec<(String, String)>,
    clash: Option<Clash>,
}

struct Clash {
    file: PathBuf,
    name: String,
    reason: String,
}

impl Clash {
    fn is_in<'file>(
        &self,
        roots: &Roots,
        dir: &Path,
        files: impl IntoIterator<Item = &'file PathBuf>,
    ) -> bool {
        let files: BTreeSet<&PathBuf> = files.into_iter().collect();
        files.contains(&self.file) && roots.between_copies(dir, &self.file, &self.name, files)
    }
}

const CONFLICTS: [&str; 2] = ["declared multiple times", "used more than once"];

fn conflict(found: &Annotation) -> bool {
    found.kind == "COMPILE" && CONFLICTS.iter().any(|text| found.message.contains(text))
}

fn take_copies(
    roots: &Roots,
    dir: &Path,
    files: &BTreeSet<PathBuf>,
    annotations: &mut Vec<Annotation>,
) -> Vec<Annotation> {
    let copied = |found: &mut Annotation| {
        let file = dir.join(&found.path);
        quoted(found).is_some_and(|name| roots.between_copies(dir, &file, name, files))
    };
    let mut taken: Vec<Annotation> = annotations.extract_if(.., copied).collect();
    let paths: BTreeSet<String> = taken.iter().map(|copy| copy.path.clone()).collect();
    let inside_a_copy = |found: &mut Annotation| {
        let own = roots.read(&dir.join(&found.path));
        paths.contains(&found.path) && quoted(found).is_some_and(|name| !own.declares_named(name))
    };
    taken.extend(annotations.extract_if(.., inside_a_copy));
    taken
}

fn clash(roots: &Roots, file: PathBuf, copy: &Annotation) -> Clash {
    let (place, message) = (roots.relative(&file), &copy.message);
    Clash {
        reason: format!("it needs two files that declare the same names; in {place}, {message}"),
        name: quoted(copy).unwrap_or_default().to_owned(),
        file,
    }
}

static DISPUTE: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"file "([^"\n]+)" has a (?:package )?name conflict over (\S+)"#));

const CLASHES: &str = "buf finds a name declared twice in the files that it imports, as for a file that is imported under two paths";

fn dispute(
    roots: &Roots,
    original: impl Fn(&str) -> PathBuf,
    files: &BTreeSet<PathBuf>,
    wanted: &[String],
    reason: &str,
) -> Option<(String, String)> {
    let caught = DISPUTE.captures(reason)?;
    let (file, name) = (caught.get(1)?.as_str(), caught.get(2)?.as_str());
    let named = original(file);
    let own: Vec<&PathBuf> = files
        .iter()
        .filter(|path| roots.belong_together(path, &named))
        .collect();
    let declaring = own.iter().find(|path| roots.read(path).declares(name))?;
    let package = own.iter().find(|path| roots.read(path).is_inside(name))?;
    let is = |path: &Path| wanted.iter().find(|file| original(file) == path).cloned();
    if let Some(file) = is(declaring) {
        let place = roots.relative(package);
        let reason = format!("it declares {name}, which is a package in {place}");
        return Some((file, reason));
    }
    let place = roots.relative(declaring);
    let reason = format!("its package is inside {name}, which {place} declares as a name");
    Some((is(package)?, reason))
}

fn quoted(found: &Annotation) -> Option<&str> {
    found.message.split('`').nth(1).filter(|_| conflict(found))
}

struct Folder<'a> {
    roots: &'a Roots,
    dir: &'a Path,
    configured: bool,
}

impl Folder<'_> {
    fn annotate_rest(
        &self,
        files: Vec<String>,
        broken: &BTreeSet<String>,
        conflicts: bool,
    ) -> Result<Outcome<Rest>> {
        let runs = if conflicts {
            let paths: Vec<PathBuf> = files.iter().map(|file| self.dir.join(file)).collect();
            let mut contested = self.roots.contested(self.dir, &paths);
            let runs = proto_names::apart(files, |file| {
                contested.remove(&self.dir.join(file)).unwrap_or_default()
            });
            let apart = runs.apart.into_iter().map(|run| (run, None));
            let clashing = runs.clashing.into_iter();
            apart
                .chain(clashing.map(|(pair, run)| (run, Some(pair))))
                .collect()
        } else {
            vec![(files, None)]
        };
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let mut checked = Rest::default();
        let mut seen = BTreeSet::new();
        for run in super::run_bounded(runs, cores, |(run, clashing)| match clashing {
            Some(pair) => self.annotate_clashing(run, &pair, broken),
            None => self.annotate_run(run, broken.clone()),
        }) {
            let mut run = match run.map_err(|_| anyhow!("buf lint panicked"))?? {
                Ok(run) => run,
                Err(reason) => return Ok(Err(reason)),
            };
            run.found.retain(|found| {
                seen.insert((
                    found.path.clone(),
                    found.start_line,
                    found.start_column,
                    found.kind.clone(),
                    found.message.clone(),
                ))
            });
            checked.found.extend(run.found);
            checked.unread.extend(run.unread);
            checked.failed.extend(run.failed);
        }
        Ok(Ok(checked))
    }

    fn needed(&self, run: &[String]) -> BTreeSet<PathBuf> {
        let paths: Vec<PathBuf> = run.iter().map(|file| self.dir.join(file)).collect();
        self.roots.needed(self.dir, &paths)
    }

    fn annotate_clashing(
        &self,
        mut files: Vec<String>,
        pair: &[PathBuf],
        broken: &BTreeSet<String>,
    ) -> Result<Outcome<Rest>> {
        let others = files.split_off(files.len().min(1));
        let mut checked = match self.annotate_run(files, broken.clone())? {
            Ok(checked) => checked,
            Err(reason) => return Ok(Err(reason)),
        };
        let mut others = others;
        if let Some(clash) = &checked.clash {
            let clashing = others.extract_if(.., |file| {
                pair.contains(&clash.file)
                    || clash.is_in(
                        self.roots,
                        self.dir,
                        &self.needed(std::slice::from_ref(file)),
                    )
            });
            let failed: Vec<_> = clashing.map(|file| (file, clash.reason.clone())).collect();
            checked.failed.extend(failed);
        }
        if !others.is_empty() {
            match self.annotate_run(others, broken.clone())? {
                Ok(rest) => {
                    checked.found.extend(rest.found);
                    checked.unread.extend(rest.unread);
                    checked.failed.extend(rest.failed);
                }
                Err(reason) => return Ok(Err(reason)),
            }
        }
        Ok(Ok(checked))
    }

    fn annotate_run(
        &self,
        files: Vec<String>,
        mut broken: BTreeSet<String>,
    ) -> Result<Outcome<Rest>> {
        let dir = self.dir;
        let apart = !self.configured;
        let mut checked = Rest::default();
        let mut runs = vec![files];
        while let Some(run) = runs.pop() {
            let mut rest = Vec::new();
            let causes = Imports::causes(self.roots, dir, &run, &broken);
            for file in run.into_iter().filter(|file| !broken.contains(file)) {
                match causes.get(&file) {
                    Some(cause) => checked.unread.push((file, cause.clone())),
                    None => rest.push(file),
                }
            }
            if rest.is_empty() {
                continue;
            }
            let mut halve = |mut rest: Vec<String>| {
                runs.push(rest.split_off(rest.len().div_ceil(2)));
                runs.push(rest);
            };
            let mut found = match annotate(self.roots, dir, &rest, rest.len())? {
                Ok(found) => found,
                Err(reason) if !apart || reason.contains(MESSAGE_SET) => return Ok(Err(reason)),
                Err(reason)
                    if let Some((file, reason)) = dispute(
                        self.roots,
                        |name| dir.join(name),
                        &self.needed(&rest),
                        &rest,
                        &reason,
                    ) =>
                {
                    rest.retain(|kept| *kept != file);
                    checked.failed.push((file, reason));
                    runs.push(rest);
                    continue;
                }
                Err(_) if rest.len() > 1 => {
                    halve(rest);
                    continue;
                }
                Err(reason) => {
                    checked
                        .failed
                        .extend(rest.into_iter().map(|file| (file, reason.clone())));
                    continue;
                }
            };
            let copies = if apart && found.iter().any(conflict) {
                take_copies(self.roots, dir, &self.needed(&rest), &mut found)
            } else {
                Vec::new()
            };
            if let Some(copy) = copies.first() {
                found.retain(conflict);
                broken.extend(broken_files(&found));
                checked.found.extend(found);
                if rest.len() > 1 {
                    halve(rest);
                    continue;
                }
                let clash = clash(self.roots, dir.join(&copy.path), copy);
                let failed = rest.into_iter().map(|file| (file, clash.reason.clone()));
                checked.failed.extend(failed);
                checked.clash = Some(clash);
                continue;
            }
            let failed = broken_files(&found);
            if let Some(cause) = failed.first().filter(|_| failed.is_subset(&broken)) {
                if rest.len() > 1 {
                    halve(rest);
                } else {
                    checked
                        .unread
                        .extend(rest.into_iter().map(|file| (file, cause.clone())));
                }
                continue;
            }
            checked.found.extend(found);
            if !failed.is_empty() {
                broken.extend(failed);
                runs.push(rest);
            }
        }
        Ok(Ok(checked))
    }
}

const IMAGE: &str = "input image: ";

const MESSAGE_SET: &str = "is a MessageSet";

fn message_sets(roots: &Roots, dir: &Path, files: &[String]) -> Vec<(String, String)> {
    let uses: BTreeSet<String> = proto_roots::every(dir)
        .into_iter()
        .filter(|file| roots.read(file).message_set)
        .map(|file| crate::engine::relative(dir, &file))
        .collect();
    let importers = Imports::causes(roots, dir, files, &uses);
    let caused = |file: &String| uses.get(file).or_else(|| importers.get(file)).cloned();
    files
        .iter()
        .filter_map(|file| Some((file.clone(), caused(file)?)))
        .collect()
}

fn message_set_reason(file: &str, cause: &str, real: impl Fn(&str) -> String) -> String {
    let reason = "uses message_set_wire_format, which buf cannot read";
    if cause == file {
        format!("it {reason}")
    } else {
        format!("it needs {}, which {reason}", real(cause))
    }
}

struct Checked<'a> {
    root: &'a Path,
    roots: &'a Roots,
    build_adds_imports: bool,
    linted: Linted,
}

impl Checked<'_> {
    fn failed(&mut self, path: String, reason: String) {
        self.linted.failed.push(FileFailure {
            tool: "buf",
            path,
            reason,
        });
    }

    fn found(&mut self, path: String, annotation: &Annotation) {
        self.linted.found.push(Found {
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

    fn rest(
        &mut self,
        module: &Module,
        wanted: &[String],
        annotations: &mut Vec<Annotation>,
        apart: bool,
    ) -> Result<()> {
        let (root, dir) = (self.root, &module.dir);
        let in_module = |file: &String| crate::engine::relative(dir, &root.join(file));
        let in_project = |file: &str| crate::engine::relative(root, &cleaned(&dir.join(file)));
        let mut partners = self.roots.partners(root, dir, wanted, !apart);
        if apart {
            let mates = self.roots.every().filter(|file| !partners.contains(*file));
            let mates = mates.filter(|file| *self::module(root, self.roots, file) == *module);
            partners.extend(mates.cloned().collect::<Vec<_>>());
        }
        let mut files: Vec<String> = partners
            .iter()
            .map(|path| crate::engine::relative(dir, path))
            .collect();
        if !apart && !fits(&selection(dir, &files, LONGEST), LONGEST) {
            files = wanted.iter().map(in_module).collect();
            let reason = "it holds too many files for one run of buf, so the rules that compare the files of a package saw only the named ones";
            self.failed(shown(root, dir), reason.to_owned());
        }
        let folder_of = Folder {
            roots: self.roots,
            dir,
            configured: module.configured,
        };
        let broken = if apart {
            BTreeSet::new()
        } else {
            broken_files(annotations)
        };
        let mut rest = folder_of.annotate_rest(files.clone(), &broken, apart)?;
        if matches!(&rest, Err(reason) if reason.contains(MESSAGE_SET)) {
            let asked: BTreeSet<String> = wanted.iter().map(in_module).collect();
            let mut readable = files;
            for (file, cause) in message_sets(self.roots, dir, &readable) {
                readable.retain(|kept| *kept != file);
                if asked.contains(&file) {
                    let reason = message_set_reason(&file, &cause, in_project);
                    self.failed(in_project(&file), reason);
                }
            }
            rest = folder_of.annotate_rest(readable, &broken, apart)?;
        }
        let Rest {
            found,
            unread,
            failed,
            ..
        } = match rest {
            Ok(rest) => rest,
            Err(reason) => {
                self.failed(shown(root, dir), reason);
                Rest::default()
            }
        };
        if apart {
            annotations.retain(|first| {
                first.kind == "COMPILE" && !found.iter().any(|again| first.is_same(again))
            });
        }
        annotations.extend(found);
        for (file, reason) in failed {
            let path = in_project(&file);
            if wanted.contains(&path) {
                self.failed(path, reason);
            }
        }
        for (file, cause) in unread {
            let needed = in_project(&cause);
            if !wanted.contains(&in_project(&file)) {
                continue;
            }
            match annotations.iter().find(|found| found.path == cause) {
                Some(error) => self.needs(in_project(&file), &needed, error),
                None => self.failed(
                    in_project(&file),
                    format!("it needs {needed}, which has an error"),
                ),
            }
        }
        Ok(())
    }

    fn keep(&mut self, asked: &BTreeSet<String>) {
        self.linted
            .found
            .retain(|found| asked.contains(&found.path));
        self.linted
            .failed
            .retain(|failure| asked.contains(&failure.path));
    }

    fn holds(&self, path: &str, annotation: &Annotation) -> bool {
        self.linted.found.iter().any(|found| {
            found.path == path
                && (found.line, found.column) == (annotation.start_line, annotation.start_column)
                && found.message == annotation.message
        })
    }

    fn message_sets(
        &mut self,
        dir: &Path,
        files: &[String],
        real: impl Fn(&str) -> String,
    ) -> Vec<String> {
        let mut rest = files.to_vec();
        for (file, cause) in message_sets(self.roots, dir, files) {
            rest.retain(|kept| *kept != file);
            self.failed(real(&file), message_set_reason(&file, &cause, &real));
        }
        rest
    }

    fn needs(&mut self, path: String, needed: &str, error: &Annotation) {
        let read = |file: &str| self.roots.read(&self.root.join(file));
        if quoted(error).is_some_and(|name| read(&path).shares(&read(needed), name)) {
            let reason = format!(
                "it clashes with {needed}, which it needs: {}",
                error.message
            );
            self.failed(path, reason);
            return;
        }
        self.failed(
            path,
            format!(
                "it needs {needed}, which has an error in line {}: {}",
                error.start_line, error.message
            ),
        );
    }

    fn clashing(&mut self, group: Group, pair: &[PathBuf]) -> Result<()> {
        let (first, others) = group.split_first();
        let mut rest = others;
        if let Some(clash) = self.group(first)? {
            let clashing = rest.take(|names| {
                pair.contains(&clash.file) || clash.is_in(self.roots, self.root, names.values())
            });
            for file in clashing {
                self.failed(self.roots.relative(&file), clash.reason.clone());
            }
        }
        for half in rest.halves() {
            drop(self.group(half)?);
        }
        Ok(())
    }

    fn group(&mut self, mut group: Group) -> Result<Option<Clash>> {
        while !group.targets().is_empty() {
            let stage = group.stage()?;
            let targets = group.targets();
            let original = |name: &str| {
                group
                    .original(name)
                    .map_or_else(|| self.root.join(name), Path::to_path_buf)
            };
            let real = |name: &str| crate::engine::relative(self.root, &original(name));
            let outcome = annotate(self.roots, stage.path(), &targets, targets.len())?;
            let several = targets.len() > 1;
            let copies = |found: &Annotation| {
                let file = original(&found.path);
                quoted(found).is_some_and(|name| {
                    self.roots
                        .between_copies(self.root, &file, name, group.files())
                })
            };
            if let Err(reason) = &outcome {
                let files: BTreeSet<PathBuf> = group.files().cloned().collect();
                if let Some((file, reason)) =
                    dispute(self.roots, original, &files, &targets, reason)
                {
                    self.failed(real(&file), reason);
                    group = group.without(&BTreeSet::from([file]));
                    continue;
                }
            }
            let annotations = match outcome {
                Ok(found) if !several || !found.iter().any(copies) => found,
                _ if several => {
                    for part in group.split(self.roots) {
                        match part.clashing {
                            Some(pair) => self.clashing(part.group, &pair)?,
                            None => drop(self.group(part.group)?),
                        }
                    }
                    return Ok(None);
                }
                Ok(found) => found,
                Err(reason) => {
                    let clashes = DISPUTE.is_match(&reason);
                    let sets = clashes || reason.contains(MESSAGE_SET);
                    let sets = sets.then(|| message_sets(self.roots, stage.path(), &targets));
                    let mut rest = targets;
                    for (file, cause) in sets.into_iter().flatten() {
                        rest.retain(|kept| *kept != file);
                        let reason = message_set_reason(&file, &cause, real);
                        self.failed(real(&file), reason);
                    }
                    let reason = if clashes { CLASHES.to_owned() } else { reason };
                    for target in &rest {
                        self.failed(real(target), reason.clone());
                    }
                    return Ok(None);
                }
            };
            if let Some(copy) = annotations.iter().find(|found| copies(found)) {
                let clash = clash(self.roots, original(&copy.path), copy);
                for target in &targets {
                    self.failed(real(target), clash.reason.clone());
                }
                return Ok(Some(clash));
            }
            let broken = broken_files(&annotations);
            let mut settled = BTreeSet::new();
            for target in &targets {
                let own: Vec<&Annotation> = annotations
                    .iter()
                    .filter(|found| found.path == *target)
                    .collect();
                let cause = group.needs(target, &broken);
                if broken.contains(target) {
                    self.compiled(real(target), &own);
                } else if let Some(cause) = cause {
                    self.compiled(real(target), &own);
                    let same = original(&cause) == original(target);
                    let error = annotations
                        .iter()
                        .find(|found| found.path == cause && found.kind == "COMPILE");
                    match error {
                        Some(error) if same => self.failed(
                            real(target),
                            format!(
                                "it is imported as {cause}, and there line {} has an error: {}",
                                error.start_line, error.message
                            ),
                        ),
                        Some(error) => self.needs(real(target), &real(&cause), error),
                        None => {}
                    }
                } else if broken.is_empty() {
                    self.compiled(real(target), &own);
                } else {
                    continue;
                }
                _ = settled.insert(target.clone());
            }
            if settled.is_empty() {
                let reason = annotations
                    .iter()
                    .find(|found| found.kind == "COMPILE")
                    .map_or("", |found| &found.message);
                for target in &targets {
                    self.failed(real(target), format!("its imports have an error: {reason}"));
                }
                return Ok(None);
            }
            group = group.without(&settled);
        }
        Ok(None)
    }

    fn compiled(&mut self, path: String, own: &[&Annotation]) {
        let unknown = own
            .iter()
            .find(|found| found.kind == "COMPILE" && found.message.starts_with(UNKNOWN));
        if let Some(found) = unknown.filter(|_| self.build_adds_imports) {
            self.failed(
                path,
                format!(
                    "with the imports found in the project, line {} has an error ({}), and the build may add others",
                    found.start_line, found.message
                ),
            );
            return;
        }
        for annotation in own {
            self.found(path.clone(), annotation);
        }
    }
}

struct Borrowers {
    groups: Vec<Group>,
    lost: BTreeMap<String, Lost>,
    rest: Vec<String>,
}

fn neighbours(
    roots: &Roots,
    root: &Path,
    near: &[String],
    rest: &mut Vec<String>,
    conflicts: bool,
) -> Vec<String> {
    let mut folders = BTreeSet::new();
    let mut packages = BTreeSet::new();
    let mut found = near.to_vec();
    let mut at = 0;
    while let Some(added) = found.get(at..).filter(|added| !added.is_empty()) {
        for file in added {
            let path = root.join(file);
            packages.extend(roots.read(&path).package().map(str::to_owned));
            folders.extend(path.parent().map(Path::to_path_buf));
        }
        at = found.len();
        found.extend(rest.extract_if(.., |file| {
            let path = root.join(file);
            path.parent().is_some_and(|dir| folders.contains(dir))
                || !conflicts
                    && roots
                        .read(&path)
                        .package()
                        .is_some_and(|package| packages.contains(package))
        }));
    }
    found.split_off(near.len())
}

fn borrowers(
    root: &Path,
    roots: &Roots,
    own: &Module,
    wanted: Vec<String>,
    conflicts: bool,
) -> Borrowers {
    let dir = &own.dir;
    let paths: Vec<PathBuf> = wanted.iter().map(|file| root.join(file)).collect();
    let outside = roots.reaching_outside(dir, &paths);
    let asked: BTreeSet<PathBuf> = paths.into_iter().collect();
    let mut borrowing = Vec::new();
    let mut unread = Vec::new();
    let mut targets = Vec::new();
    let mut lost = BTreeMap::new();
    let mut rest = Vec::new();
    for file in wanted {
        let path = root.join(&file);
        if !outside.contains(&path) {
            rest.push(file);
            continue;
        }
        let target = crate::engine::relative(dir, &path);
        let mut needs = roots.needs(dir, &target);
        if needs.lost.is_some() && !own.build_adds_imports {
            let found = roots.needs_except_missing(dir, &target);
            if found.borrowed {
                needs = found;
            }
        }
        match needs.lost {
            Some(missing) => {
                drop(lost.insert(file.clone(), missing));
                unread.push(file);
            }
            None if needs.borrowed => {
                borrowing.push(file);
                targets.push((target, needs));
            }
            None => rest.push(file),
        }
    }
    let kept: BTreeSet<String> = rest.iter().cloned().collect();
    let folders: BTreeSet<&Path> = asked.iter().filter_map(|file| file.parent()).collect();
    let beside = |file: &Path| file.parent().is_some_and(|folder| folders.contains(folder));
    let others = || roots.every().filter(|file| !asked.contains(*file));
    let mates: Vec<PathBuf> = others().filter(|file| beside(file)).cloned().collect();
    let reaching = roots.reaching_outside(dir, &mates);
    for path in mates.iter().filter(|mate| reaching.contains(*mate)) {
        let target = crate::engine::relative(dir, path);
        let needs = roots.needs(dir, &target);
        if needs.lost.is_none() && needs.borrowed {
            borrowing.push(roots.relative(path));
            targets.push((target, needs));
        }
    }
    if !borrowing.is_empty() {
        let others = others().filter(|file| !reaching.contains(*file));
        let others = others.filter(|file| beside(file) || *module(root, roots, file) == *own);
        rest.extend(others.map(|file| roots.relative(file)));
    }
    for file in neighbours(roots, root, &borrowing, &mut rest, conflicts) {
        let target = crate::engine::relative(dir, &root.join(&file));
        let needs = roots.needs(dir, &target);
        if needs.lost.is_none() || kept.contains(&file) {
            targets.push((target, needs));
        }
    }
    rest.retain(|file| kept.contains(file));
    rest.append(&mut unread);
    Borrowers {
        groups: proto_roots::grouped(targets),
        lost,
        rest,
    }
}

fn lint_module(
    root: &Path,
    roots: &Roots,
    module: &Module,
    mut wanted: Vec<String>,
) -> Result<Linted> {
    let dir = &module.dir;
    let asked: BTreeSet<String> = wanted.iter().cloned().collect();
    let mut checked = Checked {
        root,
        roots,
        build_adds_imports: module.build_adds_imports,
        linted: Linted::default(),
    };
    let folder = shown(root, dir);
    let in_module = |file: &String| crate::engine::relative(dir, &root.join(file));
    let in_project = |file: &str| crate::engine::relative(root, &cleaned(&dir.join(file)));
    let mut outcome = annotate(roots, dir, &[], wanted.len())?;
    let has_message_sets = matches!(&outcome, Err(reason) if reason.contains(MESSAGE_SET));
    if has_message_sets {
        let files: Vec<String> = wanted.iter().map(in_module).collect();
        let rest = checked.message_sets(dir, &files, in_project);
        wanted = rest.iter().map(|file| in_project(file)).collect();
        if wanted.is_empty() {
            return Ok(checked.linted);
        }
        let files: Vec<String> = wanted.iter().map(in_module).collect();
        outcome = annotate(roots, dir, &files, files.len())?;
    }
    let mut conflicts = false;
    let mut annotations = match outcome {
        Ok(annotations) => annotations,
        Err(reason) if !module.configured && reason.contains(IMAGE) => {
            conflicts = true;
            let all = proto_roots::every(dir);
            let files: Vec<String> = all
                .iter()
                .map(|file| crate::engine::relative(dir, file))
                .collect();
            if let Some((file, reason)) =
                dispute(roots, |name| dir.join(name), &all, &files, &reason)
            {
                let path = in_project(&file);
                if wanted.contains(&path) {
                    wanted.retain(|kept| *kept != path);
                    checked.failed(path, reason);
                }
            }
            Vec::new()
        }
        Err(reason) => {
            checked.failed(folder, reason);
            return Ok(checked.linted);
        }
    };
    let apart = conflicts || !module.configured && annotations.iter().any(conflict);
    if apart && !conflicts {
        conflicts = !take_copies(roots, dir, &proto_roots::every(dir), &mut annotations).is_empty();
    }
    let mut lost = BTreeMap::new();
    if !module.configured && annotations.iter().any(|found| found.message == NO_IMPORT) {
        let borrowed = wanted.clone();
        let borrowers = borrowers(root, roots, module, wanted, conflicts);
        for group in borrowers.groups {
            drop(checked.group(group)?);
        }
        checked.keep(&asked);
        lost = borrowers.lost;
        wanted = borrowers.rest;
        for real in annotations.iter().filter(|found| conflict(found)) {
            let path = in_project(&real.path);
            if borrowed.contains(&path) && !wanted.contains(&path) && !checked.holds(&path, real) {
                checked.found(path, real);
            }
        }
    }
    let is_partial = has_message_sets && !apart && broken_files(&annotations).is_empty();
    if is_partial {
        annotations.clear();
    }
    if (apart || is_partial || !broken_files(&annotations).is_empty()) && !wanted.is_empty() {
        checked.rest(module, &wanted, &mut annotations, apart)?;
    }
    let mut unresolved = BTreeSet::new();
    for annotation in annotations
        .iter()
        .filter(|found| found.message == NO_IMPORT)
    {
        let path = in_project(&annotation.path);
        let target = root.join(&path);
        let missing = lost
            .get(&path)
            .filter(|lost| module.build_adds_imports || !lost.is_certain(&target));
        if wanted.contains(&path)
            && let Some(missing) = missing
            && unresolved.insert(path.clone())
        {
            checked.failed(path, missing.reason(root, &target));
        }
    }
    for annotation in &annotations {
        let path = in_project(&annotation.path);
        let is_certain = || {
            !module.build_adds_imports
                && annotation.message == NO_IMPORT
                && roots.is_nowhere(&root.join(&path), annotation.start_line)
        };
        if wanted.contains(&path) && (!unresolved.contains(&path) || is_certain()) {
            checked.found(path, annotation);
        }
    }
    Ok(checked.linted)
}

#[cfg(test)]
mod tests {
    use super::selection;

    #[test]
    fn a_long_list_of_files_names_the_folders_that_are_whole() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            "a/b/one.proto",
            "a/b/two.proto",
            "a/c/x.proto",
            "d/x.proto",
            "top.proto",
        ];
        for file in files.iter().chain(&["d/broken.proto"]) {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let chosen = files.map(str::to_owned);
        let selected = |longest| selection(dir.path(), &chosen, longest);
        assert_eq!(selected(1000), chosen);
        assert_eq!(selected(10), ["a", "d/x.proto", "top.proto"]);
        let config = "version: v2\nmodules:\n  - path: a/b\n  - path: d\n";
        std::fs::write(dir.path().join("buf.yaml"), config).unwrap();
        let expected = [
            "a/b/one.proto",
            "a/b/two.proto",
            "a/c",
            "d/x.proto",
            "top.proto",
        ];
        assert_eq!(selected(10), expected);
        std::fs::write(dir.path().join("buf.yaml"), "").unwrap();
        std::fs::write(dir.path().join("a/c/buf.yaml"), "").unwrap();
        assert_eq!(
            selected(10),
            ["a/b", "a/c/x.proto", "d/x.proto", "top.proto"]
        );
    }
}
