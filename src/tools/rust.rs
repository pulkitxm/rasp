use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;
use twox_hash::XxHash3_128;

use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Fixed, Found, digests};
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
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        program("RASP_RUSTFMT", "rustfmt").is_some() || program("RASP_RUSTUP", "rustup").is_some()
    })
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
    crate::child::output(&mut command, Some(stdin), crate::child::Limits::per_file(1))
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
    nearest_config(&std::path::absolute(path).ok()?, |config| {
        std::fs::metadata(config).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
    })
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
        && keeps_line_endings(rustfmt, &file_dir(path))
    {
        return Ok(text.to_owned());
    }
    Ok(formatted)
}

fn nearest_config(path: &Path, usable: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .flat_map(|dir| CONFIGS.map(|name| dir.join(name)))
        .find(|config| usable(config))
}

type LineEndings = HashMap<(PathBuf, Option<PathBuf>), Arc<OnceLock<bool>>>;

fn keeps_line_endings(rustfmt: &Path, dir: &Path) -> bool {
    static KEEPS: LazyLock<Mutex<LineEndings>> = LazyLock::new(Mutex::default);
    let config = nearest_config(&dir.join("lib.rs"), Path::is_file);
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
            .arg(dir.join("lib.rs"))
            .env("RUSTUP_AUTO_INSTALL", "0")
            .current_dir(dir)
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
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    dependencies: Vec<Dependency>,
    #[serde(default)]
    features: BTreeMap<String, Vec<String>>,
    #[serde(skip)]
    enabled: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    rename: Option<String>,
    kind: Option<String>,
    target: Option<String>,
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    features: Vec<String>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    src_path: PathBuf,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Dependency {
    fn known_as(&self) -> &str {
        self.rename.as_ref().unwrap_or(&self.name)
    }

    fn is_used(&self, platform: Option<&Platform>) -> bool {
        let here = match (&self.target, platform) {
            (Some(target), Some(platform)) => platform.meets(target),
            _ => true,
        };
        here && self.kind.as_deref() != Some("build")
    }
}

struct Platform {
    triple: String,
    settings: BTreeSet<String>,
}

impl Platform {
    fn here(root: &Path) -> Option<Self> {
        let rustc = program("RUSTC", "rustc")?;
        let run = |args: &[&str]| {
            let output = Command::new(&rustc).args(args).current_dir(root).output();
            let output = output.ok().filter(|output| output.status.success())?;
            String::from_utf8(output.stdout).ok()
        };
        let version = run(&["-vV"])?;
        Some(Self {
            triple: version
                .lines()
                .find_map(|line| line.strip_prefix("host: "))?
                .trim()
                .to_owned(),
            settings: run(&["--print", "cfg"])?
                .lines()
                .map(str::to_owned)
                .collect(),
        })
    }

    fn meets(&self, target: &str) -> bool {
        inside(target, "cfg").map_or_else(|| target == self.triple, |cfg| self.holds(cfg))
    }

    fn holds(&self, condition: &str) -> bool {
        if let Some(inner) = inside(condition, "not") {
            return !self.holds(inner.trim_end_matches(','));
        }
        if let Some(inner) = inside(condition, "all") {
            return conditions(inner).iter().all(|part| self.holds(part));
        }
        if let Some(inner) = inside(condition, "any") {
            return conditions(inner).iter().any(|part| self.holds(part));
        }
        let setting: String = condition.split_whitespace().collect();
        setting == "true" || self.settings.contains(&setting)
    }
}

fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.trim().strip_prefix(name)?.trim_start();
    Some(rest.strip_prefix('(')?.strip_suffix(')')?.trim())
}

fn conditions(text: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    text.split(|letter| {
        match letter {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        letter == ',' && depth == 0
    })
    .map(str::trim)
    .filter(|part| !part.is_empty())
    .collect()
}

impl Package {
    fn builds(&self, target: &Target) -> bool {
        let tested = target.test || !target.is(&["test"]);
        tested
            && target
                .required_features
                .iter()
                .all(|feature| self.enabled.contains(feature))
    }
}

impl Target {
    fn is(&self, kinds: &[&str]) -> bool {
        self.kind.iter().any(|kind| kinds.contains(&kind.as_str()))
    }

    fn is_compiled_as(&self, compile: &str) -> bool {
        let kind = ["bin", "test", "bench", "example"]
            .into_iter()
            .find(|kind| self.is(&[kind]));
        match kind {
            Some(kind) => compile.starts_with(&format!("({kind} \"{}\"", self.name)),
            None if self.is(&["custom-build"]) => compile.starts_with("(build script"),
            None => compile.starts_with("(lib"),
        }
    }
}

fn plain(cargo: &Path) -> Command {
    let mut command = Command::new(cargo);
    _ = command
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "never")
        .env("CARGO_TERM_VERBOSE", "false");
    command
}

