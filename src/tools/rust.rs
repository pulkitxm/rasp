use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;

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

fn without_nightly_options(stderr: &str) -> String {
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

fn resolve(dir: &Path) -> Resolved {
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

fn file_dir(path: &Path) -> PathBuf {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn manifest(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
}

fn edition(path: &Path) -> Option<String> {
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

const CONFIGS: [&str; 2] = [".rustfmt.toml", "rustfmt.toml"];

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

fn ignored_by_config(path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let Some(config) = path
        .ancestors()
        .skip(1)
        .flat_map(|dir| CONFIGS.map(|name| dir.join(name)))
        .find(|config| {
            std::fs::metadata(config).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
        })
    else {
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
            stderr
                .trim()
                .replace("<stdin>", &path.display().to_string())
        );
    }
    let formatted = String::from_utf8(output.stdout)?;
    if drops_a_comment(text, &formatted) {
        bail!("rustfmt drops a comment from this file, so it was left as it was");
    }
    if formatted != text
        && formatted == text.replace("\r\n", "\n")
        && keeps_line_endings(&rustfmt, path)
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
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
    src_path: PathBuf,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Target {
    fn is(&self, kinds: &[&str]) -> bool {
        self.kind.iter().any(|kind| kinds.contains(&kind.as_str()))
    }
}

fn metadata(cargo: &Path, manifest: &Path) -> Result<Workspace> {
    let manifest = std::path::absolute(manifest)?;
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(&manifest)
        .current_dir(manifest.parent().unwrap_or(&manifest))
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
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

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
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
        match metadata(cargo, &manifest) {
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

#[derive(Default)]
struct Run {
    found: Vec<Found>,
    suggestions: Vec<(String, rustfix::Suggestion)>,
    broken: BTreeSet<(String, String)>,
    errors: Vec<CrateError>,
    built: BTreeSet<(PathBuf, bool)>,
    failure: Option<Output>,
}

impl Run {
    fn errors_in<'a>(&'a self, targets: &'a [&Target]) -> impl Iterator<Item = &'a CrateError> {
        self.errors
            .iter()
            .filter(|error| targets.iter().any(|target| target.src_path == error.target))
    }

    fn finished(&self, target: &Target) -> bool {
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

    fn unfinished<'a>(&self, package: &'a Package) -> Vec<&'a Target> {
        if self.failure.is_none() {
            return Vec::new();
        }
        let (optional, always): (Vec<&Target>, Vec<&Target>) = package
            .targets
            .iter()
            .filter(|target| !self.finished(target))
            .partition(|target| {
                !target.required_features.is_empty() && self.errors_in(&[target]).next().is_none()
            });
        if always.is_empty() {
            return Vec::new();
        }
        always.into_iter().chain(optional).collect()
    }

    fn unchecked(&self, workspace: &Workspace) -> BTreeSet<String> {
        workspace
            .packages
            .iter()
            .filter(|package| !self.unfinished(package).is_empty())
            .map(|package| package.id.clone())
            .collect()
    }

    fn record_error(&mut self, target: &Path, path: &str, message: &Message) {
        if message.level != "error" || message.text.starts_with("aborting due to") {
            return;
        }
        let text = message.primary().map_or_else(
            || message.text.clone(),
            |span| format!("{path}:{}: {}", span.line_start, message.text),
        );
        self.errors.push(CrateError {
            target: canonical(target),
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
            .map_or_else(|| stopped_by(output, package), |error| error.text.clone())
    }
}

fn stopped_by(output: &Output, package: &Package) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut errors: Vec<(&str, String)> = Vec::new();
    for line in stderr.lines().filter(|line| !line.starts_with("warning: ")) {
        if let Some(first) = line.strip_prefix("error: ") {
            errors.push((first, first.to_owned()));
        } else if let Some((_, whole)) = errors.last_mut() {
            whole.push('\n');
            whole.push_str(line);
        }
    }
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
    fn code(&self) -> &str {
        self.code.as_ref().map_or("rustc", |code| &code.code)
    }

    fn primary(&self) -> Option<&Span> {
        self.spans.iter().find(|span| span.is_primary)
    }

    fn stops_the_crate(&self) -> bool {
        self.level == "error" && (self.code() == "rustc" || compile_error(self.code()))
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
    let mut command = Command::new(cargo);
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
                _ = run.built.insert((target.src_path, profile.test));
            }
        } else if event.reason == "compiler-message"
            && let Some(message) = event.message
            && matches!(message.level.as_str(), "error" | "warning")
        {
            let path = message.primary().map_or_else(String::new, |span| {
                crate::engine::relative(root, &workspace.root.join(&span.file_name))
            });
            if let Some(target) = event.target {
                run.record_error(&target.src_path, &path, &message);
            }
            if seen.insert(message.rendered.clone().unwrap_or_else(|| line.to_owned())) {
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

type Edits = BTreeMap<String, Edit>;

pub(crate) fn fix(root: &Path, files: &[PathBuf], online: bool) -> Result<usize> {
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return Ok(0);
    };
    let mut wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut fixed = BTreeSet::new();
    for workspace in workspaces(&cargo, files).0 {
        let check = || clippy(&cargo, root, &workspace, online);
        let Ok(mut offered) = check() else {
            continue;
        };
        let known = (offered.broken.clone(), offered.unchecked(&workspace));
        for _ in 0..FIX_PASSES {
            let mut edits = apply(root, &workspace.root, &wanted, offered)?;
            let verified = loop {
                if edits.is_empty() {
                    break None;
                }
                let Ok(run) = check() else {
                    restore(root, edits)?;
                    break None;
                };
                let new = (
                    &run.broken - &known.0,
                    &run.unchecked(&workspace) - &known.1,
                );
                if new.0.is_empty() && new.1.is_empty() {
                    break Some((run, edits));
                }
                let guilty = culprits(&edits, &new);
                let taken_back;
                (taken_back, edits) = edits
                    .into_iter()
                    .partition(|(path, _)| guilty.contains(path));
                restore(root, taken_back)?;
                wanted.retain(|path| !guilty.contains(path));
            };
            let Some((run, edits)) = verified else {
                break;
            };
            offered = run;
            fixed.extend(edits.into_keys());
        }
    }
    Ok(fixed.len())
}

fn restore(root: &Path, edits: Edits) -> Result<()> {
    let mut restored = Ok(());
    for (path, edit) in edits {
        let file = root.join(&path);
        if std::fs::read(&file).is_ok_and(|now| now != edit.after.as_bytes()) {
            continue;
        }
        let written = crate::write::replace(&file, edit.before)
            .with_context(|| format!("cannot put back {path}"));
        restored = restored.and(written);
    }
    restored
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

fn apply(root: &Path, workspace: &Path, wanted: &BTreeSet<String>, fixes: Run) -> Result<Edits> {
    let mut by_file: BTreeMap<String, (String, Vec<rustfix::Suggestion>)> = BTreeMap::new();
    for (package, suggestion) in fixes.suggestions {
        if fixes.broken.iter().any(|(at, _)| *at == package) {
            continue;
        }
        let paths: BTreeSet<String> = suggestion
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .map(|replacement| workspace.join(&replacement.snippet.file_name))
            .map(|path| crate::engine::relative(root, &path))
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
    let mut pending = Vec::new();
    for (path, (package, suggestions)) in by_file {
        let before = std::fs::read_to_string(root.join(&path))?;
        let mut code = rustfix::CodeFix::new(&before);
        for suggestion in suggestions.iter().rev() {
            drop(code.apply(suggestion));
        }
        let after = code.finish()?;
        if after != before {
            let edit = Edit {
                package,
                before,
                after,
            };
            pending.push((path, edit));
        }
    }
    let mut edits = Edits::new();
    for (path, edit) in pending {
        let written = crate::engine::overwrite(&root.join(&path), &edit.before, &edit.after)
            .with_context(|| format!("cannot write {path}"));
        drop(edits.insert(path, edit));
        if written.is_err() {
            restore(root, edits)?;
            return written.map(|()| Edits::new());
        }
    }
    Ok(edits)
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
    };
    let (workspaces, broken) = workspaces(&cargo, files);
    for (manifest, error) in broken {
        linted.failed.push(failure(&manifest, error.to_string()));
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
                linted.failed.push(failure(&manifest, error.to_string()));
            }
        }
    }
    linted
        .found
        .retain(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path));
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
    if run.built.is_empty() && run.errors.is_empty() {
        let reason = super::reason_from(output, "error");
        return vec![(
            workspace.root.join("Cargo.toml"),
            format!("cargo clippy failed: {reason}"),
        )];
    }
    let members: BTreeMap<PathBuf, &Package> = workspace
        .packages
        .iter()
        .map(|package| (canonical(&package.manifest_path), package))
        .collect();
    let workspace_manifest = canonical(&workspace.root.join("Cargo.toml"));
    let mut asked = BTreeSet::new();
    for file in files {
        let Some(manifest) = manifest(file).map(|manifest| canonical(&manifest)) else {
            continue;
        };
        if let Some(package) = members.get(&manifest) {
            asked.extend(holders(&canonical(file), package.targets.iter()));
        } else if manifest == workspace_manifest {
            let targets = workspace.packages.iter().flat_map(|p| &p.targets);
            asked.extend(holders(&canonical(file), targets));
        }
    }
    workspace
        .packages
        .iter()
        .filter_map(|package| {
            let unfinished = run.unfinished(package);
            let all: Vec<&Target> = package.targets.iter().collect();
            let missed = unfinished
                .iter()
                .any(|target| asked.contains(&target.src_path));
            let shown = run
                .errors_in(&all)
                .any(|error| wanted.contains(&error.path));
            (missed && !shown).then(|| {
                let reason = run.reason(output, package, &unfinished);
                (package.manifest_path.clone(), reason)
            })
        })
        .collect()
}

fn holders<'a>(file: &Path, targets: impl Iterator<Item = &'a Target>) -> Vec<&'a PathBuf> {
    let targets: Vec<&Target> = targets.collect();
    if let Some(root) = targets.iter().find(|target| target.src_path == file) {
        return vec![&root.src_path];
    }
    let depth = |target: &Target| {
        let dir = target.src_path.parent()?;
        (!target.is(&["custom-build"]) && file.starts_with(dir)).then(|| dir.components().count())
    };
    let nearest = targets.iter().filter_map(|target| depth(target)).max();
    targets
        .into_iter()
        .filter(|target| nearest.is_none() || depth(target) == nearest)
        .map(|target| &target.src_path)
        .collect()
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
