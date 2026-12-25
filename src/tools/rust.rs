use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;
use twox_hash::XxHash3_128;

use super::cargo_units::{
    Coverage, Package, Target, Unit, UnitKey, failed_units, holders, sources, units, without_dots,
};
use super::clippy_wrapper::{compile_error, past_denied_lints};
use super::fix_trial::{Item, Suspicion, Trial};
use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;
use crate::engine::Unsaved;

pub(crate) fn is_rust(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "rs")
}

fn program(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    let name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

const MISSING: &str = "rustfmt is not installed; run `rustup component add rustfmt`";

type Resolved = Result<PathBuf, String>;

static RESOLVED: LazyLock<Mutex<HashMap<Option<PathBuf>, Resolved>>> =
    LazyLock::new(Mutex::default);

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn can_format() -> bool {
    program("RASP_RUSTFMT", "rustfmt").is_some() || program("RASP_RUSTUP", "rustup").is_some()
}

pub(crate) fn take_notes() -> Vec<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .collect()
}

pub(super) fn without_nightly_options(stderr: &str) -> String {
    let option = |line: &str| -> Option<String> {
        let (setting, reason) = line
            .strip_prefix("Warning: can't set `")?
            .split_once("`, ")?;
        let name = setting.split_once(" =")?.0;
        reason.contains("nightly").then(|| name.to_owned())
    };
    let options: BTreeSet<String> = stderr
        .lines()
        .filter_map(option)
        .filter(|name| name != "ignore")
        .collect();
    let mut names: Vec<String> = options.into_iter().collect();
    if let Some(last) = names.pop() {
        let names = if names.is_empty() {
            last
        } else {
            format!("{} and {last}", names.join(", "))
        };
        _ = NOTES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(format!(
                "only nightly rustfmt reads {names} from rustfmt.toml, so Rust files were formatted without; set RUSTUP_TOOLCHAIN=nightly to use nightly rustfmt"
            ));
    }
    stderr
        .lines()
        .filter(|line| option(line).is_none())
        .collect::<Vec<_>>()
        .join("\n")
}

fn rustup_home() -> Option<PathBuf> {
    std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".rustup")))
}

fn overrides() -> &'static BTreeSet<PathBuf> {
    static OVERRIDES: LazyLock<BTreeSet<PathBuf>> = LazyLock::new(|| {
        rustup_home()
            .and_then(|home| std::fs::read_to_string(home.join("settings.toml")).ok())
            .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
            .and_then(|settings| settings.get("overrides")?.as_table().cloned())
            .map_or_else(BTreeSet::new, |table| {
                table.keys().map(PathBuf::from).collect()
            })
    });
    &OVERRIDES
}

fn scope(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|dir| {
            overrides().contains(*dir)
                || dir.join("rust-toolchain.toml").is_file()
                || dir.join("rust-toolchain").is_file()
        })
        .map(Path::to_path_buf)
}

fn rustup(rustup: &Path, dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new(rustup)
        .args(args)
        .current_dir(dir)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(stderr
        .lines()
        .next()
        .unwrap_or("rustup failed")
        .trim_start_matches("error: ")
        .to_owned())
}

fn installed(rustup_binary: &Path, dir: &Path, scope: Option<&Path>) -> Resolved {
    let pinned = rustup(rustup_binary, dir, &["which", "rustfmt"]);
    if let Ok(path) = pinned {
        return Ok(PathBuf::from(path));
    }
    let reason = pinned.err().unwrap_or_default();
    let default = rustup(rustup_binary, dir, &["default"])
        .ok()
        .and_then(|line| line.split_whitespace().next().map(str::to_owned))
        .ok_or_else(|| MISSING.to_owned())?;
    let path = rustup(
        rustup_binary,
        dir,
        &["which", "rustfmt", "--toolchain", &default],
    )
    .map_err(|_| MISSING.to_owned())?;
    let place = scope.map_or_else(
        || dir.display().to_string(),
        |scope| scope.display().to_string(),
    );
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!(
            "formatted the Rust files under {place} with rustfmt from {default}, because {reason}; rasp does not install toolchains"
        ));
    Ok(PathBuf::from(path))
}

pub(super) fn resolve(dir: &Path) -> Resolved {
    if let Some(path) = std::env::var_os("RASP_RUSTFMT") {
        return Ok(PathBuf::from(path));
    }
    let Some(rustup_binary) = program("RASP_RUSTUP", "rustup") else {
        return program("RASP_RUSTFMT", "rustfmt").ok_or_else(|| MISSING.to_owned());
    };
    let scope = scope(dir);
    if let Some(known) = RESOLVED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&scope)
    {
        return known.clone();
    }
    let resolved = installed(&rustup_binary, dir, scope.as_deref());
    RESOLVED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(scope)
        .or_insert(resolved)
        .clone()
}