fn metadata(cargo: &Path, manifest: &Path) -> Result<Workspace> {
    let manifest = std::path::absolute(manifest)?;
    let mut found = metadata_from(cargo, &manifest)?;
    let root = canonical(&found.root);
    let configured = |dir: &Path| {
        ["config.toml", "config"]
            .iter()
            .any(|name| dir.join(".cargo").join(name).is_file())
    };
    let below_root = canonical(&manifest)
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(&root) && *dir != root)
        .any(configured);
    if below_root {
        found.target = metadata_from(cargo, &root.join("Cargo.toml"))?.target;
    }
    Ok(found)
}

fn metadata_from(cargo: &Path, manifest: &Path) -> Result<Workspace> {
    let output = plain(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(manifest)
        .current_dir(manifest.parent().unwrap_or(manifest))
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
    if !output.status.success() {
        return Err(Unread::new(&output, manifest).into());
    }
    let mut found: Workspace =
        serde_json::from_slice(&output.stdout).context("cargo metadata printed invalid JSON")?;
    for target in found.packages.iter_mut().flat_map(|p| &mut p.targets) {
        target.src_path = canonical(&target.src_path);
    }
    let conditions = found
        .packages
        .iter()
        .flat_map(|package| &package.dependencies)
        .any(|dep| dep.target.is_some());
    let gated = found
        .packages
        .iter()
        .flat_map(|package| &package.targets)
        .any(|target| !target.required_features.is_empty());
    let platform = (conditions && gated)
        .then(|| Platform::here(&found.root))
        .flatten();
    enable_features(&mut found.packages, platform.as_ref());
    Ok(found)
}

fn enable_features(packages: &mut [Package], platform: Option<&Platform>) {
    let mut enabled = BTreeSet::new();
    let wanted = |dep: &Dependency| {
        let features = dep.features.iter();
        features
            .map(|feature| (dep.name.clone(), feature.clone()))
            .collect::<Vec<_>>()
    };
    let mut open: Vec<(String, String)> = Vec::new();
    for package in packages.iter() {
        open.push((package.name.clone(), "default".to_owned()));
        open.extend(
            package
                .dependencies
                .iter()
                .filter(|dep| dep.is_used(platform) && !dep.optional)
                .flat_map(wanted),
        );
    }
    while let Some((name, feature)) = open.pop() {
        if !enabled.insert((name.clone(), feature.clone())) {
            continue;
        }
        let Some(package) = packages.iter().find(|package| package.name == name) else {
            continue;
        };
        for value in package.features.get(&feature).into_iter().flatten() {
            let (dep, feature) = value
                .split_once('/')
                .map_or((value.as_str(), None), |(dep, feature)| {
                    (dep, Some(feature))
                });
            let known = dep.trim_start_matches("dep:").trim_end_matches('?');
            let used = package
                .dependencies
                .iter()
                .find(|dep| dep.known_as() == known && dep.is_used(platform));
            if feature.is_none() || !dep.ends_with('?') {
                open.push((name.clone(), dep.to_owned()));
                if feature.is_some() || dep.starts_with("dep:") {
                    open.extend(used.into_iter().flat_map(wanted));
                }
            }
            if let (Some(feature), Some(used)) = (feature, used) {
                open.push((used.name.clone(), feature.to_owned()));
            }
        }
    }
    for package in packages {
        package.enabled = enabled
            .iter()
            .filter(|(name, _)| *name == package.name)
            .map(|(_, feature)| feature.clone())
            .chain(package.dependencies.iter().flat_map(|dep| {
                let known = dep.known_as();
                enabled
                    .iter()
                    .filter(|(name, _)| *name == dep.name)
                    .map(move |(_, feature)| format!("{known}/{feature}"))
            }))
            .collect();
    }
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn told_path(root: &Path, workspace: &Path, name: &str) -> String {
    let path = workspace.join(name);
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == std::path::Component::ParentDir {
            _ = plain.pop();
        } else {
            plain.push(part);
        }
    }
    if plain != path && canonical(&plain) != canonical(&path) {
        plain = path;
    }
    let real = canonical(&plain);
    let shown = real
        .strip_prefix(canonical(root))
        .map_or(plain, |inside| root.join(inside));
    crate::engine::relative(root, &shown)
}

type Broken = Vec<(PathBuf, anyhow::Error)>;

#[derive(Debug)]
struct Unread {
    manifest: PathBuf,
    told: Option<String>,
    reason: String,
}

impl std::error::Error for Unread {}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl Unread {
    fn new(output: &Output, asked: &Path) -> Self {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let dir = asked.parent().unwrap_or(asked);
        let manifest = |path: &str| {
            Some(super::without_parents(&dir.join(path)))
                .filter(|path| path.ends_with("Cargo.toml") && path.is_file())
        };
        let placed = stderr
            .lines()
            .filter_map(|line| line.trim().strip_prefix("--> ")?.rsplitn(3, ':').nth(2))
            .find_map(|told| Some((manifest(told)?, Some(told.to_owned()))));
        let own = canonical(asked);
        let quoted = || {
            stderr
                .lines()
                .flat_map(|line| line.split('`').skip(1).step_by(2))
                .filter_map(manifest)
                .find(|path| canonical(path) != own)
        };
        let (manifest, told) = placed
            .or_else(|| Some((quoted()?, None)))
            .unwrap_or_else(|| (asked.to_path_buf(), None));
        Self {
            manifest,
            told,
            reason: super::reason(output),
        }
    }

    fn shown(&self, root: &Path) -> String {
        let Some(told) = &self.told else {
            return self.reason.clone();
        };
        let shown = crate::engine::relative(root, &self.manifest);
        self.reason
            .replace(&format!(" at {told}:"), &format!(" at {shown}:"))
    }
}

fn workspaces(cargo: &Path, files: &[PathBuf]) -> (Vec<Workspace>, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    let mut known = BTreeSet::new();
    let mut workspaces = Vec::new();
    let mut broken = Vec::new();
    let mut blamed = BTreeSet::new();
    for manifest in manifests {
        if known.contains(&canonical(&manifest)) {
            continue;
        }
        match metadata(cargo, &manifest) {
            Ok(found) => {
                known.extend(found.packages.iter().map(|p| canonical(&p.manifest_path)));
                _ = known.insert(canonical(&found.root.join("Cargo.toml")));
                workspaces.push(found);
            }
            Err(error) => {
                let manifest = error
                    .downcast_ref::<Unread>()
                    .map_or(manifest, |unread| unread.manifest.clone());
                if blamed.insert(canonical(&manifest)) {
                    broken.push((manifest, error));
                }
            }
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
    message: Option<Message>,
    #[serde(default)]
    filenames: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Built {
    name: String,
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
    name: String,
    path: String,
    text: String,
    stops: bool,
}

#[derive(Default)]
struct Run {
    found: Vec<Found>,
    suggestions: Vec<(String, rustfix::Suggestion)>,
    broken: BTreeSet<(String, String)>,
    errors: Vec<CrateError>,
    built: BTreeSet<(PathBuf, bool)>,
    artifacts: Vec<(PathBuf, PathBuf)>,
    failure: Option<Output>,
    killed: BTreeSet<String>,
}

impl Run {
    fn was_killed(&self, package: &Package, target: &Target) -> bool {
        self.killed.iter().any(|killed| {
            killed
                .strip_prefix(&format!("`{}` ", package.name))
                .is_some_and(|compile| target.is_compiled_as(compile))
        })
    }

    fn errors_in<'a>(&'a self, targets: &'a [&Target]) -> impl Iterator<Item = &'a CrateError> {
        self.errors
            .iter()
            .filter(|error| targets.iter().any(|target| target.src_path == error.target))
    }

    fn finished(&self, package: &Package, target: &Target) -> bool {
        if self.was_killed(package, target) {
            return false;
        }
        let target_only = [target];
        let mut own = self.errors_in(&target_only).peekable();
        if own.peek().is_some() {
            return !own.any(|error| error.stops);
        }
        let built = |test: bool| self.built.contains(&(target.src_path.clone(), test));
        if target.is(&["test", "bench", "example"]) {
            built(true) || built(false)
        } else {
            built(false) && (!target.test || built(true))
        }
    }

    fn expected(&self, package: &Package, target: &Target) -> bool {
        package.builds(target) || self.errors_in(&[target]).next().is_some()
    }

    fn unfinished<'a>(&self, package: &'a Package) -> Vec<&'a Target> {
        if self.failure.is_none() {
            return Vec::new();
        }
        package
            .targets
            .iter()
            .filter(|target| !self.finished(package, target) && self.expected(package, target))
            .collect()
    }

    fn unchecked(&self, workspace: &Workspace) -> BTreeSet<String> {
        workspace
            .packages
            .iter()
            .filter(|package| !self.unfinished(package).is_empty())
            .map(|package| package.id.clone())
            .collect()
    }

    fn record_error(&mut self, target: &Built, path: &str, message: &Message) {
        if message.level != "error" || message.text.starts_with("aborting due to") {
            return;
        }
        let text = message.primary().map_or_else(
            || message.text.clone(),
            |span| format!("{path}:{}: {}", span.line_start, message.text),
        );
        self.errors.push(CrateError {
            target: canonical(&target.src_path),
            name: target.name.replace('-', "_"),
            path: path.to_owned(),
            text,
            stops: message.stops_the_crate(),
        });
    }

    fn record(&mut self, line: &str, package: String, path: String, message: &Message) {
        let Some(span) = message.primary() else {
            return;
        };
        if message.stops_the_crate() {
            _ = self.broken.insert((package.clone(), path.clone()));
        }
        if let Ok(Suggested { message }) = serde_json::from_str(line)
            && let Some(suggestion) = rustfix::collect_suggestions(
                &message,
                &std::collections::HashSet::<String>::new(),
                rustfix::Filter::MachineApplicableOnly,
            )
        {
            self.suggestions.push((package, suggestion));
        }
        let code = message.code();
        self.found.push(Found {
            rule: code
                .strip_prefix("clippy::")
                .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}")),
            severity: if message.level == "error" {
                Severity::Error
            } else {
                Severity::Warn
            },
            path,
            line: span.line_start,
            column: span.column_start,
            end_line: span.line_end,
            end_column: span.column_end,
            message: message.text.clone(),
            fixes: Vec::new(),
        });
    }

    fn reason(&self, output: &Output, package: &Package, unfinished: &[&Target]) -> String {
        let all: Vec<&Target> = package.targets.iter().collect();
        self.errors_in(unfinished)
            .chain(self.errors_in(&all))
            .next()
            .map_or_else(
                || self.with_its_place(stopped_by(output, package)),
                |error| error.text.clone(),
            )
    }

    fn with_its_place(&self, reason: String) -> String {
        let first = reason
            .strip_prefix("could not compile `")
            .filter(|rest| !rest.contains('\n'))
            .and_then(|rest| rest.split('`').next())
            .map(|package| package.replace('-', "_"))
            .and_then(|name| self.errors.iter().find(|error| error.name == name));
        match first {
            Some(error) => format!("{reason}: {}", error.text),
            None => reason,
        }
    }
}

fn killed_compiles(stderr: &str) -> BTreeSet<String> {
    let mut lines = stderr.lines().filter(|line| !line.is_empty()).peekable();
    let mut killed = BTreeSet::new();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("error: could not compile ") else {
            continue;
        };
        let (name, has_errors) = rest
            .split_once(" due to ")
            .map_or((rest, false), |(name, _)| (name, true));
        if !has_errors || lines.peek() == Some(&"Caused by:") {
            let name = name.split("; ").next().unwrap_or(name);
            _ = killed.insert(name.to_owned());
        }
    }
    killed
}

