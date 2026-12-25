use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;

use super::covering::{covering, holds_only};
use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Fixed, Found, Linter};
use crate::diagnostic::Severity;

mod unchecked;

use self::unchecked::Reach;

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
        && keeps_line_endings(rustfmt, &file_dir(path))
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

fn cargo(program: &Path, online: bool) -> Command {
    let mut command = Command::new(program);
    if !online {
        unchecked::cargo_offline(&mut command);
    }
    command
}

fn located(program: &Path, manifest: &Path, online: bool) -> Result<PathBuf> {
    let home = manifest.parent().context("a manifest without a folder")?;
    let output = cargo(program, online)
        .args(["locate-project", "--workspace", "--message-format=plain"])
        .arg("--manifest-path")
        .arg(manifest)
        .current_dir(home)
        .output()
        .with_context(|| format!("cannot run {}", program.display()))?;
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let stderr = String::from_utf8_lossy(&output.stderr);
    match path.parent() {
        Some(workspace) if output.status.success() => Ok(workspace.to_path_buf()),
        _ if let Some(workspace) = linked(program, manifest, &stderr, online) => Ok(workspace),
        _ => bail!(
            "{}{}",
            unchecked::reason(&output),
            unchecked::hint(online, &stderr)
        ),
    }
}

#[derive(Default)]
struct Own {
    manifests: BTreeSet<PathBuf>,
    files: BTreeSet<PathBuf>,
}

impl Own {
    fn linted(
        &self,
        program: &Path,
        workspace: &Path,
        online: bool,
        mut crates: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    ) -> impl Iterator<Item = PathBuf> {
        let is_known = |manifest: &PathBuf| self.manifests.contains(manifest);
        if !crates.keys().all(is_known)
            && let Some(members) = unchecked::folders(program, workspace, online)
        {
            let folder = |manifest: &Path| manifest.parent().map(unchecked::real);
            crates.retain(|manifest, _| folder(manifest).is_some_and(|dir| members.contains(&dir)));
        }
        crates.into_values().flatten()
    }
}

#[derive(Default)]
struct Located {
    workspaces: BTreeMap<PathBuf, Own>,
    lost: Vec<(PathBuf, anyhow::Error)>,
    loose: BTreeSet<PathBuf>,
}

fn linked(program: &Path, manifest: &Path, error: &str, online: bool) -> Option<PathBuf> {
    let workspace = error
        .lines()
        .find_map(|line| line.trim().strip_prefix("workspace: "))?;
    let workspace = Path::new(workspace).parent()?;
    let folder = dunce::canonicalize(manifest.parent()?).ok()?;
    unchecked::folders(program, workspace, online)?
        .contains(&folder)
        .then(|| workspace.to_path_buf())
}