pub(super) fn file_dir(path: &Path) -> PathBuf {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn manifest(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
}

pub(super) fn edition(path: &Path) -> Option<String> {
    let read = |manifest: PathBuf| -> Option<toml::Table> {
        toml::from_str(&crate::engine::read_text(&manifest).ok()?).ok()
    };
    let member = manifest(path)?;
    let table = read(member.clone())?;
    let shared = |workspace: &toml::Value| {
        Some(
            workspace
                .get("package")?
                .get("edition")?
                .as_str()?
                .to_owned(),
        )
    };
    let Some(package) = table.get("package") else {
        return shared(table.get("workspace")?);
    };
    let edition = package.get("edition")?;
    if let Some(edition) = edition.as_str() {
        return Some(edition.to_owned());
    }
    let start = match package.get("workspace").and_then(toml::Value::as_str) {
        Some(root) => member.with_file_name(root).join("Cargo.toml"),
        None => member,
    };
    let root = start
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .filter_map(read)
        .find_map(|mut table| table.remove("workspace"))?;
    shared(&root)
}

pub(super) const CONFIGS: [&str; 2] = [".rustfmt.toml", "rustfmt.toml"];

fn piped(mut command: Command, stdin: &str) -> Result<Output> {
    crate::child::output(&mut command, Some(stdin), Limits::per_file(1))
}

pub(crate) fn format_identity(key: &mut Key, files: &[PathBuf]) -> Option<()> {
    if let Some(home) = rustup_home() {
        key.file(home.join("settings.toml"));
    }
    let dirs: BTreeSet<PathBuf> = files.iter().map(|file| file_dir(file)).collect();
    let mut used = BTreeSet::new();
    for dir in dirs {
        let scope = scope(&dir);
        if used.insert(scope.clone()) {
            key.part(Some(format!("{scope:?}")))?;
            match resolve(&dir) {
                Ok(binary) => key.binary(&binary)?,
                Err(error) => key.part(Some(error))?,
            }
        }
    }
    Some(())
}

pub(super) fn config_of(path: &Path) -> Option<PathBuf> {
    std::path::absolute(path)
        .ok()?
        .ancestors()
        .skip(1)
        .flat_map(|dir| CONFIGS.map(|name| dir.join(name)))
        .find(|config| std::fs::metadata(config).is_ok_and(|meta| meta.is_file() && meta.len() > 0))
}

pub(super) fn ignored_by_config(path: &Path) -> bool {
    let (Ok(path), Some(config)) = (std::path::absolute(path), config_of(path)) else {
        return false;
    };
    let patterns = crate::engine::read_text(&config)
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .and_then(|mut table| table.remove("ignore"));
    let (Some(toml::Value::Array(patterns)), Some(dir)) = (patterns, config.parent()) else {
        return false;
    };
    let mut ignore = GitignoreBuilder::new(dir);
    for pattern in patterns.iter().filter_map(toml::Value::as_str) {
        drop(ignore.add_line(None, pattern));
    }
    ignore
        .build()
        .is_ok_and(|ignore| ignore.matched_path_or_any_parents(&path, false).is_ignore())
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    if ignored_by_config(path) {
        return Ok(text.to_owned());
    }
    let dir = file_dir(path);
    let rustfmt = resolve(&dir).map_err(anyhow::Error::msg)?;
    let mut command = Command::new(&rustfmt);
    _ = command
        .arg("--emit=stdout")
        .arg("--quiet")
        .env("RUSTUP_AUTO_INSTALL", "0")
        .current_dir(&dir);
    if let Some(edition) = edition(path) {
        _ = command.arg(format!("--edition={edition}"));
    }
    let output =
        piped(command, text).with_context(|| format!("cannot run {}", rustfmt.display()))?;
    let stderr = without_nightly_options(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        bail!(
            "{}",
            super::message::message(&stderr).replace("<stdin>", &path.display().to_string())
        );
    }
    let formatted = String::from_utf8(output.stdout)?;
    finished(&rustfmt, path, text, formatted)
}

pub(super) fn finished(
    rustfmt: &Path,
    path: &Path,
    text: &str,
    formatted: String,
) -> Result<String> {
    if drops_a_comment(text, &formatted) {
        bail!("rustfmt drops a comment from this file, so it was left as it was");
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    if formatted != text
        && formatted == body.replace("\r\n", "\n")
        && keeps_line_endings(rustfmt, path)
    {
        return Ok(text.to_owned());
    }
    Ok(formatted)
}

type LineEndings = HashMap<(PathBuf, Option<PathBuf>), Arc<OnceLock<bool>>>;

fn keeps_line_endings(rustfmt: &Path, file: &Path) -> bool {
    static KEEPS: LazyLock<Mutex<LineEndings>> = LazyLock::new(Mutex::default);
    let file = canonical(file);
    let config = file
        .ancestors()
        .skip(1)
        .flat_map(|dir| CONFIGS.map(|name| dir.join(name)))
        .find(|config| config.is_file());
    let known = Arc::clone(
        KEEPS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((rustfmt.to_path_buf(), config))
            .or_default(),
    );
    *known.get_or_init(|| {
        Command::new(rustfmt)
            .args(["--print-config", "current"])
            .arg(&file)
            .env("RUSTUP_AUTO_INSTALL", "0")
            .output()
            .is_ok_and(|output| {
                String::from_utf8_lossy(&output.stdout).contains("newline_style = \"Auto\"")
            })
    })
}

fn drops_a_comment(before: &str, after: &str) -> bool {
    let comments = |text: &str| text.matches("//").count() + text.matches("/*").count();
    let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
    comments(after) < comments(before) && letters(after) < letters(before)
}

#[derive(Deserialize)]
struct Workspace {
    #[serde(rename = "workspace_root")]
    root: PathBuf,
    #[serde(rename = "target_directory")]
    target: PathBuf,
    packages: Vec<Package>,
    resolve: Option<Resolve>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    features: Vec<String>,
    deps: Vec<NodeDependency>,
}

#[derive(Deserialize)]
struct NodeDependency {
    pkg: String,
}

impl Workspace {
    fn units(&self) -> impl Iterator<Item = Unit<'_>> {
        self.packages.iter().flat_map(units)
    }
}

fn cargo_output(command: &mut Command, limits: Limits) -> Result<Output> {
    let cargo = PathBuf::from(command.get_program());
    crate::child::output(command, None, limits)
        .with_context(|| format!("cannot run {}", cargo.display()))
}

fn metadata(cargo: &Path, manifest: &Path, args: &[&str]) -> Result<Workspace> {
    let manifest = std::path::absolute(manifest)?;
    let mut command = Command::new(cargo);
    _ = command
        .args(["metadata", "--format-version", "1"])
        .args(args)
        .arg("--manifest-path")
        .arg(&manifest)
        .current_dir(manifest.parent().unwrap_or(&manifest))
        .env("CARGO_TERM_COLOR", "never");
    let output = cargo_output(&mut command, Limits::per_build())?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    let mut found: Workspace =
        serde_json::from_slice(&output.stdout).context("cargo metadata printed invalid JSON")?;
    for target in found.packages.iter_mut().flat_map(|p| &mut p.targets) {
        target.src_path = canonical(&target.src_path);
    }
    Ok(found)
}

fn has_feature(workspace: &Workspace, package: &Package, needed: &str) -> Option<bool> {
    let nodes = &workspace.resolve.as_ref()?.nodes;
    let node = nodes.iter().find(|node| node.id == package.id)?;
    let Some((key, feature)) = needed.split_once('/') else {
        return Some(node.features.iter().any(|on| on == needed));
    };
    let name = package
        .dependencies
        .iter()
        .find(|dep| dep.rename.as_ref().unwrap_or(&dep.name) == key)
        .map(|dep| &dep.name)?;
    let is_named = |id: &str| {
        workspace
            .packages
            .iter()
            .any(|package| package.id == id && package.name == *name)
    };
    let on = node
        .deps
        .iter()
        .filter(|dep| is_named(&dep.pkg))
        .filter_map(|dep| nodes.iter().find(|node| node.id == dep.pkg))
        .any(|node| node.features.iter().any(|on| on == feature));
    Some(on)
}

pub(super) fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn with_target_of_root(cargo: &Path, asked: &Path, mut found: Workspace) -> Result<Workspace> {
    let root = canonical(&found.root);
    let is_configured_below = canonical(asked)
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(&root) && *dir != root)
        .any(|dir| {
            ["config.toml", "config"]
                .iter()
                .any(|name| dir.join(".cargo").join(name).is_file())
        });
    if is_configured_below {
        found.target = metadata(cargo, &root.join("Cargo.toml"), &["--no-deps"])?.target;
    }
    Ok(found)
}

type Broken = Vec<(PathBuf, anyhow::Error)>;

fn workspaces(cargo: &Path, files: &[PathBuf]) -> (Vec<Workspace>, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    let mut known = BTreeSet::new();
    let mut workspaces = Vec::new();
    let mut broken = Vec::new();
    for manifest in manifests {
        if known.contains(&canonical(&manifest)) {
            continue;
        }
        let asked = metadata(cargo, &manifest, &["--no-deps"])
            .and_then(|found| with_target_of_root(cargo, &manifest, found));
        match asked {
            Ok(mut found) => {
                found
                    .packages
                    .iter_mut()
                    .for_each(Package::read_bench_flags);
                known.extend(found.packages.iter().map(|p| canonical(&p.manifest_path)));
                _ = known.insert(canonical(&found.root.join("Cargo.toml")));
                workspaces.push(found);
            }
            Err(error) => broken.push((manifest, error)),
        }
    }
    (workspaces, broken)
}

#[derive(Deserialize)]
struct Event {
    reason: String,
    #[serde(default)]
    package_id: String,
    target: Option<Built>,
    profile: Option<Profile>,
    #[serde(default)]
    filenames: Vec<PathBuf>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Built {
    src_path: PathBuf,
}

#[derive(Deserialize)]
struct Profile {
    test: bool,
}

#[derive(Deserialize)]
struct Suggested {
    message: rustfix::diagnostics::Diagnostic,
}

struct CrateError {
    target: PathBuf,
    path: String,
    text: String,
    stops: bool,
}

type CompileError = (String, String, String);

type FoundKey = (String, String, [usize; 4], String);

struct Offer {
    package: String,
    target: PathBuf,
    suggestion: rustfix::Suggestion,
}

#[derive(Default)]
struct Run {
    found: Vec<Found>,
    known: HashMap<FoundKey, usize>,
    suggestions: Vec<Offer>,
    broken: BTreeMap<CompileError, usize>,
    errors: Vec<CrateError>,
    built: BTreeMap<(PathBuf, bool), Vec<PathBuf>>,
    failed: BTreeMap<String, bool>,
    past_lints: bool,
    unavailable: BTreeSet<UnitKey>,
    failure: Option<Output>,
    refused: bool,
    stopped: bool,
    included: BTreeSet<String>,
}

impl Run {
    fn is_off(&self, target: &Target) -> bool {
        self.unavailable
            .iter()
            .any(|(_, root, _)| *root == target.src_path)
    }