fn stops_other_crates(error: &str) -> bool {
    !error.starts_with("could not compile ")
        || !error.contains("` (")
        || ["` (lib)", "` (build script)"]
            .iter()
            .any(|compile| error.contains(compile))
}

fn stopped_by(output: &Output, package: &Package) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut errors: Vec<(&str, String)> = Vec::new();
    let progress = |line: &str| {
        line.starts_with(' ')
            && line.trim_start().split_once(' ').is_some_and(|(verb, _)| {
                matches!(verb, "Checking" | "Compiling" | "Finished" | "Blocking")
            })
    };
    for line in stderr
        .lines()
        .filter(|line| !line.starts_with("warning: ") && !progress(line))
    {
        if let Some(first) = line.strip_prefix("error: ") {
            errors.push((first, first.to_owned()));
        } else if let Some((_, whole)) = errors.last_mut() {
            whole.push('\n');
            whole.push_str(line);
        }
    }
    let killed = killed_compiles(&stderr);
    let was_killed = |error: &str| {
        killed.iter().any(|compile| {
            error
                .strip_prefix("could not compile ")
                .is_some_and(|rest| rest.starts_with(compile.as_str()))
        })
    };
    let about = |name: &str| {
        let names = [format!("`{name}`"), format!("`{name} v")];
        errors
            .iter()
            .filter(move |(first, _)| names.iter().any(|name| first.contains(name)))
    };
    let of_a_dependency = || {
        package
            .dependencies
            .iter()
            .flat_map(|dep| about(&dep.name))
            .find(|(first, _)| stops_other_crates(first))
    };
    let of_another = || {
        errors
            .iter()
            .find(|(first, _)| stops_other_crates(first) && !was_killed(first))
    };
    about(&package.name)
        .next()
        .or_else(of_a_dependency)
        .or_else(of_another)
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
    fn code(&self) -> &str {
        self.code.as_ref().map_or("rustc", |code| &code.code)
    }

    fn primary(&self) -> Option<&Span> {
        self.spans.iter().find(|span| span.is_primary)
    }

    fn point_where_it_is_shown(&mut self) {
        let told = self.rendered.as_deref().unwrap_or_default();
        let Some(primary) = self.spans.iter_mut().find(|span| span.is_primary) else {
            return;
        };
        let used = told
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("--> "))
            .find_map(|shown| primary.of_a_macro_used_at(shown));
        if let Some(used) = used {
            *primary = Span {
                is_primary: true,
                ..used
            };
        }
    }

    fn stops_the_crate(&self) -> bool {
        self.level == "error" && (self.code() == "rustc" || compile_error(self.code()))
    }
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