fn workspaces(program: &Path, files: &[PathBuf], online: bool) -> Located {
    let mut found = Located::default();
    let mut crates: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
    for file in files {
        if let Some(manifest) = manifest(file) {
            _ = crates.entry(manifest).or_default().insert(file.clone());
        } else {
            _ = found.loose.insert(file.clone());
        }
    }
    for (manifest, files) in crates {
        match located(program, &manifest, online) {
            Ok(workspace) => {
                let own = found.workspaces.entry(workspace).or_default();
                own.files.extend(files);
                _ = own.manifests.insert(manifest);
            }
            Err(error) => found.lost.push((manifest, error)),
        }
    }
    found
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

#[derive(Deserialize)]
struct Event {
    reason: String,
    #[serde(default)]
    package_id: String,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Suggested {
    message: rustfix::diagnostics::Diagnostic,
}

#[derive(Default)]
struct Fixes {
    suggestions: Vec<(String, rustfix::Suggestion)>,
    broken: BTreeSet<(String, String)>,
    read: BTreeMap<String, String>,
    denied: BTreeSet<String>,
    failure: Option<Failure>,
}

#[derive(Default)]
struct Failure {
    whole: BTreeSet<String>,
    borrowed: BTreeSet<PathBuf>,
    reason: String,
}

impl Fixes {
    fn of(root: &Path, wanted: &BTreeSet<String>) -> Self {
        let read = |path: &String| {
            let text = std::fs::read_to_string(root.join(path)).ok()?;
            Some((path.clone(), text))
        };
        Self {
            read: wanted.iter().filter_map(read).collect(),
            ..Self::default()
        }
    }

    fn is_checked(&self, package: &str) -> bool {
        self.failure
            .as_ref()
            .is_none_or(|failure| failure.whole.contains(package))
    }

    fn is_shared(&self, file: &Path) -> bool {
        let manifest = manifest(&unchecked::real(file));
        let failure = self.failure.as_ref().zip(manifest);
        failure.is_some_and(|(failure, manifest)| failure.borrowed.contains(&manifest))
    }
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

#[derive(Deserialize)]
struct Metadata {
    target_directory: PathBuf,
}

fn private_target(program: &Path, root: &Path, workspace: &Path, online: bool) -> Option<PathBuf> {
    if std::env::var_os("CARGO_TARGET_DIR").is_some() || workspace.join("target").exists() {
        return None;
    }
    let output = cargo(program, online)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let target = serde_json::from_slice::<Metadata>(&output.stdout)
        .ok()?
        .target_directory;
    if target.exists() {
        return None;
    }
    relative_inside(root, &target).and_then(|_| crate::cache::cargo_target(root, workspace))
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

fn clippy_failed(workspace: &Path, output: &Output) -> String {
    format!(
        "cargo clippy failed in {}: {}",
        workspace.display(),
        unchecked::reason(output)
    )
}

fn left_out(
    workspace: &Path,
    online: bool,
    output: &Output,
    left: Option<unchecked::Left>,
    explained: bool,
) -> Option<String> {
    let named = match left {
        Some(left) if !left.asked.is_empty() => {
            format!("; unchecked crates: {}", left.asked.join(", "))
        }
        Some(left) if left.others || explained => return None,
        _ => String::new(),
    };
    Some(format!(
        "{}{}{named}",
        clippy_failed(workspace, output),
        unchecked::hint(online, &String::from_utf8_lossy(&output.stderr))
    ))
}

fn rule(code: &str) -> String {
    code.strip_prefix("clippy::")
        .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"))
}

fn finding(rule: String, path: String, span: &Span, message: &Message) -> Found {
    Found {
        rule,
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
    }
}

type Place = (String, String, usize, usize, String);

#[derive(Default)]
struct Shared(BTreeMap<Place, (usize, bool)>);

impl Shared {
    fn repeats(&mut self, new: &Found, is_renamed: bool, found: &mut [Found]) -> bool {
        let at = (
            new.rule.clone(),
            new.path.clone(),
            new.line,
            new.column,
            new.message.clone(),
        );
        let (first, was_renamed) = *self.0.entry(at).or_insert((found.len(), is_renamed));
        let Some(first) = found.get_mut(first).filter(|_| is_renamed || was_renamed) else {
            return false;
        };
        if matches!(new.severity, Severity::Error) {
            first.severity = Severity::Error;
        }
        true
    }
}

fn shown_path(root: &Path, path: &Path, wanted: &BTreeSet<String>) -> String {
    let shown = crate::engine::relative(root, path);
    if !wanted.contains(&shown)
        && let (Ok(file), Ok(base)) = (dunce::canonicalize(path), dunce::canonicalize(root))
        && let Ok(rel) = file.strip_prefix(&base)
    {
        return crate::engine::relative(root, &root.join(rel));
    }
    shown
}

fn clippy_command(program: &Path, workspace: &Path, online: bool, locked: bool) -> Command {
    let mut command = cargo(program, online);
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
    command
}

fn clippy(
    program: &Path,
    root: &Path,
    workspace: &Path,
    online: bool,
    wanted: &BTreeSet<String>,
    fixes: &mut Fixes,
) -> Result<Checked> {
    let lock = workspace.join("Cargo.lock");
    let had_lock = lock.is_file();
    let locked = had_lock && !ignored(root, &lock);
    let mut command = clippy_command(program, workspace, online, locked);
    let run = unchecked::Run {
        target: private_target(program, root, workspace, online),
        since: SystemTime::now() - Duration::from_secs(2),
    };
    if let Some(target) = &run.target {
        _ = command.arg("--target-dir").arg(target);
    }
    let output = command
        .output()
        .with_context(|| format!("cannot run {}", program.display()))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !had_lock && lock.is_file() && !ignored(root, &lock) {
        drop(std::fs::remove_file(&lock));
    }
    if locked && !output.status.success() && lockfile_refused(&stderr) {
        fixes.failure = Some(Failure {
            reason: clippy_failed(workspace, &output),
            ..Failure::default()
        });
        return Ok(Checked {
            found: vec![stale_lockfile(root, &lock)],
            ..Checked::default()
        });
    }
    let mut built = unchecked::Built::default();
    let mut explained = false;
    let mut shared = Shared::default();
    let mut found: Vec<Found> = Vec::new();
    let mut seen = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        built.artifact(line);
        let Ok(Event {
            reason,
            package_id,
            message: Some(message),
        }) = serde_json::from_str::<Event>(line)
        else {
            continue;
        };
        if message.level.starts_with("error: ") {
            built.broken(line);
        }
        if reason != "compiler-message" || !matches!(message.level.as_str(), "error" | "warning") {
            continue;
        }
        let span = message.spans.iter().find(|span| span.is_primary);
        let path = span.map(|span| shown_path(root, &workspace.join(&span.file_name), wanted));
        let shown = path.as_ref().is_some_and(|path| wanted.contains(path));
        let is_lint = message
            .code
            .as_ref()
            .is_some_and(|code| !compile_error(&code.code));
        if message.level == "error" {
            if shown || is_lint {
                let file = path.as_ref().map(|path| root.join(path));
                built.refused(line, file);
                explained = true;
            } else if !message.text.starts_with("aborting due to ") {
                built.broken(line);
            }
        }
        if !seen.insert(message.rendered.clone().unwrap_or_else(|| line.to_owned())) {
            continue;
        }
        let (Some(span), Some(path)) = (span, path) else {
            continue;
        };
        let code = message
            .code
            .as_ref()
            .map_or("rustc", |code| code.code.as_str());
        if message.level == "error" && (code == "rustc" || compile_error(code)) {
            _ = fixes.broken.insert((package_id.clone(), path.clone()));
        } else if message.level == "error" {
            _ = fixes.denied.insert(package_id.clone());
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
        let rule = rule(code);
        let is_renamed = path != crate::engine::relative(root, &workspace.join(&span.file_name));
        let new = finding(rule, path, span, &message);
        if !shared.repeats(&new, is_renamed, &mut found) {
            found.push(new);
        }
    }
    if output.status.success() {
        return Ok(Checked {
            found,
            reach: built.reach(workspace),
            unchecked: None,
        });
    }
    built.failed(&stderr);
    let sources = wanted.iter().map(|path| root.join(path));
    let mut left = unchecked::crates(program, workspace, online, &built, &run, sources);
    let (whole, borrowed) = left.as_mut().map_or_default(|left| {
        let whole = std::mem::take(&mut left.whole);
        (whole, std::mem::take(&mut left.borrowed))
    });
    fixes.failure = Some(Failure {
        whole,
        borrowed,
        reason: clippy_failed(workspace, &output),
    });
    Ok(Checked {
        found,
        reach: left.as_mut().map_or_default(unchecked::Left::reach),
        unchecked: left_out(workspace, online, &output, left, explained),
    })
}

#[derive(Default)]
struct Checked {
    found: Vec<Found>,
    unchecked: Option<String>,
    reach: Reach,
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
    fn take_back(self, root: &Path, path: &str) -> std::io::Result<()> {
        crate::write::update(&root.join(path), self.after, self.before)
    }
}

type Edits = BTreeMap<String, Edit>;

#[derive(Default)]
struct Applied {
    done: Edits,
    left: BTreeMap<String, std::io::Error>,
}

pub(crate) fn fix(root: &Path, files: &[PathBuf], online: bool) -> Fixed {
    let mut all = Fixed::default();
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return all;
    };
    let mut wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut fixed = BTreeSet::new();
    let mut left = BTreeMap::new();
    'workspaces: for workspace in workspaces(&cargo, files, online).workspaces.into_keys() {
        let mut offered = Fixes::of(root, &wanted);
        if let Err(error) = clippy(&cargo, root, &workspace, online, &wanted, &mut offered) {
            all.fail(error);
            continue;
        }
        let known = offered.broken.clone();
        let mut waiting = Edits::new();
        for pass in 1..=FIX_PASSES {
            let applied = apply(root, &workspace, &wanted, &offered);
            left.extend(applied.left);
            wanted.retain(|path| !left.contains_key(path));
            let is_last = pass == FIX_PASSES || applied.done.is_empty();
            let mut edits = on_top(std::mem::take(&mut waiting), applied.done);
            offered = Fixes::default();
            while !edits.is_empty() {
                offered = Fixes::of(root, &wanted);
                if let Err(error) = clippy(&cargo, root, &workspace, online, &wanted, &mut offered)
                {
                    all.fail(error);
                    undo(root, edits, &mut left);
                    continue 'workspaces;
                }
                let new = &offered.broken - &known;
                let (later, guilty) = if new.is_empty() {
                    let can_wait = |path: &String| {
                        let edit = edits.get(path).filter(|_| !is_last);
                        edit.is_some_and(|edit| offered.denied.contains(&edit.package))
                            && !offered.is_shared(&root.join(path))
                    };
                    let unconfirmed = unconfirmed(root, &edits, &offered).into_iter();
                    unconfirmed.partition(can_wait)
                } else {
                    (Vec::new(), culprits(&edits, &new))
                };
                if guilty.is_empty() {
                    let later = later.into_iter();
                    waiting = later.filter_map(|path| edits.remove_entry(&path)).collect();
                    break;
                }
                if new.is_empty()
                    && let Some(failure) = &offered.failure
                {
                    all.fail(anyhow::Error::msg(failure.reason.clone()));
                }
                wanted.retain(|path| !guilty.contains(path));
                let bad = guilty
                    .into_iter()
                    .filter_map(|path| edits.remove_entry(&path));
                undo(root, bad, &mut left);
            }
            fixed.extend(edits.into_keys());
        }
    }
    fixed.retain(|path| !left.contains_key(path));
    all.files = fixed.len();
    for (path, error) in left {
        all.fail(crate::engine::Unsaved::new(&root.join(path), error));
    }
    all
}

fn on_top(mut edits: Edits, later: Edits) -> Edits {
    for (path, mut edit) in later {
        if let Some(earlier) = edits.remove(&path) {
            edit.before = earlier.before;
        }
        drop(edits.insert(path, edit));
    }
    edits
}

fn undo(
    root: &Path,
    edits: impl IntoIterator<Item = (String, Edit)>,
    left: &mut BTreeMap<String, std::io::Error>,
) {
    for (path, edit) in edits {
        if let Err(error) = edit.take_back(root, &path) {
            let error = std::io::Error::other(format!(
                "clippy did not confirm that the crate still compiles, and its fix could not be taken out: {error}"
            ));
            drop(left.insert(path, error));
        }
    }
}

fn unconfirmed(root: &Path, edits: &Edits, fixes: &Fixes) -> Vec<String> {
    edits
        .iter()
        .filter(|(path, edit)| {
            !fixes.is_checked(&edit.package) || fixes.is_shared(&root.join(path))
        })
        .map(|(path, _)| path.clone())
        .collect()
}

fn culprits(edits: &Edits, broken: &BTreeSet<(String, String)>) -> Vec<String> {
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
    let by_package = of(&|package, _| broken.iter().any(|(at, _)| at == package));
    if !by_package.is_empty() {
        return by_package;
    }
    of(&|_, _| true)
}

fn apply(root: &Path, workspace: &Path, wanted: &BTreeSet<String>, fixes: &Fixes) -> Applied {
    let mut by_file: BTreeMap<String, (String, Vec<rustfix::Suggestion>)> = BTreeMap::new();
    for (package, suggestion) in &fixes.suggestions {
        let is_worth_trying = fixes.is_checked(package) || fixes.denied.contains(package);
        if !is_worth_trying || fixes.broken.iter().any(|(at, _)| at == package) {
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
    let mut applied = Applied::default();
    for (path, (package, suggestions)) in by_file {
        let file = root.join(&path);
        let Some(text) = fixes.read.get(&path) else {
            continue;
        };
        let mut code = rustfix::CodeFix::new(text);
        for suggestion in suggestions.iter().rev() {
            drop(code.apply(suggestion));
        }
        let saved = code
            .finish()
            .map_err(std::io::Error::other)
            .and_then(|updated| {
                if updated != *text {
                    crate::write::update(&file, text, &updated)?;
                }
                Ok(updated)
            });
        match saved {
            Ok(updated) if updated == *text => {}
            Ok(updated) => {
                let edit = Edit {
                    package,
                    before: text.clone(),
                    after: updated,
                };
                drop(applied.done.insert(path, edit));
            }
            Err(error) => drop(applied.left.insert(path, error)),
        }
    }
    applied
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let Some(program) = program("RASP_CARGO", "cargo") else {
        return Linted::default();
    };
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let failure = |manifest: &Path, reason: String| FileFailure {
        tool: Linter::Clippy.tool(),
        path: crate::engine::relative(root, manifest),
        reason,
        stopped: false,
    };
    let mut linted = Linted::default();
    let Located {
        workspaces,
        lost,
        mut loose,
    } = workspaces(&program, files, online);
    let mut read = BTreeSet::new();
    let mut unread = BTreeSet::new();
    for (workspace, own) in workspaces {
        let checked = clippy(
            &program,
            root,
            &workspace,
            online,
            &wanted,
            &mut Fixes::default(),
        );
        let unchecked = match checked {
            Ok(checked) => {
                linted.found.extend(
                    checked.found.into_iter().filter(|item| {
                        item.rule == "cargo/lockfile" || wanted.contains(&item.path)
                    }),
                );
                match checked.reach {
                    Reach::Unknown => {}
                    Reach::Read(crates) => {
                        read.extend(own.linted(&program, &workspace, online, crates));
                        unread.extend(own.files);
                    }
                    Reach::Part {
                        read: files,
                        unread: left,
                    } => {
                        unread.extend(left.intersection(&own.files).cloned());
                        read.extend(files);
                    }
                }
                checked.unchecked
            }
            Err(error) => Some(format!("{error:#}")),
        };
        linted
            .failed
            .extend(unchecked.map(|reason| failure(&workspace.join("Cargo.toml"), reason)));
    }
    linted.failed.extend(
        lost.into_iter()
            .map(|(manifest, error)| failure(&manifest, format!("{error:#}"))),
    );
    for left in [&mut loose, &mut unread] {
        left.retain(|file| !read.contains(&unchecked::real(file)));
    }
    linted
        .notes
        .extend(unlinted(root, files, &loose, "outside every crate"));
    linted.notes.extend(unlinted(
        root,
        files,
        &unread,
        "in no target that cargo could build here",
    ));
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