    fn errors_in<'a>(&'a self, target: &'a Target) -> impl Iterator<Item = &'a CrateError> {
        self.errors
            .iter()
            .filter(|error| error.target == target.src_path)
    }

    fn new_errors(&self, known: &BTreeMap<CompileError, usize>) -> BTreeSet<(String, String)> {
        self.broken
            .iter()
            .filter(|(error, count)| known.get(error).is_none_or(|known| *count > known))
            .map(|((package, path, _), _)| (package.clone(), path.clone()))
            .collect()
    }

    fn is_broken(&self, target: &Path) -> bool {
        self.errors
            .iter()
            .any(|error| error.stops && error.target == target)
    }

    fn is_built(&self, unit: &Unit<'_>) -> bool {
        self.built
            .contains_key(&(unit.target.src_path.clone(), unit.test))
    }

    fn only_lints_failed(&self, unit: &Unit<'_>) -> bool {
        let mut errors = self.errors_in(unit.target).peekable();
        errors.peek().is_some()
            && !self.past_lints
            && !errors.any(|error| error.stops)
            && self.failed.get(&unit.failure()) == Some(&false)
    }

    fn finished(&self, unit: &Unit<'_>) -> bool {
        self.is_built(unit) || self.only_lints_failed(unit)
    }

    fn unfinished<'a>(&'a self, workspace: &'a Workspace) -> impl Iterator<Item = Unit<'a>> {
        workspace.units().filter(|unit| {
            self.failure.is_some()
                && !self.finished(unit)
                && !self.unavailable.contains(&unit.key())
        })
    }

    fn unchecked(&self, workspace: &Workspace) -> BTreeSet<UnitKey> {
        self.unfinished(workspace).map(|unit| unit.key()).collect()
    }

    fn has_denied_lint(&self, unit: &Unit<'_>) -> bool {
        self.failed.get(&unit.failure()) == Some(&false)
            && self.errors_in(unit.target).any(|error| !error.stops)
    }

    fn coverage(&self, workspace: &Workspace) -> Coverage {
        let mut coverage = Coverage::default();
        let folder = canonical(&workspace.root);
        for ((root, test), artifacts) in &self.built {
            coverage.add(root.clone(), *test);
            for source in artifacts.iter().flat_map(|artifact| sources(artifact)) {
                coverage.add(canonical(&folder.join(source)), *test);
            }
        }
        for unit in workspace
            .units()
            .filter(|unit| self.only_lints_failed(unit))
        {
            coverage.add(unit.target.src_path.clone(), unit.test);
        }
        coverage
    }

    fn record_error(&mut self, target: &Path, place: Option<&Place<'_>>, message: &Message) {
        if !message.is_error() || message.text.starts_with("aborting due to") {
            return;
        }
        let text = place.map_or_else(
            || message.text.clone(),
            |Place { path, span }| format!("{path}:{}: {}", span.line_start, message.text),
        );
        self.errors.push(CrateError {
            target: canonical(target),
            path: place.map_or_else(String::new, |place| place.path.clone()),
            text,
            stops: message.stops_the_crate(),
        });
    }

    fn record(
        &mut self,
        line: &str,
        (package, target): (String, PathBuf),
        place: Place<'_>,
        message: &Message,
    ) {
        let Place { path, span } = place;
        let code = message.code().unwrap_or("rustc");
        let rule = code
            .strip_prefix("clippy::")
            .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"));
        let severity = if message.is_error() {
            Severity::Error
        } else {
            Severity::Warn
        };
        let key = (
            path.clone(),
            rule.clone(),
            [
                span.line_start,
                span.column_start,
                span.line_end,
                span.column_end,
            ],
            message.text.clone(),
        );
        if let Some(known) = self
            .known
            .get(&key)
            .and_then(|index| self.found.get_mut(*index))
        {
            if severity == Severity::Error {
                known.severity = severity;
            }
            return;
        }
        _ = self.known.insert(key, self.found.len());
        if message.stops_the_crate() {
            let error = (package.clone(), path.clone(), message.text.clone());
            *self.broken.entry(error).or_default() += 1;
        }
        if let Ok(Suggested { message }) = serde_json::from_str(line)
            && let Some(suggestion) = rustfix::collect_suggestions(
                &message,
                &std::collections::HashSet::<String>::new(),
                rustfix::Filter::MachineApplicableOnly,
            )
        {
            self.suggestions.push(Offer {
                package,
                target,
                suggestion,
            });
        }
        self.found.push(Found {
            rule,
            severity,
            path,
            line: span.line_start,
            column: span.column_start,
            end_line: span.line_end,
            end_column: span.column_end,
            message: message.text.clone(),
            fixes: Vec::new(),
        });
    }

    fn errors_that_stop<'a>(&'a self, unit: &Unit<'a>) -> impl Iterator<Item = &'a CrateError> {
        let unit = *unit;
        let waited = unit.package.targets.iter().filter(move |target| {
            let built = self.built.contains_key(&(target.src_path.clone(), false));
            unit.waits_for(target) && !built
        });
        std::iter::once(unit.target)
            .chain(waited)
            .flat_map(|target| self.errors_in(target))
            .filter(|error| error.stops)
    }

    fn reason(&self, output: &Output, unit: &Unit<'_>) -> String {
        self.errors_that_stop(unit)
            .next()
            .map_or_else(|| stopped_by(output, unit), |error| error.text.clone())
    }

    fn is_explained(&self, unit: &Unit<'_>, wanted: &BTreeSet<String>) -> bool {
        self.errors_that_stop(unit)
            .any(|error| wanted.contains(&error.path))
    }
}

fn is_progress(line: &str) -> bool {
    line.starts_with(' ')
        && line.trim_start().split_once(' ').is_some_and(|(verb, _)| {
            matches!(verb, "Checking" | "Compiling" | "Finished" | "Blocking")
        })
}

fn stopped_by(output: &Output, unit: &Unit<'_>) -> String {
    let package = unit.package;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut errors: Vec<(&str, String)> = Vec::new();
    for line in stderr.lines().filter(|line| !line.starts_with("warning: ")) {
        if let Some(first) = line.strip_prefix("error: ") {
            errors.push((first, first.to_owned()));
        } else if let Some((_, whole)) = errors.last_mut().filter(|_| !is_progress(line)) {
            whole.push('\n');
            whole.push_str(line);
        }
    }
    let beside: Vec<String> = units(package)
        .filter(|other| !unit.waits_for(other.target) && other.key() != unit.key())
        .map(|other| other.failure())
        .collect();
    errors.retain(|(first, _)| !beside.iter().any(|failure| first.starts_with(failure)));
    let about = |name: &str| {
        let names = [format!("`{name}`"), format!("`{name} v")];
        errors
            .iter()
            .find(|(first, _)| names.iter().any(|name| first.contains(name)))
    };
    about(&package.name)
        .or_else(|| package.dependencies.iter().find_map(|dep| about(&dep.name)))
        .or_else(|| errors.first())
        .map_or_else(
            || super::reason(output),
            |(_, whole)| whole.trim().to_owned(),
        )
}

#[derive(Deserialize)]
struct Message {
    #[serde(rename = "message")]
    text: String,
    level: String,
    code: Option<Code>,
    spans: Vec<Span>,
    rendered: Option<String>,
}

impl Message {
    fn code(&self) -> Option<&str> {
        self.code.as_ref().map(|code| code.code.as_str())
    }