#[derive(Clone, Deserialize)]
struct Span {
    file_name: String,
    is_primary: bool,
    line_start: usize,
    line_end: usize,
    column_start: usize,
    column_end: usize,
    expansion: Option<Box<Expansion>>,
}

#[derive(Clone, Deserialize)]
struct Expansion {
    span: Span,
}

impl Span {
    fn of_a_macro_used_at(&self, shown: &str) -> Option<Self> {
        std::iter::successors(Some(self), |span| {
            span.expansion.as_deref().map(|expansion| &expansion.span)
        })
        .find(|span| {
            shown
                == format!(
                    "{}:{}:{}",
                    span.file_name, span.line_start, span.column_start
                )
        })
        .cloned()
    }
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

fn compile_error(code: &str) -> bool {
    code.strip_prefix('E')
        .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

fn clippy(cargo: &Path, root: &Path, workspace: &Workspace, online: bool) -> Result<Run> {
    let lock = workspace.root.join("Cargo.lock");
    let had_lock = lock.is_file();
    let locked = had_lock && !ignored(root, &lock);
    let mut command = plain(cargo);
    _ = command
        .arg("clippy")
        .args([
            "--workspace",
            "--all-targets",
            "--keep-going",
            "--message-format=json",
        ])
        .current_dir(&workspace.root);
    if locked {
        _ = command.arg("--locked");
    }
    if !online {
        _ = command.arg("--offline");
    }
    if let Some(target) = private_target(root, &workspace.root, &workspace.target) {
        _ = command.arg("--target-dir").arg(target);
    }
    let output = command
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
    if !had_lock && lock.is_file() && !ignored(root, &lock) {
        drop(std::fs::remove_file(&lock));
    }
    if locked
        && !output.status.success()
        && lockfile_refused(&String::from_utf8_lossy(&output.stderr))
    {
        return Ok(Run {
            found: vec![stale_lockfile(root, &lock)],
            ..Run::default()
        });
    }
    let mut run = Run::default();
    let mut seen = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(event) = serde_json::from_str::<Event>(line) else {
            continue;
        };
        if event.reason == "compiler-artifact" {
            if let (Some(target), Some(profile)) = (event.target, event.profile) {
                let artifact = event.filenames.into_iter().next();
                run.artifacts
                    .extend(artifact.map(|artifact| (target.src_path.clone(), artifact)));
                _ = run.built.insert((target.src_path, profile.test));
            }
        } else if event.reason == "compiler-message"
            && let Some(mut message) = event.message
            && matches!(message.level.as_str(), "error" | "warning")
        {
            message.point_where_it_is_shown();
            let path = message.primary().map_or_else(String::new, |span| {
                told_path(root, &workspace.root, &span.file_name)
            });
            if let Some(target) = event.target {
                run.record_error(&target, &path, &message);
            }
            let told = message.rendered.as_deref().unwrap_or(line);
            let told = message.primary().map_or_else(
                || told.to_owned(),
                |span| told.replace(&span.file_name, &path),
            );
            if seen.insert(told) {
                run.record(line, event.package_id, path, &message);
            }
        }
    }
    if !output.status.success() {
        run.built = run
            .built
            .into_iter()
            .map(|(path, test)| (canonical(&path), test))
            .collect();
        run.killed = killed_compiles(&String::from_utf8_lossy(&output.stderr));
        run.failure = Some(output);
    }
    Ok(run)
}

pub(crate) fn available() -> bool {
    program("RASP_CARGO", "cargo").is_some()
}

const FIX_PASSES: usize = 4;

struct Edit {
    package: String,
    before: String,
    after: String,
}

impl Edit {
    fn take_back(self, file: &Path) -> std::io::Result<()> {
        let is_back = std::fs::read(file).map_or_else(
            |error| error.kind() == std::io::ErrorKind::NotFound,
            |now| now == self.before.as_bytes(),
        );
        if is_back {
            return Ok(());
        }
        crate::write::update(file, self.after, self.before)
    }
}

type Edits = BTreeMap<String, Edit>;
type Digests = HashMap<String, u128>;
type Left = BTreeMap<String, std::io::Error>;

#[derive(Default)]
struct Applied {
    done: Edits,
    left: Left,
}

pub(crate) fn fix(root: &Path, files: &[PathBuf], online: bool) -> Fixed {
    let mut result = Fixed::default();
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return result;
    };
    let mut by_manifest: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for file in files {
        if let Some(manifest) = manifest(&canonical(file)) {
            let of_package = by_manifest.entry(canonical(&manifest)).or_default();
            of_package.push(file.clone());
        }
    }
    let mut checked = Vec::new();
    for workspace in workspaces(&cargo, files).0 {
        let own: Vec<PathBuf> = workspace
            .packages
            .iter()
            .map(|package| package.manifest_path.clone())
            .chain([workspace.root.join("Cargo.toml")])
            .filter_map(|manifest| by_manifest.remove(&canonical(&manifest)))
            .flatten()
            .collect();
        let offered = (!own.is_empty())
            .then(|| check(&cargo, root, &workspace, &own, online).ok())
            .flatten();
        checked.push((workspace, own, offered));
    }
    let shared = held_by_several(&checked);
    let mut fixed = BTreeSet::new();
    let mut left = Left::new();
    for (workspace, own, offered) in checked {
        let Some(offered) = offered else {
            continue;
        };
        let wanted = own
            .iter()
            .filter(|file| !shared.contains(&canonical(file)))
            .map(|file| crate::engine::relative(root, file))
            .collect();
        let check = || check(&cargo, root, &workspace, &own, online);
        let outcome = (&mut fixed, &mut left);
        if let Err(error) = fix_workspace(root, &workspace, offered, &check, wanted, outcome) {
            result.fail(error);
        }
    }
    fixed.retain(|path| !left.contains_key(path));
    result.files = fixed.len();
    for (path, error) in left {
        result.fail(Unsaved::new(&root.join(path), error));
    }
    result
}

