use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;
use twox_hash::XxHash3_128;

use super::covering::{covering, holds_only};
use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Fixed, Found, digests};
use crate::diagnostic::Severity;
use crate::engine::Unsaved;

mod offline;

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
    #[serde(default, rename = "build_directory")]
    build: Option<PathBuf>,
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
    #[serde(default)]
    name: String,
    kind: Vec<String>,
    src_path: PathBuf,
    #[serde(skip)]
    written: PathBuf,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Dependency {
    fn known_as(&self) -> &str {
        self.rename.as_ref().unwrap_or(&self.name)
    }

    fn is_used(&self, platform: Option<&Platform>, builds: bool) -> bool {
        let here = match (&self.target, platform) {
            (Some(target), Some(platform)) => platform.meets(target),
            _ => true,
        };
        here && (builds || self.kind.as_deref() != Some("build"))
    }
}

struct Platform {
    triple: String,
    settings: BTreeSet<String>,
}

impl Platform {
    fn here(root: &Path, online: bool) -> Option<Self> {
        let rustc = program("RUSTC", "rustc")?;
        let run = |args: &[&str]| {
            let mut command = offline::command(&rustc, online);
            let output = command.args(args).current_dir(root).output();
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
    fn unit(&self, test: bool) -> String {
        let kind = ["bin", "example", "test", "bench"]
            .into_iter()
            .find(|kind| self.is(&[*kind]));
        let named = kind.map_or_else(
            || "lib".to_owned(),
            |kind| format!("{kind} \"{}\"", self.name),
        );
        if self.is(&["custom-build"]) {
            "build script".to_owned()
        } else if test {
            format!("{named} test")
        } else {
            named
        }
    }

    fn is_benched(&self, manifest: &toml::Table) -> bool {
        let is_here = |entry: &&toml::Value| {
            entry.get("name").and_then(toml::Value::as_str) == Some(&*self.name)
        };
        let kind = ["bin", "example", "test", "bench"]
            .into_iter()
            .find(|kind| self.is(&[*kind]));
        let entry = kind.map_or_else(
            || manifest.get("lib"),
            |kind| manifest.get(kind)?.as_array()?.iter().find(is_here),
        );
        entry
            .and_then(|entry| entry.get("bench")?.as_bool())
            .unwrap_or_else(|| !self.is(&["example", "test", "custom-build"]))
    }

    fn is_built_first(&self) -> bool {
        !self.is(&["bin", "example", "test", "bench"])
    }

    fn is(&self, kinds: &[&str]) -> bool {
        self.kind.iter().any(|kind| kinds.contains(&kind.as_str()))
    }
}

fn metadata(cargo: &Path, manifest: &Path, online: bool) -> Result<Workspace> {
    let manifest = std::path::absolute(manifest)?;
    let mut found = match metadata_from(cargo, &manifest, online) {
        Ok(found) => found,
        Err(error) => match behind_a_link(cargo, &manifest, &error, online) {
            Some(found) => return Ok(found),
            None => return Err(error),
        },
    };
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
    let relative = [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_BUILD_BUILD_DIR",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .any(|folder| Path::new(&folder).is_relative());
    if below_root || relative {
        let above = metadata_from(cargo, &root.join("Cargo.toml"), online)?;
        (found.target, found.build) = (above.target, above.build);
    }
    Ok(found)
}

fn behind_a_link(
    cargo: &Path,
    manifest: &Path,
    error: &anyhow::Error,
    online: bool,
) -> Option<Workspace> {
    let root = error.downcast_ref::<Outside>()?.root.as_ref()?;
    let found = metadata_from(cargo, root, online).ok()?;
    let manifest = canonical(manifest);
    let mut members = found.packages.iter();
    members
        .any(|package| canonical(&package.manifest_path) == manifest)
        .then_some(found)
}

#[derive(Debug)]
struct Outside {
    root: Option<PathBuf>,
    reason: String,
}

impl std::fmt::Display for Outside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for Outside {}

fn metadata_from(cargo: &Path, manifest: &Path, online: bool) -> Result<Workspace> {
    let output = offline::command(cargo, online)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(manifest)
        .current_dir(manifest.parent().unwrap_or(manifest))
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let root = stderr
            .lines()
            .find_map(|line| line.trim().strip_prefix("workspace: "));
        bail!(Outside {
            root: root.map(PathBuf::from),
            reason: format!(
                "{}{}",
                super::reason(&output),
                offline::hint(&output, online)
            ),
        });
    }
    let mut found: Workspace =
        serde_json::from_slice(&output.stdout).context("cargo metadata printed invalid JSON")?;
    for target in found.packages.iter_mut().flat_map(|p| &mut p.targets) {
        let resolved = canonical(&target.src_path);
        target.written = std::mem::replace(&mut target.src_path, resolved);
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
        .then(|| Platform::here(&found.root, online))
        .flatten();
    let builds = gated && joins_build_features(&found.root);
    let enabled = asked_features(&found.packages, platform.as_ref(), builds);
    enable_features(&mut found.packages, &enabled);
    Ok(found)
}

fn read_manifest(path: &Path) -> toml::Table {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    toml::from_str(&text).unwrap_or_default()
}

fn joins_build_features(root: &Path) -> bool {
    let manifest = read_manifest(&root.join("Cargo.toml"));
    let package = manifest.get("package");
    let workspace = manifest.get("workspace");
    let resolver = [workspace, package]
        .into_iter()
        .find_map(|table| table?.get("resolver")?.as_str());
    let edition = package
        .and_then(|package| package.get("edition"))
        .and_then(|edition| match edition.as_str() {
            Some(edition) => Some(edition),
            None => workspace?.get("package")?.get("edition")?.as_str(),
        });
    resolver.map_or_else(
        || matches!(edition, None | Some("2015" | "2018")),
        |resolver| resolver == "1",
    )
}

fn asked_features(
    packages: &[Package],
    platform: Option<&Platform>,
    builds: bool,
) -> BTreeSet<(String, String)> {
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
                .filter(|dep| dep.is_used(platform, builds) && !dep.optional)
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
                .find(|dep| dep.known_as() == known && dep.is_used(platform, builds));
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
    enabled
}

fn enable_features(packages: &mut [Package], enabled: &BTreeSet<(String, String)>) {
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
type ByManifest = BTreeMap<PathBuf, Vec<PathBuf>>;

fn by_manifest(files: &[PathBuf]) -> (ByManifest, BTreeSet<PathBuf>) {
    let mut found = ByManifest::new();
    let mut loose = BTreeSet::new();
    for file in files {
        if let Some(manifest) = manifest(&canonical(file)) {
            let of_package = found.entry(canonical(&manifest)).or_default();
            of_package.push(file.clone());
        } else {
            _ = loose.insert(file.clone());
        }
    }
    (found, loose)
}

impl Workspace {
    fn own(&self, by_manifest: &mut ByManifest) -> Vec<PathBuf> {
        self.packages
            .iter()
            .map(|package| package.manifest_path.clone())
            .chain([self.root.join("Cargo.toml")])
            .filter_map(|manifest| by_manifest.remove(&canonical(&manifest)))
            .flatten()
            .collect()
    }

    fn names(&self, files: &[PathBuf]) -> Vec<String> {
        let root = canonical(&self.root);
        let asked: BTreeSet<PathBuf> = files
            .iter()
            .filter_map(|file| manifest(&canonical(file)))
            .map(|manifest| canonical(&manifest))
            .collect();
        let mut names: Vec<String> = self
            .packages
            .iter()
            .filter_map(|package| {
                let manifest = canonical(&package.manifest_path);
                let folder = manifest.parent().filter(|_| asked.contains(&manifest))?;
                let rel = folder.strip_prefix(&root).ok();
                let rel =
                    rel.filter(|rel| !rel.as_os_str().is_empty() && !rel.ends_with(&package.name));
                Some(rel.map_or_else(
                    || package.name.clone(),
                    |rel| {
                        format!(
                            "{} ({})",
                            package.name,
                            crate::engine::relative(&root, &root.join(rel))
                        )
                    },
                ))
            })
            .collect();
        names.sort_unstable();
        names
    }
}

fn unlinted(root: &Path, files: &[PathBuf], left: &BTreeSet<PathBuf>, why: &str) -> Option<String> {
    let every: BTreeSet<&Path> = files.iter().map(PathBuf::as_path).collect();
    let is_whole = |folder: &Path| holds_only(folder, "rs", |file| every.contains(file));
    let names = covering(root, root, left, &every, is_whole).join(", ");
    let (files, them) = match left.len() {
        0 => return None,
        1 => ("file is", "it"),
        _ => ("files are", "them"),
    };
    let count = left.len();
    Some(format!(
        "{count} Rust {files} {why}, so clippy did not check {them}: {names}"
    ))
}

fn workspaces(cargo: &Path, files: &[PathBuf], online: bool) -> (Vec<Workspace>, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    let mut known = BTreeSet::new();
    let mut workspaces = Vec::new();
    let mut broken = Vec::new();
    for manifest in manifests {
        if known.contains(&canonical(&manifest)) {
            continue;
        }
        match metadata(cargo, &manifest, online) {
            Ok(found) => {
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
    message: Option<Message>,
    #[serde(default)]
    features: BTreeSet<String>,
    #[serde(default)]
    filenames: Vec<PathBuf>,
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

type Compiled = (String, PathBuf);

struct CrateError {
    target: Compiled,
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
    built: BTreeSet<(Compiled, bool)>,
    features: BTreeMap<Compiled, BTreeSet<BTreeSet<String>>>,
    asked: BTreeSet<(String, String)>,
    benched: BTreeSet<Compiled>,
    refused: BTreeSet<(String, String)>,
    failed: Vec<((String, String), usize)>,
    artifacts: Vec<(Compiled, PathBuf)>,
    lists: Vec<PathBuf>,
    failure: Option<Output>,
}

impl Run {
    fn got_anywhere(&self) -> bool {
        !self.built.is_empty() || !self.errors.is_empty()
    }

    fn listed(&self, target: &Target, workspace: &Path) -> Option<BTreeSet<PathBuf>> {
        let name = target.name.replace('-', "_");
        let is_named = |list: &&PathBuf| {
            let stem = list.file_stem().unwrap_or_default().to_string_lossy();
            let hash = stem.strip_prefix(&name);
            hash.is_some_and(|hash| hash.is_empty() || hash.starts_with('-'))
        };
        let lists = self.lists.iter().filter(is_named);
        let files: BTreeSet<PathBuf> = lists
            .filter_map(|list| super::rust_modules::sources(list, workspace))
            .filter(|files| files.first() == Some(&target.src_path))
            .flatten()
            .collect();
        (!files.is_empty()).then_some(files)
    }

    fn errors_in(
        &self,
        package: &Package,
        targets: &[&Target],
    ) -> impl Iterator<Item = &CrateError> {
        self.errors.iter().filter(|error| {
            let (id, path) = &error.target;
            *id == package.id && targets.iter().any(|target| target.src_path == *path)
        })
    }

    fn finished(&self, package: &Package, target: &Target) -> bool {
        if self.errors_in(package, &[target]).any(|error| error.stops) {
            return false;
        }
        let of = (package.id.clone(), target.src_path.clone());
        let is_done = |test: bool| {
            let unit = || (package.name.clone(), target.unit(test));
            self.built.contains(&(of.clone(), test))
                || (self.is_refused(package, target) && self.refused.contains(&unit()))
        };
        if target.is(&["test", "bench", "example"]) {
            is_done(true) || is_done(false)
        } else {
            is_done(false)
                && (!self.has_a_test_build(package, target) || is_done(true))
                && !self.waits_with_other_features(package, target)
        }
    }

    fn has_a_test_build(&self, package: &Package, target: &Target) -> bool {
        let of = (package.id.clone(), target.src_path.clone());
        target.test || self.benched.contains(&of)
    }

    fn waits_with_other_features(&self, package: &Package, target: &Target) -> bool {
        if self.failure.is_none() || !target.is_built_first() {
            return false;
        }
        let of = (package.id.clone(), target.src_path.clone());
        let built = self.features.get(&of);
        let builds = built.map_or(0, BTreeSet::len) + self.failures(package, target, false).len();
        let is_built = |feature: &String| {
            let mut built = built.into_iter().flatten();
            built.any(|features| features.contains(feature))
        };
        let mut asked = self.asked.iter().filter(|(name, feature)| {
            *name == package.name && package.features.contains_key(feature)
        });
        builds < 2 && asked.any(|(_, feature)| !is_built(feature))
    }

    fn is_blocked_by(&self, package: &Package, target: &Target, wanted: &BTreeSet<String>) -> bool {
        let (told, others): (Vec<&CrateError>, Vec<&CrateError>) = self
            .errors_in(package, &[target])
            .partition(|error| error.stops && wanted.contains(&error.path));
        if target.is(&["custom-build"]) {
            return !told.is_empty();
        }
        let normal = self.failures(package, target, false);
        let has_a_told_error = |errors: &usize| *errors > others.len();
        !normal.is_empty()
            && !self.is_built(package, target, false)
            && normal.iter().all(has_a_told_error)
    }

    fn is_built(&self, package: &Package, target: &Target, test: bool) -> bool {
        let of = (package.id.clone(), target.src_path.clone());
        self.built.contains(&(of, test))
    }

    fn failures(&self, package: &Package, target: &Target, test: bool) -> Vec<usize> {
        let unit = (package.name.clone(), target.unit(test));
        let failed = self.failed.iter().filter(|(failed, _)| *failed == unit);
        failed.map(|(_, errors)| *errors).collect()
    }

    fn kept_from_tests(
        &self,
        package: &Package,
        target: &Target,
        all: &[Package],
    ) -> Vec<&CrateError> {
        if !self.has_a_test_build(package, target)
            || self.is_built(package, target, true)
            || !self.failures(package, target, true).is_empty()
        {
            return Vec::new();
        }
        let names: BTreeSet<&str> = needed(package, all).into_iter().skip(1).collect();
        let ids: BTreeSet<&String> = all
            .iter()
            .filter(|package| names.contains(&*package.name))
            .map(|package| &package.id)
            .collect();
        let errors = self.errors.iter();
        errors
            .filter(|error| ids.contains(&error.target.0))
            .collect()
    }

    fn is_refused(&self, package: &Package, target: &Target) -> bool {
        self.errors_in(package, &[target]).next().is_some()
    }

    fn expected(&self, package: &Package, target: &Target) -> bool {
        let is_chosen = !target.is(&["bench"]) || self.has_a_test_build(package, target);
        (is_chosen && package.builds(target)) || self.is_refused(package, target)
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

    fn record_error(&mut self, target: Compiled, path: &str, message: &Message) {
        if message.level != "error" || message.text.starts_with("aborting due to") {
            return;
        }
        let text = message.primary().map_or_else(
            || message.text.clone(),
            |span| format!("{path}:{}: {}", span.line_start, message.text),
        );
        self.errors.push(CrateError {
            target,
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

    fn reason(
        &self,
        output: &Output,
        package: &Package,
        unfinished: &[&Target],
        all: &[Package],
    ) -> String {
        let own: Vec<&Target> = package.targets.iter().collect();
        self.errors_in(package, unfinished)
            .chain(self.errors_in(package, &own))
            .next()
            .map_or_else(
                || stopped_by(output, package, all),
                |error| error.text.clone(),
            )
    }
}

fn benched(package: &Package) -> Vec<Compiled> {
    let manifest = read_manifest(&package.manifest_path);
    let targets = package.targets.iter();
    targets
        .filter(|target| target.is_benched(&manifest))
        .map(|target| (package.id.clone(), target.src_path.clone()))
        .collect()
}

fn needed<'a>(package: &'a Package, all: &'a [Package]) -> Vec<&'a str> {
    let members: HashMap<&str, &Package> = all
        .iter()
        .map(|package| (&*package.name, package))
        .collect();
    let mut seen = BTreeSet::from([&*package.name]);
    let mut names = vec![&*package.name];
    let mut next = 0;
    while let Some(name) = names.get(next) {
        let member = members.get(name).into_iter();
        let dependencies = member.flat_map(|package| &package.dependencies);
        let more = dependencies.map(|dep| &*dep.name);
        names.extend(more.filter(|dep| seen.insert(dep)).collect::<Vec<_>>());
        next += 1;
    }
    names
}

fn refused(stderr: &str) -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    let mut last = None;
    for line in stderr.lines() {
        if let Some(unit) = refused_unit(line) {
            found.extend(last.replace(unit));
        } else if line.contains("process didn't exit successfully")
            && !line.ends_with("(exit status: 1)")
            && !line.ends_with("(exit code: 1)")
        {
            last = None;
        } else if line.contains("error") {
            found.extend(last.take());
        }
    }
    found.extend(last);
    found
}

fn refused_unit(line: &str) -> Option<(String, String)> {
    let (_, unit) = line.split_once("could not compile `")?;
    let (package, unit) = unit.split_once("` (")?;
    let (unit, _) = unit.split_once(')')?;
    Some((package.to_owned(), unit.to_owned()))
}

fn failed_unit(line: &str) -> Option<((String, String), usize)> {
    let unit = refused_unit(line)?;
    let errors = line.split_once(" due to ").map_or(0, |(_, errors)| {
        let count = errors.split(' ').next().unwrap_or_default();
        count.parse().unwrap_or(1)
    });
    Some((unit, errors))
}

fn stopped_by(output: &Output, package: &Package, all: &[Package]) -> String {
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
    let is_about = |first: &str, name: &str| {
        let names = [format!("`{name}`"), format!("`{name} v")];
        names.iter().any(|name| first.contains(name))
    };
    let about = |name: &str| errors.iter().find(|(first, _)| is_about(first, name));
    let is_elsewhere =
        |(first, _): &&(&str, String)| !all.iter().any(|package| is_about(first, &package.name));
    needed(package, all)
        .into_iter()
        .find_map(about)
        .or_else(|| errors.iter().find(is_elsewhere))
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
    let mut command = offline::command(cargo, online);
    _ = command
        .arg("clippy")
        .args([
            "--workspace",
            "--all-targets",
            "--keep-going",
            "--message-format=json",
        ])
        .env("CARGO_TERM_COLOR", "never")
        .current_dir(&workspace.root);
    if locked {
        _ = command.arg("--locked");
    }
    if !online {
        _ = command.arg("--offline");
    }
    let target = private_target(root, &workspace.root, &workspace.target);
    if let Some(target) = &target {
        _ = command.arg("--target-dir").arg(target);
    }
    let since = SystemTime::now() - Duration::from_secs(2);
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
                let of = (event.package_id, canonical(&target.src_path));
                run.artifacts
                    .extend(artifact.map(|artifact| (of.clone(), artifact)));
                if !profile.test {
                    let built = run.features.entry(of.clone()).or_default();
                    _ = built.insert(event.features);
                }
                _ = run.built.insert((of, profile.test));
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
                let of = (event.package_id.clone(), canonical(&target.src_path));
                run.record_error(of, &path, &message);
            }
            let told = message.rendered.as_deref().unwrap_or(line);
            let told = message.primary().map_or_else(
                || told.to_owned(),
                |span| told.replace(&span.file_name, &path),
            );
            let place = message
                .primary()
                .map(|span| (path.clone(), span.line_start, span.column_start));
            if seen.insert((told, place)) {
                run.record(line, event.package_id, path, &message);
            }
        }
    }
    if !output.status.success() {
        let built = target.as_ref().unwrap_or(&workspace.target);
        let moved = workspace.build.iter().filter(|build| *build != built);
        let folders = std::iter::once(built).chain(moved);
        run.lists = folders.flat_map(|dir| written(dir, since)).collect();
        let told = String::from_utf8_lossy(&output.stderr);
        run.refused = refused(&told);
        run.failed = told.lines().filter_map(failed_unit).collect();
        run.failure = Some(output);
        let packages = &workspace.packages;
        run.benched = packages.iter().flat_map(benched).collect();
        let mut dependencies = packages.iter().flat_map(|package| &package.dependencies);
        let platform = dependencies
            .any(|dep| dep.target.is_some())
            .then(|| Platform::here(&workspace.root, online))
            .flatten();
        run.asked = asked_features(packages, platform.as_ref(), true);
    }
    Ok(run)
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path())
}

fn written(target: &Path, since: SystemTime) -> Vec<PathBuf> {
    let bases = std::iter::once(target.to_path_buf()).chain(entries(target));
    let is_new = |list: &PathBuf| {
        let written = list.metadata().and_then(|of| of.modified());
        written.is_ok_and(|written| written >= since)
    };
    bases
        .flat_map(|base| {
            let debug = base.join("debug");
            let units = entries(&debug.join("build")).flat_map(|package| entries(&package));
            let units = units.map(|unit| unit.join("out"));
            units.chain([debug.join("deps"), debug.join("examples")])
        })
        .flat_map(|folder| entries(&folder))
        .filter(|path| path.extension().is_some_and(|ext| ext == "d"))
        .filter(is_new)
        .collect()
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
    let (mut by_manifest, _) = by_manifest(files);
    let mut checked = Vec::new();
    for workspace in workspaces(&cargo, files, online).0 {
        let own = workspace.own(&mut by_manifest);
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
            .flat_map(|target| super::rust_modules::may_hold(&target.written))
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
                && !run.got_anywhere()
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
        ..failure(manifest, error.to_string())
    };
    let (workspaces, broken) = workspaces(&cargo, files, online);
    let (mut by_manifest, mut loose) = by_manifest(files);
    for (manifest, error) in broken {
        drop(by_manifest.remove(&canonical(&manifest)));
        linted.failed.push(broke(&manifest, &error));
    }
    let mut read = BTreeSet::new();
    let mut unread = BTreeSet::new();
    for workspace in workspaces {
        let own = workspace.own(&mut by_manifest);
        if workspace.packages.is_empty() {
            loose.extend(own);
            continue;
        }
        match clippy(&cargo, root, &workspace, online) {
            Ok(run) => {
                let holders = Holders::of(&workspace, &run);
                for (manifest, reason) in unchecked(&holders, &run, files, &wanted, online) {
                    linted.failed.push(failure(&manifest, reason));
                }
                if run.got_anywhere() {
                    let is_left =
                        |file: &PathBuf| run.failure.is_none() || holders.missed(file).is_empty();
                    unread.extend(own.into_iter().filter(is_left));
                    read.extend(holders.checked);
                }
                linted.found.extend(run.found);
            }
            Err(error) => {
                let manifest = workspace.root.join("Cargo.toml");
                linted.failed.push(broke(&manifest, &error));
            }
        }
    }
    unread.extend(by_manifest.into_values().flatten());
    for left in [&mut loose, &mut unread] {
        left.retain(|file| !read.contains(&canonical(file)));
    }
    let notes = [
        (loose, "outside every crate"),
        (unread, "in no target that cargo could build here"),
    ];
    let notes = notes.iter();
    linted
        .notes
        .extend(notes.filter_map(|(left, why)| unlinted(root, files, left, why)));
    let shown = |item: &Found| item.rule == "cargo/lockfile" || wanted.contains(&item.path);
    linted.found = once(linted.found.into_iter().filter(shown));
    linted
}

fn once(found: impl Iterator<Item = Found>) -> Vec<Found> {
    let mut places = HashMap::new();
    let mut kept: Vec<Found> = Vec::new();
    for item in found {
        let place = (item.path.clone(), item.line, item.column);
        let at = (place, item.rule.clone(), item.message.clone());
        let first = *places.entry(at).or_insert(kept.len());
        if let Some(first) = kept.get_mut(first) {
            if item.severity == Severity::Error {
                first.severity = Severity::Error;
            }
        } else {
            kept.push(item);
        }
    }
    kept
}

fn unchecked(
    holders: &Holders<'_>,
    run: &Run,
    files: &[PathBuf],
    wanted: &BTreeSet<String>,
    online: bool,
) -> Vec<(PathBuf, String)> {
    let workspace = holders.workspace;
    let Some(output) = &run.failure else {
        return Vec::new();
    };
    if !run.got_anywhere() {
        let reason = super::reason_from(output, "error");
        let hint = offline::hint(output, online);
        let names = workspace.names(files).join(", ");
        let names = Some(names).filter(|names| !names.is_empty());
        let names = names.map_or_else(String::new, |names| format!("; unchecked crates: {names}"));
        return vec![(
            workspace.root.join("Cargo.toml"),
            format!("cargo clippy failed: {reason}{hint}{names}"),
        )];
    }
    let asked: BTreeSet<(&String, &PathBuf)> = files
        .iter()
        .flat_map(|file| holders.unchecked(file))
        .map(|(package, target)| (&package.id, &target.src_path))
        .collect();
    workspace
        .packages
        .iter()
        .filter_map(|package| {
            let is_told = |error: &&CrateError| error.stops && wanted.contains(&error.path);
            let kept = |target: &Target| {
                let has_error = run.errors_in(package, &[target]).any(|error| error.stops);
                if !has_error {
                    return None;
                }
                let kept = run.kept_from_tests(package, target, &workspace.packages);
                let is_explained = kept.iter().any(is_told);
                kept.first()
                    .filter(|_| !is_explained)
                    .map(|error| error.text.clone())
            };
            let is_shown = |target: &Target| {
                if kept(target).is_some() {
                    return false;
                }
                if run.errors_in(package, &[target]).any(|error| error.stops) {
                    return run
                        .errors_in(package, &[target])
                        .any(|error| is_told(&error));
                }
                let before = package
                    .targets
                    .iter()
                    .filter(|target| target.is_built_first());
                before
                    .into_iter()
                    .any(|before| run.is_blocked_by(package, before, wanted))
            };
            let missed: Vec<&Target> = run
                .unfinished(package)
                .into_iter()
                .filter(|target| asked.contains(&(&package.id, &target.src_path)))
                .filter(|target| !is_shown(target))
                .collect();
            (!missed.is_empty()).then(|| {
                let kept = missed.iter().find_map(|target| kept(target));
                let reason = kept
                    .unwrap_or_else(|| run.reason(output, package, &missed, &workspace.packages));
                (package.manifest_path.clone(), reason)
            })
        })
        .collect()
}

type Held<'a> = (&'a Package, &'a Target);

struct Holders<'a> {
    workspace: &'a Workspace,
    members: BTreeMap<PathBuf, &'a Package>,
    missed: Vec<(Held<'a>, BTreeSet<PathBuf>)>,
    checked: BTreeSet<PathBuf>,
    own: BTreeSet<(Compiled, PathBuf)>,
}

impl<'a> Holders<'a> {
    fn of(workspace: &'a Workspace, run: &Run) -> Self {
        let mut listed: BTreeMap<Compiled, BTreeSet<PathBuf>> = BTreeMap::new();
        let members = workspace.packages.iter().map(|package| &package.id);
        let members: BTreeSet<&String> = members.collect();
        let artifacts = run.artifacts.iter();
        for (target, artifact) in artifacts.filter(|((id, _), _)| members.contains(id)) {
            if let Some(files) = super::rust_modules::listed_by_rustc(artifact, &workspace.root) {
                listed.entry(target.clone()).or_default().extend(files);
            }
        }
        let mut missed = Vec::new();
        let mut checked = BTreeSet::new();
        let mut own = BTreeSet::new();
        for package in &workspace.packages {
            for target in &package.targets {
                let files = || super::rust_modules::may_hold(&target.written);
                if run.finished(package, target) {
                    let of = (package.id.clone(), target.src_path.clone());
                    let built = listed.remove(&of);
                    let refused = run
                        .is_refused(package, target)
                        .then(|| run.listed(target, &workspace.root).unwrap_or_else(files));
                    let read = match (built, refused) {
                        (None, None) => files(),
                        (built, refused) => built.into_iter().chain(refused).flatten().collect(),
                    };
                    own.extend(read.iter().map(|file| (of.clone(), file.clone())));
                    checked.extend(read);
                } else if run.expected(package, target) {
                    missed.push(((package, target), files()));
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
            own,
        }
    }

    fn missed(&self, file: &Path) -> Vec<Held<'a>> {
        let Some(manifest) = manifest(file).map(|manifest| canonical(&manifest)) else {
            return Vec::new();
        };
        let package = self.members.get(&manifest);
        if package.is_none() && manifest != canonical(&self.workspace.root.join("Cargo.toml")) {
            return Vec::new();
        }
        let file = canonical(file);
        let holders: Vec<Held<'a>> = self
            .missed
            .iter()
            .filter(|(_, files)| files.contains(&file))
            .map(|(held, _)| *held)
            .collect();
        let is_read = |package: &&Package| {
            nearest(&file, package).any(|target| {
                let of = (package.id.clone(), target.src_path.clone());
                self.own.contains(&(of, file.clone()))
            })
        };
        if !holders.is_empty() || package.is_none_or(is_read) {
            return holders;
        }
        let package = package.into_iter();
        package
            .flat_map(|package| nearest(&file, package).map(move |target| (*package, target)))
            .filter(|(package, target)| {
                self.missed.iter().any(|((other, missed), _)| {
                    other.id == package.id && missed.src_path == target.src_path
                })
            })
            .collect()
    }

    fn unchecked(&self, file: &Path) -> Vec<Held<'a>> {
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
    use super::{Platform, lockfile_refused, refused, relative_inside};

    #[test]
    fn a_compiler_that_crashed_did_not_finish() {
        let units = refused(
            "error: could not compile `a` (lib) due to 1 previous error\n\
             error: could not compile `b` (lib)\n\nCaused by:\n  \
             process didn't exit successfully: `rustc` (signal: 9, SIGKILL: kill)\n\
             error: could not compile `v` (lib)\n\nCaused by:\n  \
             process didn't exit successfully: `rustc` (exit status: 1)\n\
             error: could not compile `c` (bin \"c\" test) due to 1 previous error\n\
             error: failed to run custom build command for `d v0.1.0`\n\nCaused by:\n  \
             process didn't exit successfully: `build-script-build` (exit status: 3)\n",
        );
        let expected = [("a", "lib"), ("v", "lib"), ("c", "bin \"c\" test")];
        let expected = expected.map(|(package, unit)| (package.to_owned(), unit.to_owned()));
        assert_eq!(units, expected.into());
    }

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