    fn primary(&self) -> Option<&Span> {
        self.spans.iter().find(|span| span.is_primary)
    }

    fn shown(&self) -> Option<&Span> {
        let primary = self.primary()?;
        self.rendered
            .as_deref()?
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("--> "))
            .find_map(|place| primary.uses().find(|span| span.is_at(place)))
    }

    fn stops_the_crate(&self) -> bool {
        self.is_error() && compile_error(self.code())
    }

    fn is_error(&self) -> bool {
        self.level.starts_with("error")
    }
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

#[derive(Deserialize)]
struct Span {
    file_name: String,
    is_primary: bool,
    line_start: usize,
    line_end: usize,
    column_start: usize,
    column_end: usize,
    expansion: Option<Box<Expansion>>,
}

impl Span {
    fn uses(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |span| {
            span.expansion.as_deref().map(|outer| &outer.span)
        })
    }

    fn is_at(&self, place: &str) -> bool {
        let Self {
            file_name,
            line_start,
            column_start,
            ..
        } = self;
        place == format!("{file_name}:{line_start}:{column_start}")
    }
}

#[derive(Deserialize)]
struct Expansion {
    span: Span,
}

struct Place<'a> {
    path: String,
    span: &'a Span,
}

fn ignored(root: &Path, path: &Path) -> bool {
    Command::new("git")
        .arg("check-ignore")
        .arg("-q")
        .arg(path)
        .current_dir(root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn private_target(root: &Path, workspace: &Path, target: &Path) -> Option<PathBuf> {
    if std::env::var_os("CARGO_TARGET_DIR").is_some() || workspace.join("target").exists() {
        return None;
    }
    if target.exists() {
        return None;
    }
    relative_inside(root, target).and_then(|_| crate::cache::cargo_target(root, workspace))
}

fn relative_inside(root: &Path, path: &Path) -> Option<String> {
    let root = dunce::canonicalize(root).ok()?;
    let mut existing = path;
    let mut rest = Vec::new();
    let base = loop {
        if let Ok(found) = dunce::canonicalize(existing) {
            break found;
        }
        rest.push(existing.file_name()?);
        existing = existing.parent()?;
    };
    let inner = base.strip_prefix(&root).ok()?;
    let parts: Vec<String> = inner
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .chain(
            rest.iter()
                .rev()
                .map(|part| part.to_string_lossy().into_owned()),
        )
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn lockfile_refused(stderr: &str) -> bool {
    stderr.contains("--locked was passed")
}

fn stale_lockfile(root: &Path, lock: &Path) -> Found {
    Found {
        rule: "cargo/lockfile".to_owned(),
        severity: Severity::Error,
        path: crate::engine::relative(root, lock),
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message: "Cargo.lock is out of date with Cargo.toml, so rasp did not lint this workspace; run `cargo update --workspace` here and commit the lockfile".to_owned(),
        fixes: Vec::new(),
    }
}

struct Lockfile<'a> {
    root: &'a Path,
    path: PathBuf,
    existed: bool,
    ignored: bool,
}

impl<'a> Lockfile<'a> {
    fn of(root: &'a Path, workspace: &Workspace) -> Self {
        let path = workspace.root.join("Cargo.lock");
        let existed = path.is_file();
        let ignored = ignored(root, &path);
        if !existed && !ignored {
            crate::child::watch_signals();
            crate::unverified::remove_on_stop(&path);
        }
        Self {
            root,
            path,
            existed,
            ignored,
        }
    }

    const fn is_locked(&self) -> bool {
        self.existed && !self.ignored
    }

    fn args(&self, online: bool) -> Vec<&'static str> {
        let locked = self.is_locked().then_some("--locked");
        let offline = (!online).then_some("--offline");
        locked.into_iter().chain(offline).collect()
    }

    fn refused(&self, output: &Output) -> Option<Found> {
        (self.is_locked()
            && self.path.is_file()
            && !output.status.success()
            && lockfile_refused(&String::from_utf8_lossy(&output.stderr)))
        .then(|| stale_lockfile(self.root, &self.path))
    }
}

impl Drop for Lockfile<'_> {
    fn drop(&mut self) {
        if !self.existed && !self.ignored {
            if self.path.is_file() {
                drop(std::fs::remove_file(&self.path));
            }
            crate::unverified::keep_on_stop(&self.path);
        }
    }
}

const ASK_AGAIN: Duration = Duration::from_millis(50);

fn turn(workspace: &Workspace, writes: bool) -> Result<Option<File>> {
    let Some(path) = crate::cache::cargo_turn(&canonical(&workspace.root)) else {
        return Ok(None);
    };
    let opened = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path);
    let Ok(file) = opened else {
        return Ok(None);
    };
    let lockfile = workspace.root.join("Cargo.lock");
    let mut alone = writes || !lockfile.is_file();
    let limit = Limits::per_build().time_limit();
    let mut waiting = None;
    loop {
        let free = if alone {
            file.try_lock()
        } else {
            file.try_lock_shared()
        };
        match free {
            Err(TryLockError::WouldBlock) => {
                let started = *waiting.get_or_insert_with(|| {
                    drop(writeln!(
                        std::io::stderr().lock(),
                        "waiting for another rasp in {}",
                        workspace.root.display()
                    ));
                    Instant::now()
                });
                if let Some(limit) = limit.filter(|limit| started.elapsed() >= *limit) {
                    bail!(
                        "gave up after {}s waiting for another rasp in {}; run rasp again when it is done, or raise timeout under [limits]",
                        limit.as_secs(),
                        workspace.root.display()
                    );
                }
                std::thread::sleep(ASK_AGAIN);
                continue;
            }
            Err(TryLockError::Error(_)) => return Ok(None),
            Ok(()) => {}
        }
        if alone || lockfile.is_file() {
            crate::journal::recover();
            return Ok(Some(file));
        }
        drop(file.unlock());
        alone = true;
    }
}

struct Names<'a> {
    root: PathBuf,
    workspace: &'a Path,
    wanted: &'a BTreeSet<String>,
    known: HashMap<String, String>,
}

impl<'a> Names<'a> {
    fn new(root: &Path, workspace: &'a Path, wanted: &'a BTreeSet<String>) -> Self {
        Self {
            root: canonical(root),
            workspace,
            wanted,
            known: HashMap::new(),
        }
    }

    fn relative(&mut self, file: &str) -> String {
        if let Some(known) = self.known.get(file) {
            return known.clone();
        }
        let path = self.workspace.join(file);
        let real = crate::engine::relative(&self.root, &canonical(&path));
        let name = if self.wanted.contains(&real) {
            real
        } else {
            crate::engine::relative(&self.root, &without_dots(&path))
        };
        drop(self.known.insert(file.to_owned(), name.clone()));
        name
    }

    fn is_wanted(&mut self, source: &Path) -> bool {
        let path = self.relative(&source.to_string_lossy());
        self.wanted.contains(&path)
    }

    fn place<'s>(&mut self, message: &'s Message) -> Option<Place<'s>> {
        let primary = message.primary()?;
        for span in message.shown().into_iter().chain(primary.uses()) {
            let path = self.relative(&span.file_name);
            if !Path::new(&path).has_root() {
                return Some(Place { path, span });
            }
        }
        Some(Place {
            path: self.relative(&primary.file_name),
            span: primary,
        })
    }
}

struct Check<'a> {
    cargo: &'a Path,
    root: &'a Path,
    workspace: &'a Workspace,
    wanted: &'a BTreeSet<String>,
    asked: &'a [Asked<'a>],
    online: bool,
    deadline: Option<Instant>,
    is_one_of_several: bool,
}