type Checked = (Digests, Run);

fn check(
    cargo: &Path,
    root: &Path,
    workspace: &Workspace,
    own: &[PathBuf],
    online: bool,
) -> Result<Checked> {
    let before = digests(own)
        .into_iter()
        .map(|(file, digest)| (crate::engine::relative(root, &file), digest))
        .collect();
    Ok((before, clippy(cargo, root, workspace, online)?))
}

fn held_by_several(checked: &[(Workspace, Vec<PathBuf>, Option<Checked>)]) -> BTreeSet<PathBuf> {
    let mut shared = BTreeSet::new();
    if checked.len() < 2 {
        return shared;
    }
    let mut held = BTreeSet::new();
    for (workspace, _, offered) in checked {
        let mut own: BTreeSet<PathBuf> = workspace
            .packages
            .iter()
            .flat_map(|package| &package.targets)
            .flat_map(|target| super::rust_modules::may_hold(&target.src_path))
            .collect();
        for (_, artifact) in offered.iter().flat_map(|(_, run)| &run.artifacts) {
            let listed = super::rust_modules::listed_by_rustc(artifact, &workspace.root);
            own.extend(listed.into_iter().flatten());
        }
        shared.extend(held.intersection(&own).cloned());
        held.extend(own);
    }
    shared
}

