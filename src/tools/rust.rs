use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result, anyhow, bail};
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
            super::message::message(&stderr).replace("<stdin>", &path.display().to_string())
        );
    }
    let formatted = String::from_utf8(output.stdout)?;
    if drops_a_comment(text, &formatted) {
        bail!("rustfmt drops a comment from this file, so it was left as it was");
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    if formatted != text
        && formatted == body.replace("\r\n", "\n")
        && keeps_line_endings(&rustfmt, &dir)
    {
        return Ok(text.to_owned());
    }
    Ok(formatted)
}

fn keeps_line_endings(rustfmt: &Path, dir: &Path) -> bool {
    static KEEPS: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(Mutex::default);
    *KEEPS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(dir.to_path_buf())
        .or_insert_with(|| {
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
struct Metadata {
    workspace_root: PathBuf,
    target_directory: PathBuf,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
}

impl Package {
    fn unlinted(&self, root: &Path, checked: &Checked, wanted: &BTreeSet<String>) -> bool {
        let entries: BTreeSet<String> = self
            .targets
            .iter()
            .map(|target| crate::engine::relative(root, &target.src_path))
            .collect();
        self.targets
            .iter()
            .filter(|target| !target.is_build_script() && target.required_features.is_empty())
            .map(|target| crate::engine::relative(root, &target.src_path))
            .filter(|entry| !checked.targets.contains(entry))
            .any(|entry| {
                let dir = entry.rsplit_once('/').map_or("", |(dir, _)| dir);
                wanted.iter().any(|file| {
                    !checked.files.contains(file)
                        && (*file == entry
                            || (Path::new(file).starts_with(dir) && !entries.contains(file)))
                })
            })
    }
}

#[derive(Default)]
struct Checked {
    targets: BTreeSet<String>,
    files: BTreeSet<String>,
}

struct Workspace {
    root: PathBuf,
    target: PathBuf,
    members: Vec<Package>,
}

fn metadata(cargo: &Path, manifest: &Path) -> Result<Metadata> {
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(file_dir(manifest))
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    serde_json::from_slice(&output.stdout).context("cargo metadata printed invalid JSON")
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

type Broken = Vec<(PathBuf, anyhow::Error)>;

fn workspaces(cargo: &Path, files: &[PathBuf]) -> (Vec<Workspace>, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    let wanted: BTreeSet<PathBuf> = manifests.iter().map(|path| canonical(path)).collect();
    let mut known = BTreeSet::new();
    let mut found: BTreeMap<PathBuf, Workspace> = BTreeMap::new();
    let mut broken = Vec::new();
    for manifest in manifests {
        if known.contains(&canonical(&manifest)) {
            continue;
        }
        match metadata(cargo, &manifest) {
            Ok(Metadata {
                workspace_root: root,
                target_directory: target,
                packages: mut members,
            }) => {
                known.extend(
                    members
                        .iter()
                        .map(|member| canonical(&member.manifest_path)),
                );
                _ = known.insert(canonical(&root.join("Cargo.toml")));
                members.retain(|member| wanted.contains(&canonical(&member.manifest_path)));
                let workspace = Workspace {
                    root: root.clone(),
                    target,
                    members,
                };
                drop(found.insert(root, workspace));
            }
            Err(error) => broken.push((manifest, error)),
        }
    }
    (found.into_values().collect(), together(broken))
}

fn together(broken: Broken) -> Broken {
    let mut causes: BTreeMap<String, Broken> = BTreeMap::new();
    for (manifest, error) in broken {
        causes
            .entry(format!("{error:#}"))
            .or_default()
            .push((manifest, error));
    }
    causes
        .into_values()
        .flat_map(|mut same| {
            let shared = same.first().and_then(|(first, _)| {
                first
                    .ancestors()
                    .skip(1)
                    .filter(|dir| same.iter().all(|(manifest, _)| manifest.starts_with(dir)))
                    .map(|dir| dir.join("Cargo.toml"))
                    .find(|manifest| manifest.is_file())
            });
            if let (Some(shared), Some((first, _))) = (shared, same.first_mut()) {
                *first = shared;
                same.truncate(1);
            }
            same
        })
        .collect()
}

#[derive(Deserialize)]
struct Event {
    reason: String,
    #[serde(default)]
    package_id: String,
    #[serde(default)]
    target: Target,
    #[serde(default)]
    filenames: Vec<PathBuf>,
    message: Option<Message>,
}

#[derive(Default, Deserialize)]
struct Target {
    kind: Vec<String>,
    src_path: PathBuf,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Target {
    fn is_build_script(&self) -> bool {
        self.kind.iter().any(|kind| kind == "custom-build")
    }
}

fn sources(artifact: &Path) -> Vec<PathBuf> {
    let listed = artifact.file_stem().and_then(|stem| {
        let stem = stem.to_string_lossy();
        let name = stem.strip_prefix("lib").unwrap_or(&stem);
        std::fs::read_to_string(artifact.with_file_name(format!("{name}.d"))).ok()
    });
    listed
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|line| line.strip_suffix(':'))
        .map(|path| PathBuf::from(path.replace("\\ ", " ")))
        .collect()
}

fn read_files(root: &Path, workspace: &Path, artifacts: &[PathBuf]) -> BTreeSet<String> {
    artifacts
        .iter()
        .flat_map(|artifact| sources(artifact))
        .map(|file| crate::engine::relative(root, &workspace.join(file)))
        .collect()
}

struct Stopped {
    reason: String,
    checked: Checked,
    explained: bool,
}

impl Stopped {
    fn unlinted(
        self,
        root: &Path,
        workspace: Workspace,
        fixes: &Fixes,
        wanted: &BTreeSet<String>,
    ) -> Broken {
        let shown = |id: &str| {
            fixes
                .broken
                .iter()
                .any(|(at, path)| at == id && wanted.contains(path))
        };
        let (left, done): (Vec<Package>, Vec<Package>) = workspace
            .members
            .into_iter()
            .partition(|member| !shown(&member.id) && member.unlinted(root, &self.checked, wanted));
        let manifests =
            if (left.is_empty() && !self.explained) || (done.is_empty() && left.len() > 1) {
                vec![workspace.root.join("Cargo.toml")]
            } else {
                left.into_iter()
                    .map(|member| member.manifest_path)
                    .collect()
            };
        manifests
            .into_iter()
            .map(|manifest| (manifest, anyhow!("cargo clippy failed: {}", self.reason)))
            .collect()
    }
}

#[derive(Deserialize)]
struct Suggested {
    message: rustfix::diagnostics::Diagnostic,
}

#[derive(Default)]
struct Fixes {
    suggestions: Vec<(String, rustfix::Suggestion)>,
    broken: BTreeSet<(String, String)>,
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

fn run_clippy(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    target: &Path,
    online: bool,
    found: &mut Vec<Found>,
) -> Result<Option<Output>> {
    let lock = workspace.join("Cargo.lock");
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
        .current_dir(workspace);
    if locked {
        _ = command.arg("--locked");
    }
    if !online {
        _ = command.arg("--offline");
    }
    if let Some(target) = private_target(root, workspace, target) {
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
        found.push(stale_lockfile(root, &lock));
        return Ok(None);
    }
    Ok(Some(output))
}

fn clippy(
    cargo: &Path,
    root: &Path,
    Workspace {
        root: workspace,
        target,
        ..
    }: &Workspace,
    online: bool,
    found: &mut Vec<Found>,
    fixes: &mut Fixes,
) -> Result<Option<Stopped>> {
    let Some(output) = run_clippy(cargo, root, workspace, target, online, found)? else {
        return Ok(None);
    };
    let mut explained = false;
    let mut checked = Checked::default();
    let mut failed = BTreeSet::new();
    let mut artifacts = Vec::new();
    let mut seen = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(Event {
            reason,
            package_id,
            target,
            filenames,
            message,
        }) = serde_json::from_str::<Event>(line)
        else {
            continue;
        };
        let entry = crate::engine::relative(root, &target.src_path);
        if reason == "compiler-artifact" {
            artifacts.extend(filenames);
            _ = checked.targets.insert(entry);
            continue;
        }
        let Some(message) = message else {
            continue;
        };
        if reason != "compiler-message" || !matches!(message.level.as_str(), "error" | "warning") {
            continue;
        }
        if !seen.insert(message.rendered.clone().unwrap_or_else(|| line.to_owned())) {
            continue;
        }
        let Some(span) = message.spans.iter().find(|span| span.is_primary) else {
            continue;
        };
        let path = crate::engine::relative(root, &workspace.join(&span.file_name));
        let code = message
            .code
            .as_ref()
            .map_or("rustc", |code| code.code.as_str());
        if message.level == "error" {
            if code == "rustc" || compile_error(code) {
                _ = fixes.broken.insert((package_id.clone(), path.clone()));
                _ = failed.insert(entry);
            } else {
                _ = checked.targets.insert(entry);
            }
        }
        if let Ok(Suggested { message }) = serde_json::from_str(line)
            && let Some(suggestion) = rustfix::collect_suggestions(
                &message,
                &std::collections::HashSet::<String>::new(),
                rustfix::Filter::MachineApplicableOnly,
            )
        {
            fixes.suggestions.push((package_id, suggestion));
        }
        let severity = if message.level == "error" {
            Severity::Error
        } else {
            Severity::Warn
        };
        let rule = code
            .strip_prefix("clippy::")
            .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"));
        explained |= message.level == "error";
        found.push(Found {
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
    if output.status.success() {
        return Ok(None);
    }
    checked.targets.retain(|entry| !failed.contains(entry));
    checked.files = read_files(root, workspace, &artifacts);
    Ok(Some(Stopped {
        reason: super::reason(&output),
        checked,
        explained,
    }))
}

pub(crate) fn available() -> bool {
    program("RASP_CARGO", "cargo").is_some()
}

const FIX_PASSES: usize = 4;

type Edits = BTreeMap<String, (String, String)>;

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
        let mut offered = Fixes::default();
        if clippy(
            &cargo,
            root,
            &workspace,
            online,
            &mut Vec::new(),
            &mut offered,
        )
        .is_err()
        {
            continue;
        }
        let known = offered.broken.clone();
        for _ in 0..FIX_PASSES {
            let mut edits = apply(root, &workspace.root, &wanted, offered)?;
            offered = Fixes::default();
            while !edits.is_empty() {
                offered = Fixes::default();
                drop(clippy(
                    &cargo,
                    root,
                    &workspace,
                    online,
                    &mut Vec::new(),
                    &mut offered,
                )?);
                let new = &offered.broken - &known;
                if new.is_empty() {
                    break;
                }
                for path in culprits(&edits, &new) {
                    if let Some((_, before)) = edits.remove(&path) {
                        crate::write::replace(&root.join(&path), before)?;
                    }
                    _ = wanted.remove(&path);
                }
            }
            fixed.extend(edits.into_keys());
        }
    }
    Ok(fixed.len())
}

fn culprits(edits: &Edits, broken: &BTreeSet<(String, String)>) -> Vec<String> {
    let of = |guilty: &dyn Fn(&str, &str) -> bool| -> Vec<String> {
        edits
            .iter()
            .filter(|(path, (package, _))| guilty(package, path))
            .map(|(path, _)| path.clone())
            .collect()
    };
    let by_file = of(&|_, path| broken.iter().any(|(_, at)| at == path));
    if !by_file.is_empty() {
        return by_file;
    }
    let by_package = of(&|package, _| broken.iter().any(|(at, _)| at == package));
    if !by_package.is_empty() {
        return by_package;
    }
    of(&|_, _| true)
}

fn apply(root: &Path, workspace: &Path, wanted: &BTreeSet<String>, fixes: Fixes) -> Result<Edits> {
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
    let mut edits = Edits::new();
    for (path, (package, suggestions)) in by_file {
        let file = root.join(&path);
        let text = std::fs::read_to_string(&file)?;
        let mut code = rustfix::CodeFix::new(&text);
        for suggestion in suggestions.iter().rev() {
            drop(code.apply(suggestion));
        }
        let updated = code.finish()?;
        if updated != text {
            crate::write::replace(&file, updated)?;
            drop(edits.insert(path, (package, text)));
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
    let (workspaces, mut broken) = workspaces(&cargo, files);
    for workspace in workspaces {
        let mut offered = Fixes::default();
        match clippy(
            &cargo,
            root,
            &workspace,
            online,
            &mut linted.found,
            &mut offered,
        ) {
            Ok(None) => {}
            Ok(Some(stopped)) => {
                broken.extend(stopped.unlinted(root, workspace, &offered, &wanted));
            }
            Err(error) => broken.push((workspace.root.join("Cargo.toml"), error)),
        }
    }
    linted
        .found
        .retain(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path));
    linted.failed = broken
        .into_iter()
        .map(|(manifest, error)| FileFailure {
            tool: "clippy",
            path: crate::engine::relative(root, &manifest),
            reason: format!("{error:#}"),
        })
        .collect();
    linted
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