impl Check<'_> {
    fn run(&self) -> Result<Run> {
        let lock = Lockfile::of(self.root, self.workspace);
        let mut clippy = Command::new(self.cargo);
        _ = clippy.arg("clippy");
        let mut run = self.output(clippy, &lock)?;
        run.unavailable = self.unavailable(&run, &lock);
        if self.is_cut_short(&run)
            && let Some(command) = past_denied_lints(self.cargo)
        {
            match self.output(command, &lock) {
                Ok(mut whole) if !whole.refused => {
                    whole.unavailable.clone_from(&run.unavailable);
                    whole.past_lints = true;
                    let left = whole.unchecked(self.workspace);
                    if left.is_subset(&run.unchecked(self.workspace)) {
                        return Ok(whole);
                    }
                }
                Ok(_) => {}
                Err(error) => run.stopped = error.is::<crate::child::Stopped>(),
            }
        }
        Ok(run)
    }

    fn settle(
        &self,
        sources: &mut Sources,
        trial: &mut Trial<Fix>,
        known: &Broke,
        runs_left: &mut usize,
    ) -> Result<Ended> {
        let mut last = None;
        while let Some((kept, group)) = trial.next() {
            match write_fixes(self.root, sources, kept, group) {
                Written::All => {}
                Written::Without(left) => {
                    trial.leave_out(|fix| left.contains(&fix.path));
                    continue;
                }
                Written::Changed => return Ok(Ended::Changed),
            }
            if sources.values().all(Source::is_verified) {
                trial.accept();
                continue;
            }
            if *runs_left == 0 || self.deadline.is_some_and(|end| Instant::now() >= end) {
                return Ok(Ended::TooLong);
            }
            *runs_left -= 1;
            let read = texts(self.root, self.wanted);
            let offered = match self.run() {
                Ok(run) if !run.refused => run,
                Err(error) if error.is::<crate::child::Stopped>() => {
                    return Err(error.context("the fixes of clippy could not be checked"));
                }
                _ => return Ok(Ended::Unchecked),
            };
            let new = known.new_in(&offered, self.workspace);
            if new.is_empty() {
                let mut verified = Vec::new();
                for (path, source) in &mut *sources {
                    source.verified.clone_from(&source.written);
                    verified.push(self.root.join(path));
                }
                crate::unverified::settle(verified.iter().map(PathBuf::as_path));
                trial.accept();
                last = Some(Box::new(Checked { read, offered }));
            } else if new.errors.is_empty() {
                return Ok(Ended::Unchecked);
            } else {
                trial.reject(|fix| new.suspicion(fix, sources));
            }
        }
        Ok(Ended::Settled(last))
    }

    fn is_cut_short(&self, run: &Run) -> bool {
        let denied: Vec<Unit<'_>> = self
            .workspace
            .units()
            .filter(|unit| run.has_denied_lint(unit))
            .collect();
        if denied.is_empty() {
            return false;
        }
        let unfinished: Vec<Unit<'_>> = run.unfinished(self.workspace).collect();
        if unfinished
            .iter()
            .any(|unit| !run.failed.contains_key(&unit.failure()))
        {
            return true;
        }
        let coverage = run.coverage(self.workspace);
        self.asked.iter().any(|asked| {
            !coverage.has(&asked.file)
                && denied
                    .iter()
                    .chain(&unfinished)
                    .any(|unit| asked.is_held_by(unit))
        })
    }

    fn output(&self, mut command: Command, lock: &Lockfile<'_>) -> Result<Run> {
        let workspace = self.workspace;
        _ = command
            .args([
                "--workspace",
                "--all-targets",
                "--keep-going",
                "--message-format=json",
            ])
            .args(lock.args(self.online))
            .current_dir(&workspace.root)
            .env("CARGO_TERM_COLOR", "never");
        if let Some(target) = private_target(self.root, &workspace.root, &workspace.target) {
            _ = command.arg("--target-dir").arg(target);
        }
        let mut limits = Limits::per_build();
        if let Some(deadline) = self.deadline {
            limits = limits.within(deadline.saturating_duration_since(Instant::now()));
        }
        let output = cargo_output(&mut command, limits)?;
        if let Some(found) = lock.refused(&output) {
            return Ok(Run {
                found: vec![found],
                refused: true,
                ..Run::default()
            });
        }
        let members: BTreeSet<&str> = workspace
            .packages
            .iter()
            .map(|package| package.id.as_str())
            .collect();
        let mut run = Run::default();
        let mut names = Names::new(self.root, &workspace.root, self.wanted);
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Ok(event) = serde_json::from_str::<Event>(line) else {
                continue;
            };
            if event.reason == "compiler-artifact" {
                if members.contains(event.package_id.as_str())
                    && let (Some(target), Some(profile)) = (event.target, event.profile)
                {
                    run.built
                        .entry((target.src_path, profile.test))
                        .or_default()
                        .extend(event.filenames);
                }
            } else if event.reason == "compiler-message"
                && let Some(message) = event.message
                && (message.is_error() || message.level == "warning")
            {
                let place = names.place(&message);
                let target = event.target.map(|target| target.src_path);
                if let Some(target) = &target {
                    run.record_error(target, place.as_ref(), &message);
                    if let Some(place) = &place
                        && Path::new(&place.path)
                            .extension()
                            .is_none_or(|extension| extension != "rs")
                        && !Path::new(&place.path).has_root()
                        && names.is_wanted(target)
                    {
                        _ = run.included.insert(place.path.clone());
                    }
                }
                if let Some(place) = place {
                    let from = (event.package_id, target.unwrap_or_default());
                    run.record(line, from, place, &message);
                }
            }
        }
        run.built = run
            .built
            .into_iter()
            .map(|((path, test), artifacts)| ((canonical(&path), test), artifacts))
            .collect();
        if !output.status.success() {
            run.failed = failed_units(&String::from_utf8_lossy(&output.stderr));
            run.failure = Some(output);
        }
        Ok(run)
    }

    fn unavailable(&self, run: &Run, lock: &Lockfile<'_>) -> BTreeSet<UnitKey> {
        let optional: Vec<Unit<'_>> = run
            .unfinished(self.workspace)
            .filter(|unit| {
                !unit.target.required_features.is_empty()
                    && !run.failed.contains_key(&unit.failure())
            })
            .collect();
        if optional.is_empty() {
            return BTreeSet::new();
        }
        let manifest = self.workspace.root.join("Cargo.toml");
        let Ok(resolved) = metadata(self.cargo, &manifest, &lock.args(self.online)) else {
            return BTreeSet::new();
        };
        let is_off = |unit: &Unit<'_>| {
            unit.target
                .required_features
                .iter()
                .any(|needed| has_feature(&resolved, unit.package, needed) == Some(false))
        };
        optional
            .iter()
            .filter(|unit| is_off(unit))
            .map(Unit::key)
            .collect()
    }
}

pub(crate) fn available() -> bool {
    program("RASP_CARGO", "cargo").is_some()
}

const FIX_PASSES: usize = 4;

const FIX_BUILDS: u32 = 2;

const MOST_RUNS: usize = 64;

type Texts = HashMap<String, u128>;

fn texts(root: &Path, wanted: &BTreeSet<String>) -> Texts {
    wanted
        .iter()
        .filter_map(|path| {
            let text = std::fs::read(root.join(path)).ok()?;
            Some((path.clone(), XxHash3_128::oneshot(&text)))
        })
        .collect()
}

struct Checked {
    read: Texts,
    offered: Run,
}

enum Ended {
    Settled(Option<Box<Checked>>),
    TooLong,
    Unchecked,
    Changed,
}

struct Broke {
    errors: BTreeMap<CompileError, usize>,
    unchecked: BTreeSet<UnitKey>,
}

struct NewlyBroken {
    errors: BTreeSet<(String, String)>,
    unchecked: BTreeSet<UnitKey>,
}