fn fix_workspace(
    root: &Path,
    workspace: &Workspace,
    (mut before, mut offered): Checked,
    check: &dyn Fn() -> Result<Checked>,
    mut wanted: BTreeSet<String>,
    (fixed, left): (&mut BTreeSet<String>, &mut Left),
) -> Result<()> {
    let mut known = (offered.broken.clone(), offered.unchecked(workspace));
    for _ in 0..FIX_PASSES {
        let applied = apply(root, &workspace.root, &wanted, &before, offered);
        left.extend(applied.left);
        wanted.retain(|path| !left.contains_key(path));
        let mut edits = applied.done;
        (before, offered) = loop {
            if edits.is_empty() {
                return Ok(());
            }
            let (read, run) = match check() {
                Ok(checked) => checked,
                Err(error) => {
                    undo(root, edits, left);
                    return Err(error);
                }
            };
            if let Some(output) = &run.failure
                && run.built.is_empty()
                && run.errors.is_empty()
            {
                undo(root, edits, left);
                bail!("{}", super::reason_from(output, "error"));
            }
            let new = (&run.broken - &known.0, &run.unchecked(workspace) - &known.1);
            let guilty = if new.0.is_empty() && new.1.is_empty() {
                unverified(root, workspace, &run, &edits)
            } else {
                culprits(&edits, &new)
            };
            if guilty.is_empty() {
                break (read, run);
            }
            let taken_back;
            (taken_back, edits) = edits
                .into_iter()
                .partition(|(path, _)| guilty.contains(path));
            undo(root, taken_back, left);
            wanted.retain(|path| !guilty.contains(path));
        };
        known = (offered.broken.clone(), offered.unchecked(workspace));
        fixed.extend(edits.into_keys());
    }
    Ok(())
}

fn unverified(root: &Path, workspace: &Workspace, run: &Run, edits: &Edits) -> Vec<String> {
    if run.failure.is_none() {
        return Vec::new();
    }
    let holders = Holders::of(workspace, run);
    edits
        .keys()
        .filter(|path| !holders.missed(&root.join(path)).is_empty())
        .cloned()
        .collect()
}

fn undo(root: &Path, edits: Edits, left: &mut Left) {
    for (path, edit) in edits {
        if let Err(error) = edit.take_back(&root.join(&path)) {
            let error = std::io::Error::other(format!(
                "clippy did not confirm that the crate still compiles, and its fix could not be taken out: {error}"
            ));
            drop(left.insert(path, error));
        }
    }
}

type Broke = (BTreeSet<(String, String)>, BTreeSet<String>);

fn culprits(edits: &Edits, (broken, unchecked): &Broke) -> Vec<String> {
    let of = |guilty: &dyn Fn(&str, &str) -> bool| -> Vec<String> {
        edits
            .iter()
            .filter(|(path, edit)| guilty(&edit.package, path))
            .map(|(path, _)| path.clone())
            .collect()
    };
    let by_file = of(&|_, path| broken.iter().any(|(_, at)| at == path));
    if !by_file.is_empty() {
        return by_file;
    }
    let by_package =
        of(&|package, _| unchecked.contains(package) || broken.iter().any(|(at, _)| at == package));
    if !by_package.is_empty() {
        return by_package;
    }
    of(&|_, _| true)
}

fn apply(
    root: &Path,
    workspace: &Path,
    wanted: &BTreeSet<String>,
    read: &Digests,
    fixes: Run,
) -> Applied {
    let mut by_file: BTreeMap<String, (String, Vec<rustfix::Suggestion>)> = BTreeMap::new();
    for (package, suggestion) in fixes.suggestions {
        if fixes.broken.iter().any(|(at, _)| *at == package) {
            continue;
        }
        let paths: BTreeSet<String> = suggestion
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .map(|replacement| told_path(root, workspace, &replacement.snippet.file_name))
            .collect();
        if paths.len() > 1 {
            continue;
        }
        for path in paths.into_iter().filter(|path| wanted.contains(path)) {
            by_file
                .entry(path)
                .or_insert_with(|| (package.clone(), Vec::new()))
                .1
                .push(suggestion.clone());
        }
    }
    let mut applied = Applied::default();
    for (path, (package, suggestions)) in by_file {
        let Some(digest) = read.get(&path) else {
            continue;
        };
        let file = root.join(&path);
        let saved = std::fs::read_to_string(&file).and_then(|before| {
            if XxHash3_128::oneshot(before.as_bytes()) != *digest {
                return Err(crate::write::changed());
            }
            let mut code = rustfix::CodeFix::new(&before);
            for suggestion in suggestions.iter().rev() {
                drop(code.apply(suggestion));
            }
            let after = code.finish().map_err(std::io::Error::other)?;
            if after != before {
                crate::write::update(&file, &before, &after)?;
            }
            Ok(Edit {
                package,
                before,
                after,
            })
        });
        match saved {
            Ok(edit) if edit.before == edit.after => {}
            Ok(edit) => drop(applied.done.insert(path, edit)),
            Err(error) => drop(applied.left.insert(path, error)),
        }
    }
    applied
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
    let failure = |manifest: &Path, reason: String| FileFailure {
        tool: "clippy",
        path: crate::engine::relative(root, manifest),
        reason,
        stopped: false,
    };
    let broke = |manifest: &Path, error: &anyhow::Error| FileFailure {
        stopped: super::hit_a_limit(error),
        ..failure(
            manifest,
            error
                .downcast_ref::<Unread>()
                .map_or_else(|| error.to_string(), |unread| unread.shown(root)),
        )
    };
    let (workspaces, broken) = workspaces(&cargo, files);
    for (manifest, error) in broken {
        linted.failed.push(broke(&manifest, &error));
    }
    for workspace in workspaces {
        match clippy(&cargo, root, &workspace, online) {
            Ok(run) => {
                for (manifest, reason) in unchecked(&workspace, &run, files, &wanted) {
                    linted.failed.push(failure(&manifest, reason));
                }
                linted.found.extend(run.found);
            }
            Err(error) => {
                let manifest = workspace.root.join("Cargo.toml");
                linted.failed.push(broke(&manifest, &error));
            }
        }
    }
    let mut seen = BTreeSet::new();
    linted.found.retain(|item| {
        let place = (item.path.clone(), item.line, item.column);
        (item.rule == "cargo/lockfile" || wanted.contains(&item.path))
            && seen.insert((place, item.rule.clone(), item.message.clone()))
    });
    linted
}

fn unchecked(
    workspace: &Workspace,
    run: &Run,
    files: &[PathBuf],
    wanted: &BTreeSet<String>,
) -> Vec<(PathBuf, String)> {
    let Some(output) = &run.failure else {
        return Vec::new();
    };
    let manifest = workspace.root.join("Cargo.toml");
    let killed: Vec<&str> = run.killed.iter().map(String::as_str).collect();
    let stopped = (!killed.is_empty()).then(|| {
        let reason = format!("error: could not compile {}", killed.join(", "));
        (manifest.clone(), reason)
    });
    if stopped.is_none() && run.built.is_empty() && run.errors.is_empty() {
        let reason = super::reason_from(output, "error");
        return vec![(manifest, format!("cargo clippy failed: {reason}"))];
    }
    let holders = Holders::of(workspace, run);
    let asked: BTreeSet<&PathBuf> = files
        .iter()
        .flat_map(|file| holders.unchecked(file))
        .map(|target| &target.src_path)
        .collect();
    let of_packages = workspace.packages.iter().filter_map(|package| {
        let all: Vec<&Target> = package.targets.iter().collect();
        let shown = |targets: &[&Target]| {
            run.errors_in(targets)
                .any(|error| error.stops && wanted.contains(&error.path))
        };
        let missed: Vec<&Target> = run
            .unfinished(package)
            .into_iter()
            .filter(|target| asked.contains(&target.src_path))
            .filter(|target| !run.was_killed(package, target))
            .filter(|target| {
                let own = [*target];
                let stopped = run.errors_in(&own).any(|error| error.stops);
                !shown(if stopped { &own } else { &all })
            })
            .collect();
        (!missed.is_empty()).then(|| {
            let reason = run.reason(output, package, &missed);
            (package.manifest_path.clone(), reason)
        })
    });
    stopped.into_iter().chain(of_packages).collect()
}

struct Holders<'a> {
    workspace: &'a Workspace,
    members: BTreeMap<PathBuf, &'a Package>,
    missed: Vec<(&'a Target, BTreeSet<PathBuf>)>,
    checked: BTreeSet<PathBuf>,
}