impl Broke {
    fn new_in(&self, run: &Run, workspace: &Workspace) -> NewlyBroken {
        NewlyBroken {
            errors: run.new_errors(&self.errors),
            unchecked: &run.unchecked(workspace) - &self.unchecked,
        }
    }
}

impl NewlyBroken {
    fn is_empty(&self) -> bool {
        self.errors.is_empty() && self.unchecked.is_empty()
    }

    fn suspicion(&self, fix: &Fix, sources: &Sources) -> Suspicion {
        if self.errors.iter().any(|(_, path)| *path == fix.path) {
            return Suspicion::File;
        }
        let is_in_package = sources.get(&fix.path).is_some_and(|source| {
            let errors = self.errors.iter().map(|(package, _)| package);
            let unchecked = self.unchecked.iter().map(|(package, _, _)| package);
            errors
                .chain(unchecked)
                .any(|package| *package == source.package)
        });
        if is_in_package {
            Suspicion::Package
        } else {
            Suspicion::None
        }
    }
}

struct Source {
    package: String,
    read: String,
    verified: String,
    written: String,
    unsaved: Option<Unsaved>,
}

impl Source {
    fn is_verified(&self) -> bool {
        self.written == self.verified
    }

    fn with<'f>(&self, fixes: impl Iterator<Item = &'f Fix>) -> std::io::Result<String> {
        let mut code = rustfix::CodeFix::new(&self.read);
        for fix in fixes {
            drop(code.apply(&fix.suggestion));
        }
        code.finish().map_err(std::io::Error::other)
    }

    fn is_in_place(&self, file: &Path) -> bool {
        self.is_verified() && std::fs::read(file).is_ok_and(|now| now == self.verified.as_bytes())
    }

    fn applied<'f>(&self, fixes: impl Iterator<Item = &'f Fix>) -> Vec<&'f Fix> {
        let mut code = rustfix::CodeFix::new(&self.read);
        fixes
            .filter(|fix| code.apply(&fix.suggestion).is_ok())
            .collect()
    }

    fn take_back(&mut self, file: &Path) -> Result<(), Unsaved> {
        if self.is_verified() {
            return Ok(());
        }
        let unsaved = |reason| Unsaved::new(file, reason);
        let now = std::fs::read(file).map_err(unsaved)?;
        let (verified, written) = (self.verified.as_bytes(), self.written.as_bytes());
        let is_ours = now == written || now == verified;
        let text = crate::unverified::taken_out(verified, written, &now);
        let is_taken_out = text.is_some();
        if let Some(text) = text.filter(|text| *text != now) {
            crate::write::update(file, &now, text).map_err(unsaved)?;
        }
        self.written.clone_from(&self.verified);
        crate::unverified::settle([file]);
        if !is_ours {
            let reason = if is_taken_out {
                "the file changed while rasp tried a fix in it, so rasp took that fix back; run rasp again"
            } else {
                "the file changed while rasp tried a fix in it, so rasp left it alone; check that it still compiles"
            };
            return Err(unsaved(std::io::Error::other(reason)));
        }
        Ok(())
    }

    fn write(&mut self, file: &Path, text: String) -> Result<(), Unsaved> {
        if text == self.written {
            return Ok(());
        }
        self.take_back(file)?;
        if text != self.verified {
            let saved = crate::unverified::add(file, &self.verified, &text)
                .and_then(|()| crate::write::update(file, &self.verified, &text));
            if let Err(error) = saved {
                crate::unverified::settle([file]);
                return Err(Unsaved::new(file, error));
            }
            self.written = text;
        }
        Ok(())
    }
}

type Sources = BTreeMap<String, Source>;

struct Fix {
    path: String,
    suggestion: rustfix::Suggestion,
}

impl Item for Fix {
    fn file(&self) -> &str {
        &self.path
    }
}

impl Fix {
    fn replacements(&self) -> impl Iterator<Item = (Range<usize>, &str)> {
        let solutions = self.suggestion.solutions.iter();
        solutions
            .flat_map(|solution| &solution.replacements)
            .map(|change| (change.snippet.range.clone(), change.replacement.as_str()))
    }
}

#[derive(PartialEq, Eq)]
struct Refused {
    path: String,
    start: usize,
    changes: Vec<(usize, String)>,
}

impl Refused {
    fn new(fix: &Fix) -> Self {
        let changes = fix.replacements();
        Self {
            path: fix.path.clone(),
            start: fix
                .replacements()
                .map(|(range, _)| range.start)
                .min()
                .unwrap_or(0),
            changes: changes
                .map(|(range, text)| (range.len(), text.to_owned()))
                .collect(),
        }
    }

    fn move_past(&mut self, applied: &[&Fix]) {
        let (mut added, mut removed) = (0, 0);
        for (range, text) in applied.iter().flat_map(|fix| fix.replacements()) {
            if range.end <= self.start {
                added += text.len();
                removed += range.len();
            }
        }
        self.start = (self.start + added).saturating_sub(removed);
    }
}

enum Written {
    All,
    Without(BTreeSet<String>),
    Changed,
}

fn write_fixes(root: &Path, sources: &mut Sources, kept: &[Fix], group: &[Fix]) -> Written {
    let mut left = BTreeSet::new();
    for (path, source) in sources {
        if source.unsaved.is_some() {
            continue;
        }
        let file = root.join(path);
        let fixes = kept.iter().chain(group).filter(|fix| fix.path == *path);
        let saved = source
            .with(fixes)
            .map_err(|error| Unsaved::new(&file, error))
            .and_then(|text| source.write(&file, text));
        if let Err(error) = saved {
            source.unsaved = Some(error);
            if !source.is_in_place(&file) {
                return Written::Changed;
            }
            _ = left.insert(path.clone());
        }
    }
    if left.is_empty() {
        Written::All
    } else {
        Written::Without(left)
    }
}

fn take_back(root: &Path, sources: &mut Sources) -> bool {
    let mut is_done = true;
    for (path, source) in sources {
        if let Err(error) = source.take_back(&root.join(path)) {
            is_done = false;
            _ = source.unsaved.get_or_insert(error);
        }
    }
    is_done
}

fn note_not_applied<'a>(
    fixed: &mut super::Fixed,
    paths: impl Iterator<Item = &'a String>,
    reason: impl Fn(&str, &str) -> String,
) {
    let mut counts: BTreeMap<&String, usize> = BTreeMap::new();
    for path in paths {
        *counts.entry(path).or_default() += 1;
    }
    for (path, count) in counts {
        let (subject, object) = match count {
            1 => ("a fix of clippy was".to_owned(), "it"),
            _ => (format!("{count} fixes of clippy were"), "them"),
        };
        fixed.note(format!("{subject} {}", reason(path, object)));
    }
}

pub(crate) fn fix(root: &Path, files: &[PathBuf], online: bool) -> super::Fixed {
    let mut fixed = super::Fixed::default();
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return fixed;
    };
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut changed = BTreeSet::new();
    let (workspaces, broken) = workspaces(&cargo, files);
    for (manifest, error) in broken {
        let manifest = crate::engine::relative(root, &manifest);
        fixed.fail(error.context(format!("clippy could not fix {manifest}")));
    }
    let is_one_of_several = workspaces.len() > 1;
    for workspace in workspaces {
        let _turn = match turn(&workspace, true) {
            Ok(turn) => turn,
            Err(error) => {
                fixed.fail(error);
                continue;
            }
        };
        let deadline = Limits::per_build()
            .time_limit()
            .and_then(|time| Instant::now().checked_add(time.saturating_mul(FIX_BUILDS)));
        let check = Check {
            cargo: &cargo,
            root,
            workspace: &workspace,
            wanted: &wanted,
            asked: &asked(&workspace, files),
            online,
            deadline,
            is_one_of_several,
        };
        let mut refused = Vec::new();
        let ended = fix_workspace(&check, &mut changed, &mut refused, &mut fixed);
        note_not_applied(
            &mut fixed,
            refused.iter().map(|fix: &Refused| &fix.path),
            |path, object| {
                format!("left out of {path}, because the code does not compile with {object}")
            },
        );
        if let Err(error) = ended {
            fixed.fail(error);
        }
    }
    fixed.files += changed.len();
    fixed
}