impl<'a> Holders<'a> {
    fn of(workspace: &'a Workspace, run: &Run) -> Self {
        let mut listed: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for (target, artifact) in &run.artifacts {
            if let Some(files) = super::rust_modules::listed_by_rustc(artifact, &workspace.root) {
                listed.entry(canonical(target)).or_default().extend(files);
            }
        }
        let mut missed = Vec::new();
        let mut checked = BTreeSet::new();
        for package in &workspace.packages {
            for target in &package.targets {
                let files = || super::rust_modules::may_hold(&target.src_path);
                if run.finished(package, target) {
                    checked.extend(listed.remove(&target.src_path).unwrap_or_else(files));
                } else if run.expected(package, target) {
                    missed.push((target, files()));
                }
            }
        }
        Self {
            workspace,
            members: workspace
                .packages
                .iter()
                .map(|package| (canonical(&package.manifest_path), package))
                .collect(),
            missed,
            checked,
        }
    }

    fn missed(&self, file: &Path) -> Vec<&'a Target> {
        let Some(manifest) = manifest(file).map(|manifest| canonical(&manifest)) else {
            return Vec::new();
        };
        let package = self.members.get(&manifest);
        if package.is_none() && manifest != canonical(&self.workspace.root.join("Cargo.toml")) {
            return Vec::new();
        }
        let file = canonical(file);
        let holders: Vec<&'a Target> = self
            .missed
            .iter()
            .filter(|(_, files)| files.contains(&file))
            .map(|(target, _)| *target)
            .collect();
        let is_a_target = package
            .into_iter()
            .flat_map(|package| &package.targets)
            .any(|target| target.src_path == file);
        if is_a_target || !holders.is_empty() || self.checked.contains(&file) {
            return holders;
        }
        let missed = |target: &&Target| {
            let missed = |(other, _): &(&Target, _)| other.src_path == target.src_path;
            self.missed.iter().any(missed)
        };
        package
            .into_iter()
            .flat_map(|package| nearest(&file, package))
            .filter(missed)
            .collect()
    }

    fn unchecked(&self, file: &Path) -> Vec<&'a Target> {
        if self.checked.contains(&canonical(file)) {
            return Vec::new();
        }
        self.missed(file)
    }
}

fn nearest<'a>(file: &Path, package: &'a Package) -> impl Iterator<Item = &'a Target> {
    let depth = |target: &Target| {
        let dir = target.src_path.parent()?;
        (!target.is(&["custom-build"]) && file.starts_with(dir)).then(|| dir.components().count())
    };
    let deepest = package.targets.iter().filter_map(depth).max();
    package
        .targets
        .iter()
        .filter(move |target| deepest.is_some() && depth(target) == deepest)
}

#[cfg(test)]
mod tests {
    use super::{Platform, killed_compiles, lockfile_refused, relative_inside, stops_other_crates};

    #[test]
    fn a_platform_condition_is_read_as_cargo_reads_it() {
        let platform = Platform {
            triple: "x86_64-unknown-linux-gnu".to_owned(),
            settings: ["unix", "target_os=\"linux\"", "target_env=\"gnu\""]
                .map(str::to_owned)
                .into(),
        };
        for (target, expected) in [
            ("cfg(unix)", true),
            ("cfg(windows)", false),
            ("cfg(target_os = \"linux\")", true),
            ("cfg(target_env = \"musl\")", false),
            ("cfg(not(target_env = \"musl\"))", true),
            ("cfg(all(unix, not(target_os = \"macos\"),))", true),
            ("cfg(any(windows, all(unix, target_env = \"gnu\")))", true),
            ("cfg(any())", false),
            ("cfg(all())", true),
            ("x86_64-unknown-linux-gnu", true),
            ("x86_64-unknown-linux-musl", false),
        ] {
            assert_eq!(platform.meets(target), expected, "{target}");
        }
    }

    #[test]
    fn a_compiler_was_killed_when_cargo_counts_no_error_or_names_a_cause() {
        let told = "error: could not compile `a` (lib) due to 2 previous errors; 1 warning emitted\nwarning: build failed, waiting for other jobs to finish...\nerror: could not compile `b` (lib test); 1 warning emitted\nerror: could not compile `c` (test \"t\") due to 1 previous error\n\nCaused by:\n  process didn't exit successfully: `rustc` (signal: 9, SIGKILL: kill)\nerror: could not compile `d` (lib)\n";
        let killed: Vec<String> = killed_compiles(told).into_iter().collect();
        assert_eq!(killed, ["`b` (lib test)", "`c` (test \"t\")", "`d` (lib)"]);
        assert!(
            killed_compiles("error: could not compile `a` (lib) due to 1 previous error\n")
                .is_empty()
        );
    }

    #[test]
    fn only_a_library_or_a_build_script_stops_other_crates() {
        for (error, stops) in [
            ("could not compile `a` (lib) due to 1 previous error", true),
            ("could not compile `a` (build script)", true),
            ("could not compile `a` due to 1 previous error", true),
            ("failed to run custom build command for `a v0.1.0`", true),
            (
                "could not compile `a` (lib test) due to 1 previous error",
                false,
            ),
            (
                "could not compile `a` (test \"t\") due to 1 previous error",
                false,
            ),
        ] {
            assert_eq!(stops_other_crates(error), stops, "{error}");
        }
    }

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