fn fix_workspace(
    check: &Check<'_>,
    changed: &mut BTreeSet<String>,
    refused: &mut Vec<Refused>,
    outcome: &mut super::Fixed,
) -> Result<()> {
    let read = texts(check.root, check.wanted);
    let offered = check.run().with_context(|| {
        let manifest = check.workspace.root.join("Cargo.toml");
        let manifest = crate::engine::relative(check.root, &manifest);
        format!("clippy could not fix {manifest}")
    })?;
    let known = Broke {
        errors: offered.broken.clone(),
        unchecked: offered.unchecked(check.workspace),
    };
    let mut current = Checked { read, offered };
    let mut runs_left = MOST_RUNS;
    let mut left = BTreeSet::new();
    for _ in 0..FIX_PASSES {
        let mut saved = BTreeMap::new();
        let (mut sources, mut fixes) = offers(check, &current, refused, &left, &mut saved);
        for (path, error) in saved {
            outcome.fail(Unsaved::new(&check.root.join(&path), error));
            _ = left.insert(path);
        }
        sources.retain(|path, _| {
            let file = check.root.join(path);
            let Err(error) = File::options().write(true).open(&file) else {
                return true;
            };
            _ = left.insert(path.clone());
            outcome.fail(Unsaved::new(&file, error));
            false
        });
        fixes.retain(|fix| sources.contains_key(&fix.path));
        let mut trial = Trial::new(fixes);
        let ended = check.settle(&mut sources, &mut trial, &known, &mut runs_left);
        let is_taken_back = take_back(check.root, &mut sources);
        let mut settled = trial.end();
        let was_changed = matches!(ended, Ok(Ended::Changed));
        refused.extend(settled.refused.iter().map(Refused::new));
        for (path, mut source) in sources {
            let file = check.root.join(&path);
            let is_lost =
                (was_changed || source.verified != source.read) && !source.is_in_place(&file);
            let changed_since = || is_lost.then(|| Unsaved::new(&file, crate::write::changed()));
            if let Some(error) = source.unsaved.take().or_else(changed_since) {
                settled.open.retain(|fix| fix.path != path);
                _ = left.insert(path.clone());
                outcome.fail(error);
            }
            if is_lost {
                continue;
            }
            if source.verified == source.read {
                continue;
            }
            let kept = settled.kept.iter().filter(|fix| fix.path == path);
            let kept = source.applied(kept);
            for fix in refused.iter_mut().filter(|fix| fix.path == path) {
                fix.move_past(&kept);
            }
            _ = changed.insert(path);
        }
        let reason = match ended? {
            Ended::Settled(Some(checked)) if is_taken_back => {
                current = *checked;
                continue;
            }
            Ended::Settled(_) => break,
            Ended::Changed => {
                "another file changed or could not be restored while rasp tried the fixes"
            }
            Ended::TooLong => "rasp stopped looking for the ones that break the code",
            Ended::Unchecked => "cargo stopped before it had checked the code",
        };
        note_not_applied(
            outcome,
            settled.open.iter().map(|fix| &fix.path),
            |path, _| format!("not applied to {path}, because {reason}"),
        );
        break;
    }
    Ok(())
}

fn offers(
    check: &Check<'_>,
    Checked { read, offered }: &Checked,
    refused: &[Refused],
    left: &BTreeSet<String>,
    saved: &mut BTreeMap<String, std::io::Error>,
) -> (Sources, Vec<Fix>) {
    let root = check.root;
    let mut names = Names::new(root, &check.workspace.root, check.wanted);
    let unfinished: Vec<Unit<'_>> = offered.unfinished(check.workspace).collect();
    let ours: BTreeSet<String> = check
        .asked
        .iter()
        .map(|asked| crate::engine::relative(root, asked.name))
        .collect();
    let unsure: BTreeSet<String> = check
        .asked
        .iter()
        .filter(|asked| {
            let mut holders = asked.holders.iter();
            holders.any(|target| offered.is_broken(&target.src_path))
                || unfinished.iter().any(|unit| asked.is_held_by(unit))
        })
        .map(|asked| crate::engine::relative(root, asked.name))
        .collect();
    let mut sources = Sources::new();
    let mut fixes = Vec::new();
    for offer in offered.suggestions.iter().rev() {
        if offered.is_broken(&canonical(&offer.target)) {
            continue;
        }
        let paths: BTreeSet<String> = offer
            .suggestion
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .map(|replacement| names.relative(&replacement.snippet.file_name))
            .collect();
        let mut paths = paths.into_iter();
        let (Some(path), None) = (paths.next(), paths.next()) else {
            continue;
        };
        if !read.contains_key(&path)
            || left.contains(&path)
            || saved.contains_key(&path)
            || (check.is_one_of_several && !ours.contains(&path))
            || unsure.contains(&path)
        {
            continue;
        }
        let fix = Fix {
            path: path.clone(),
            suggestion: offer.suggestion.clone(),
        };
        if refused.contains(&Refused::new(&fix)) {
            continue;
        }
        if let Entry::Vacant(entry) = sources.entry(path) {
            let is_read = |text: &String| {
                read.get(entry.key()) == Some(&XxHash3_128::oneshot(text.as_bytes()))
            };
            let text = match std::fs::read_to_string(root.join(entry.key())) {
                Ok(text) if is_read(&text) => text,
                now => {
                    let error = now.err().unwrap_or_else(crate::write::changed);
                    drop(saved.insert(entry.key().clone(), error));
                    continue;
                }
            };
            _ = entry.insert(Source {
                package: offer.package.clone(),
                verified: text.clone(),
                written: text.clone(),
                read: text,
                unsaved: None,
            });
        }
        fixes.push(fix);
    }
    fixes.sort_by(|a, b| a.path.cmp(&b.path));
    (sources, fixes)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let mut linted = Linted::default();
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return linted;
    };
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let failure = |manifest: &Path, reason: String, stopped: bool| FileFailure {
        tool: "clippy",
        path: crate::engine::relative(root, manifest),
        reason,
        stopped,
    };
    let (workspaces, broken) = workspaces(&cargo, files);
    for (manifest, error) in broken {
        let stopped = error.is::<crate::child::Stopped>();
        let failure = failure(&manifest, format!("{error:#}"), stopped);
        if stopped {
            linted.unchecked.push(failure);
        } else {
            linted.failed.push(failure);
        }
    }
    let mut left_out = LeftOut::default();
    for workspace in &workspaces {
        let _turn = match turn(workspace, false) {
            Ok(turn) => turn,
            Err(error) => {
                let manifest = workspace.root.join("Cargo.toml");
                linted
                    .unchecked
                    .push(failure(&manifest, error.to_string(), false));
                continue;
            }
        };
        let asked = asked(workspace, files);
        let check = Check {
            cargo: &cargo,
            root,
            workspace,
            wanted: &wanted,
            asked: &asked,
            online,
            deadline: None,
            is_one_of_several: false,
        };
        match check.run() {
            Ok(run) => {
                let coverage = run.coverage(workspace);
                for (manifest, reason) in unchecked(workspace, &run, &asked, &coverage, &wanted) {
                    let failure = failure(&manifest, reason, run.stopped);
                    if run.stopped {
                        linted.unchecked.push(failure);
                    } else {
                        linted.failed.push(failure);
                    }
                }
                if !run.refused {
                    left_out.add(workspace, &run, &asked, &coverage);
                }
                linted.found.extend(run.found.into_iter().filter(|item| {
                    item.rule == "cargo/lockfile"
                        || wanted.contains(&item.path)
                        || run.included.contains(&item.path)
                }));
            }
            Err(error) => {
                let manifest = workspace.root.join("Cargo.toml");
                let reason = format!("{error:#}");
                let stopped = error.is::<crate::child::Stopped>();
                let failure = failure(&manifest, reason, stopped);
                if stopped {
                    linted.unchecked.push(failure);
                } else {
                    linted.failed.push(failure);
                }
            }
        }
    }
    left_out.note(root);
    linted
}

struct Asked<'a> {
    file: PathBuf,
    name: &'a Path,
    holders: Vec<&'a Target>,
}

impl Asked<'_> {
    fn is_held_by(&self, unit: &Unit<'_>) -> bool {
        self.holders
            .iter()
            .any(|held| std::ptr::eq(*held, unit.target))
    }
}

fn asked<'a>(workspace: &'a Workspace, files: &'a [PathBuf]) -> Vec<Asked<'a>> {
    let members: BTreeMap<PathBuf, &Package> = workspace
        .packages
        .iter()
        .map(|package| (canonical(&package.manifest_path), package))
        .collect();
    let workspace_manifest = canonical(&workspace.root.join("Cargo.toml"));
    let mut packages: HashMap<&Path, Option<Vec<&Target>>> = HashMap::new();
    let mut asked = Vec::new();
    for name in files {
        let targets = packages
            .entry(name.parent().unwrap_or(name))
            .or_insert_with(|| {
                let manifest = canonical(&manifest(name)?);
                match members.get(&manifest) {
                    Some(package) => Some(package.targets.iter().collect()),
                    None if manifest == workspace_manifest => {
                        Some(workspace.packages.iter().flat_map(|p| &p.targets).collect())
                    }
                    None => None,
                }
            });
        if let Some(targets) = targets {
            let file = canonical(name);
            let holders = holders(&file, targets.iter().copied());
            asked.push(Asked {
                file,
                name,
                holders,
            });
        }
    }
    asked
}

fn unchecked(
    workspace: &Workspace,
    run: &Run,
    asked: &[Asked<'_>],
    coverage: &Coverage,
    wanted: &BTreeSet<String>,
) -> Vec<(PathBuf, String)> {
    let Some(output) = &run.failure else {
        return Vec::new();
    };
    if run.built.is_empty() && run.errors.is_empty() {
        let reason = super::reason_from(output, "error");
        return vec![(
            workspace.root.join("Cargo.toml"),
            format!("cargo clippy failed: {reason}"),
        )];
    }
    let unfinished: Vec<Unit<'_>> = run.unfinished(workspace).collect();
    let mut missed: BTreeMap<&str, Unit<'_>> = BTreeMap::new();
    for asked in asked {
        let Asked { file, holders, .. } = asked;
        let holds = |unit: &Unit<'_>| asked.is_held_by(unit);
        let known = coverage.has(file)
            || unfinished.iter().any(holds)
            || holders.iter().any(|target| run.is_off(target));
        for unit in unfinished.iter().filter(|unit| !known || holds(unit)) {
            if !coverage.covers(file, unit.test) && !run.is_explained(unit, wanted) {
                _ = missed.entry(&unit.package.id).or_insert(*unit);
            }
        }
    }
    missed
        .into_values()
        .map(|unit| {
            (
                unit.package.manifest_path.clone(),
                run.reason(output, &unit),
            )
        })
        .collect()
}

#[derive(Default)]
struct LeftOut<'a> {
    alone: Vec<&'a Path>,
    stopped: Vec<&'a Path>,
}

impl<'a> LeftOut<'a> {
    fn add(&mut self, workspace: &Workspace, run: &Run, asked: &[Asked<'a>], coverage: &Coverage) {
        let unfinished: Vec<Unit<'_>> = run.unfinished(workspace).collect();
        for asked in asked {
            let holds = |unit: &Unit<'_>| asked.is_held_by(unit);
            if coverage.has(&asked.file) || unfinished.iter().any(holds) {
                continue;
            }
            let mut units = workspace.units();
            if units.any(|unit| run.only_lints_failed(&unit) && holds(&unit)) {
                self.stopped.push(asked.name);
            } else {
                self.alone.push(asked.name);
            }
        }
    }

    fn note(&self, root: &Path) {
        let named = |files: &[&Path]| {
            let first = files
                .iter()
                .map(|file| crate::engine::relative(root, file))
                .min()?;
            Some(match files.len() {
                1 => (first, "it"),
                count => (format!("{count} Rust files, such as {first}"), "them"),
            })
        };
        let alone = named(&self.alone).map(|(names, them)| {
            format!(
                "clippy did not check {names}: no target includes {them} with the default features on this platform"
            )
        });
        let stopped = named(&self.stopped).map(|(names, them)| {
            format!(
                "clippy may not have checked {names}: a denied lint stopped it before it told whether a target includes {them}"
            )
        });
        NOTES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(alone.into_iter().chain(stopped));
    }
}

pub(crate) fn hidden_stop(item: &Found, level: Severity) -> Option<FileFailure> {
    let stops = item.rule == "cargo/lockfile"
        || item
            .rule
            .strip_prefix("rustc/")
            .is_some_and(|code| compile_error(Some(code).filter(|code| *code != "rustc")));
    (stops && item.severity == Severity::Error && level != Severity::Error).then(|| FileFailure {
        tool: "clippy",
        path: item.path.clone(),
        reason: format!(
            "line {}: {} (your config lowers {}, but it stops clippy)",
            item.line, item.message, item.rule
        ),
        stopped: false,
    })
}

#[cfg(test)]
mod tests {
    use super::{lockfile_refused, relative_inside};

    #[test]
    fn a_target_dir_is_inside_the_root_however_either_path_is_spelled() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().to_path_buf();
        let canonical = dunce::canonicalize(&plain).unwrap();
        std::fs::create_dir_all(plain.join("helper")).unwrap();
        let wanted = Some("helper/target".to_owned());
        assert_eq!(
            relative_inside(&plain, &canonical.join("helper").join("target")),
            wanted
        );
        assert_eq!(
            relative_inside(&canonical, &plain.join("helper").join("target")),
            wanted
        );
        assert_eq!(
            relative_inside(&plain, &plain.join("helper").join("target")),
            wanted
        );
        assert_eq!(
            relative_inside(&plain, &plain.join("target")),
            Some("target".to_owned())
        );
        if let Ok(verbatim) = std::fs::canonicalize(&plain) {
            assert_eq!(
                relative_inside(&verbatim, &plain.join("helper").join("target")),
                wanted
            );
        }
        let outside = tempfile::tempdir().unwrap();
        assert_eq!(
            relative_inside(&plain, &outside.path().join("target")),
            None
        );
        assert_eq!(relative_inside(&plain, &plain), None);
    }

    #[test]
    fn a_refused_lockfile_update_is_seen_in_old_and_new_cargo_wording() {
        assert!(lockfile_refused(
            "error: the lock file /repo/Cargo.lock needs to be updated but --locked was passed to prevent this\nIf you want to try to generate the lock file without accessing the network, remove the --locked flag and use --offline instead."
        ));
        assert!(lockfile_refused(
            "error: cannot update the lock file /repo/Cargo.lock because --locked was passed to prevent this\nhelp: to generate the lock file without accessing the network, remove the --locked flag and use --offline instead."
        ));
        assert!(!lockfile_refused(
            "error: could not compile `demo` (lib) due to 1 previous error"
        ));
    }
}
