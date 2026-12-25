use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use rayon::prelude::*;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Fixed, Found, Linter};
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

#[derive(Default)]
struct Workspaces {
    roots: BTreeSet<PathBuf>,
    broken: BTreeMap<PathBuf, (PathBuf, String)>,
}

fn blamed(stderr: &str, manifest: &Path) -> PathBuf {
    let existing = |path: &str| {
        std::path::absolute(path)
            .ok()
            .map(|path| super::without_parents(&path))
            .filter(|path| path.ends_with("Cargo.toml") && path.is_file())
    };
    let own = real(manifest);
    stderr
        .lines()
        .filter_map(|line| line.trim().strip_prefix("--> ")?.rsplitn(3, ':').nth(2))
        .find_map(existing)
        .or_else(|| {
            stderr
                .lines()
                .flat_map(|line| line.split('`').skip(1).step_by(2))
                .filter_map(existing)
                .find(|path| real(path) != own)
        })
        .unwrap_or_else(|| manifest.to_path_buf())
}

fn located(manifest: &Path) -> Option<Output> {
    plain(&program("RASP_CARGO", "cargo")?)
        .args(["locate-project", "--workspace", "--message-format=plain"])
        .arg("--manifest-path")
        .arg(dunce::simplified(manifest))
        .output()
        .ok()
}

fn workspaces(files: &[PathBuf]) -> Workspaces {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    let manifests: Vec<PathBuf> = manifests.into_iter().collect();
    let (first, rest) = manifests.split_at(manifests.len().min(1));
    let mut outputs: Vec<Option<Output>> = first.iter().map(|path| located(path)).collect();
    outputs.par_extend(rest.par_iter().map(|path| located(path)));
    let mut workspaces = Workspaces::default();
    for (output, manifest) in outputs.into_iter().zip(manifests) {
        let output = output.filter(|output| output.status.success());
        let Some(output) = output.or_else(|| located(&manifest)) else {
            continue;
        };
        if !output.status.success() {
            let blamed = blamed(&String::from_utf8_lossy(&output.stderr), &manifest);
            _ = workspaces
                .broken
                .entry(real(&blamed))
                .or_insert_with(|| (blamed, super::reason(&output)));
            continue;
        }
        let root = String::from_utf8_lossy(&output.stdout);
        if let Some(root) = Path::new(root.trim()).parent() {
            _ = workspaces.roots.insert(root.to_path_buf());
        }
    }
    workspaces
}

#[derive(Deserialize)]
struct Event {
    reason: String,
    #[serde(default)]
    package_id: String,
    manifest_path: Option<PathBuf>,
    target: Option<Target>,
    profile: Option<Profile>,
    #[serde(default)]
    filenames: Vec<PathBuf>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
    src_path: PathBuf,
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Target {
    fn is_needed_by(&self, same_package: bool) -> bool {
        self.kind.iter().all(|kind| match kind.as_str() {
            "test" | "example" | "bench" => false,
            "bin" => same_package,
            _ => true,
        })
    }
}

#[derive(Deserialize)]
struct Profile {
    test: bool,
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
    unfinished: Option<String>,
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

fn plain(cargo: &Path) -> Command {
    let mut command = Command::new(cargo);
    _ = command
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "never")
        .env("CARGO_TERM_VERBOSE", "false");
    command
}

#[derive(Deserialize)]
struct Metadata {
    target_directory: PathBuf,
}

fn private_target(cargo: &Path, root: &Path, workspace: &Path) -> Option<PathBuf> {
    if std::env::var_os("CARGO_TARGET_DIR").is_some() || workspace.join("target").exists() {
        return None;
    }
    let output = plain(cargo)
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

fn run_clippy(cargo: &Path, root: &Path, workspace: &Path, online: bool) -> Result<Option<Output>> {
    let lock = workspace.join("Cargo.lock");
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
        .current_dir(workspace);
    if locked {
        _ = command.arg("--locked");
    }
    if !online {
        _ = command.arg("--offline");
    }
    if let Some(target) = private_target(cargo, root, workspace) {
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
        return Ok(None);
    }
    Ok(Some(output))
}

fn clippy(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    online: bool,
    fixes: &mut Fixes,
) -> Result<Clippy> {
    let Some(output) = run_clippy(cargo, root, workspace, online)? else {
        return Ok(Clippy {
            found: vec![stale_lockfile(root, &workspace.join("Cargo.lock"))],
            broken: None,
            errors: Vec::new(),
            built: None,
            killed: None,
        });
    };
    let mut found = Vec::new();
    let mut unplaced = None;
    let mut seen = BTreeSet::new();
    let mut built = Built::default();
    let mut errors = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(Event {
            reason,
            package_id,
            manifest_path,
            target,
            profile,
            filenames,
            message,
        }) = serde_json::from_str::<Event>(line)
        else {
            continue;
        };
        if !output.status.success()
            && reason == "compiler-artifact"
            && let (Some(target), Some(profile)) = (&target, profile)
        {
            built.add(workspace, target, &profile, &filenames);
        }
        let Some(message) = message else {
            continue;
        };
        if reason != "compiler-message" || !matches!(message.level.as_str(), "error" | "warning") {
            continue;
        }
        let span = message.spans.iter().find(|span| span.is_primary);
        let code = message
            .code
            .as_ref()
            .map_or("rustc", |code| code.code.as_str());
        let compile = code == "rustc" || compile_error(code);
        if message.level == "error"
            && let (Some(span), Some(manifest), Some(target)) = (span, &manifest_path, &target)
        {
            errors.push(BuildError {
                package: real(manifest),
                target: real(&target.src_path),
                stops_package: target.is_needed_by(true),
                stops_others: target.is_needed_by(false),
                compile,
                path: placed(root, workspace, &span.file_name),
                line: span.line_start,
                message: message.text.clone(),
            });
        }
        if !seen.insert(message.rendered.clone().unwrap_or_else(|| line.to_owned())) {
            continue;
        }
        let Some(span) = span else {
            if message.level == "error" && !message.text.starts_with("aborting due to") {
                _ = unplaced.get_or_insert(message.text);
            }
            continue;
        };
        let path = placed(root, workspace, &span.file_name);
        if message.level == "error" && compile {
            _ = fixes.broken.insert((package_id.clone(), path.clone()));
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
        let rule = code
            .strip_prefix("clippy::")
            .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"));
        found.push(Found {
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
        });
    }
    let (broken, killed) = failure(&output, unplaced, &found);
    fixes.unfinished = broken
        .as_ref()
        .or(killed.as_ref())
        .map(|reason| format!("cargo clippy failed in {}: {reason}", workspace.display()));
    errors.sort_by(|one, other| (&one.path, one.line).cmp(&(&other.path, other.line)));
    Ok(Clippy {
        found,
        broken,
        errors,
        built: (!output.status.success()).then_some(built),
        killed,
    })
}

fn failure(
    output: &Output,
    unplaced: Option<String>,
    found: &[Found],
) -> (Option<String>, Option<String>) {
    if output.status.success() {
        return (None, None);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let killed = killed_targets(&stderr);
    let broken = unplaced.or_else(|| cargo_error(&stderr)).or_else(|| {
        let explained =
            killed.is_some() || found.iter().any(|item| item.severity == Severity::Error);
        (!explained).then(|| super::reason(output))
    });
    (broken, killed)
}

struct Clippy {
    found: Vec<Found>,
    broken: Option<String>,
    errors: Vec<BuildError>,
    built: Option<Built>,
    killed: Option<String>,
}

struct BuildError {
    package: PathBuf,
    target: PathBuf,
    stops_package: bool,
    stops_others: bool,
    compile: bool,
    path: String,
    line: usize,
    message: String,
}

fn real(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[derive(Default)]
struct Built {
    targets: BTreeSet<PathBuf>,
    sources: BTreeSet<PathBuf>,
    untested_sources: BTreeSet<PathBuf>,
}

impl Built {
    fn add(&mut self, workspace: &Path, target: &Target, profile: &Profile, files: &[PathBuf]) {
        let sources = if profile.test || !target.test {
            _ = self.targets.insert(real(&target.src_path));
            &mut self.sources
        } else {
            &mut self.untested_sources
        };
        for file in files {
            let list = sources_of(file).and_then(|list| std::fs::read_to_string(list).ok());
            sources.extend(
                list.iter()
                    .flat_map(|list| list.lines())
                    .filter_map(|line| line.strip_suffix(':'))
                    .map(|path| real(&workspace.join(path.replace("\\ ", " ")))),
            );
        }
    }

    fn checked(&self, file: &Path) -> bool {
        self.sources.contains(file)
            || (self.untested_sources.contains(file) && !mentions(file, "test"))
    }
}

fn mentions(file: &Path, word: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || c == '_';
    crate::engine::read_text(file).is_ok_and(|text| {
        text.match_indices(word).any(|(at, _)| {
            let (before, rest) = text.split_at(at);
            let after = rest.strip_prefix(word).unwrap_or_default();
            !before.ends_with(inside) && !after.starts_with(inside)
        })
    })
}

fn sources_of(artifact: &Path) -> Option<PathBuf> {
    let name = artifact.file_stem()?.to_str()?;
    let name = name.strip_prefix("lib").unwrap_or(name);
    Some(artifact.with_file_name(format!("{name}.d")))
}

#[derive(Deserialize)]
struct Members {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    dependencies: Vec<Dependency>,
    features: BTreeMap<String, Vec<String>>,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Dependency {
    path: Option<PathBuf>,
}

impl Package {
    fn needs(&self) -> impl Iterator<Item = PathBuf> {
        self.dependencies
            .iter()
            .filter_map(|dependency| Some(real(&dependency.path.as_ref()?.join("Cargo.toml"))))
    }

    fn builds(&self, target: &Target) -> bool {
        if target.kind == ["test"] && !target.test {
            return false;
        }
        let mut on = BTreeSet::new();
        let mut open = vec!["default"];
        while let Some(feature) = open.pop() {
            if on.insert(feature) {
                open.extend(
                    self.features
                        .get(feature)
                        .into_iter()
                        .flatten()
                        .map(String::as_str),
                );
            }
        }
        target
            .required_features
            .iter()
            .all(|feature| on.contains(feature.as_str()))
    }

    fn targets_of(&self, file: &Path) -> Vec<&Target> {
        let own: Vec<&Target> = self
            .targets
            .iter()
            .filter(|target| real(&target.src_path) == file)
            .collect();
        if !own.is_empty() {
            return own;
        }
        self.targets
            .iter()
            .filter(|target| {
                let source = real(&target.src_path);
                source
                    .parent()
                    .and_then(|dir| file.strip_prefix(dir).ok()?.iter().next())
                    .and_then(|first| Path::new(first).file_stem()?.to_str())
                    .is_some_and(|name| mentions(&source, name))
            })
            .collect()
    }
}

fn members(cargo: &Path, workspace: &Path) -> BTreeMap<PathBuf, Package> {
    plain(cargo)
        .args(["metadata", "--no-deps", "--offline", "--format-version=1"])
        .current_dir(workspace)
        .output()
        .ok()
        .and_then(|output| serde_json::from_slice::<Members>(&output.stdout).ok())
        .into_iter()
        .flat_map(|members| members.packages)
        .map(|package| (real(&package.manifest_path), package))
        .collect()
}

fn cause<'run>(
    package: &Path,
    members: &BTreeMap<PathBuf, Package>,
    errors: &'run [BuildError],
) -> Option<&'run BuildError> {
    let mut seen = BTreeSet::from([package.to_path_buf()]);
    let mut open = vec![package.to_path_buf()];
    while let Some(next) = open.pop() {
        if let Some(error) = errors.iter().find(|error| {
            error.package == next
                && (error.stops_others || (error.stops_package && next == package))
        }) {
            return Some(error);
        }
        let needs = members.get(&next).into_iter().flat_map(Package::needs);
        open.extend(needs.filter(|need| seen.insert(need.clone())));
    }
    let others = |error: &&BuildError| !members.contains_key(&error.package);
    errors.iter().find(others).or_else(|| errors.first())
}

fn unchecked_files(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    wanted: &BTreeSet<String>,
    run: &Clippy,
) -> Vec<FileFailure> {
    let Some(built) = run.built.as_ref().filter(|_| run.broken.is_none()) else {
        return Vec::new();
    };
    let members = members(cargo, workspace);
    let mut stopped: BTreeMap<(&str, usize), (&BuildError, BTreeSet<PathBuf>)> = BTreeMap::new();
    for path in wanted {
        let file = real(&root.join(path));
        if built.checked(&file) {
            continue;
        }
        let Some(manifest) = manifest(&root.join(path)) else {
            continue;
        };
        let package = real(&manifest);
        let Some(member) = members.get(&package) else {
            continue;
        };
        let title = format!("`{}` (", member.name);
        let was_killed = run.killed.iter().any(|names| names.contains(&title));
        let error = member.targets_of(&file).into_iter().find_map(|target| {
            let source = real(&target.src_path);
            let mut own = run
                .errors
                .iter()
                .filter(|error| error.target == source)
                .peekable();
            let waits = own.peek().is_none()
                && !was_killed
                && member.builds(target)
                && !built.targets.contains(&source);
            own.find(|error| error.compile).or_else(|| {
                waits
                    .then(|| cause(&package, &members, &run.errors))
                    .flatten()
            })
        });
        let Some(error) = error else {
            continue;
        };
        let shown = run
            .errors
            .iter()
            .any(|other| other.target == error.target && wanted.contains(&other.path));
        if error.package != package || !shown {
            let (_, manifests) = stopped
                .entry((&error.path, error.line))
                .or_insert_with(|| (error, BTreeSet::new()));
            _ = manifests.insert(manifest);
        }
    }
    stopped
        .into_values()
        .filter_map(|(error, manifests)| {
            let others = match manifests.len() {
                1 => String::new(),
                count => format!(", which also stopped {} more", count - 1),
            };
            Some(FileFailure {
                tool: Linter::Clippy.tool(),
                path: crate::engine::relative(root, manifests.first()?),
                reason: format!(
                    "{}, line {}: {}{others}",
                    error.path, error.line, error.message
                ),
                stopped: false,
            })
        })
        .collect()
}

fn placed(root: &Path, workspace: &Path, name: &str) -> String {
    crate::engine::relative(root, &super::without_parents(&workspace.join(name)))
}

fn cargo_error(stderr: &str) -> Option<String> {
    let lines: Vec<&str> = stderr.lines().collect();
    let compiled = lines
        .iter()
        .any(|line| line.starts_with("error: could not compile"));
    let mut errors = lines.iter().enumerate().filter_map(|(at, line)| {
        let text = line.strip_prefix("error: ")?;
        let is_repeated = text.starts_with("could not compile")
            || compiled && text.starts_with("process didn't exit successfully");
        (!is_repeated).then_some((text, at))
    });
    let is_build_script = |(text, _): &(&str, usize)| text.starts_with(BUILD_SCRIPT);
    let first = errors.next()?;
    let (_, at) = if is_build_script(&first) {
        errors.filter(is_build_script).fold(first, Ord::min)
    } else {
        first
    };
    Some(super::message::message(&lines.get(at..)?.join("\n")))
}

fn killed_targets(stderr: &str) -> Option<String> {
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
            _ = killed.insert(name);
        }
    }
    let names = killed.into_iter().collect::<Vec<_>>().join(", ");
    (!names.is_empty()).then(|| format!("error: could not compile {names}"))
}

pub(crate) fn available() -> bool {
    program("RASP_CARGO", "cargo").is_some()
}

const FIX_PASSES: usize = 4;
const BUILD_SCRIPT: &str = "failed to run custom build command for";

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
    'workspaces: for workspace in workspaces(files).roots {
        let mut offered = Fixes::of(root, &wanted);
        if let Err(error) = clippy(&cargo, root, &workspace, online, &mut offered) {
            all.fail(error);
            continue;
        }
        let known = offered.broken.clone();
        let was_finished = offered.unfinished.is_none();
        for _ in 0..FIX_PASSES {
            let applied = apply(root, &workspace, &wanted, offered);
            left.extend(applied.left);
            wanted.retain(|path| !left.contains_key(path));
            let mut edits = applied.done;
            offered = Fixes::default();
            while !edits.is_empty() {
                offered = Fixes::of(root, &wanted);
                let ran = clippy(&cargo, root, &workspace, online, &mut offered);
                let new = &offered.broken - &known;
                let unfinished = offered
                    .unfinished
                    .take()
                    .filter(|_| was_finished && new.is_empty());
                if let Some(error) = ran.err().or_else(|| unfinished.map(anyhow::Error::msg)) {
                    all.fail(error);
                    undo(root, edits, &mut left);
                    continue 'workspaces;
                }
                if new.is_empty() {
                    break;
                }
                let guilty = culprits(&edits, &new);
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

fn apply(root: &Path, workspace: &Path, wanted: &BTreeSet<String>, fixes: Fixes) -> Applied {
    let mut by_file: BTreeMap<String, (String, Vec<rustfix::Suggestion>)> = BTreeMap::new();
    for (package, suggestion) in fixes.suggestions {
        if fixes.broken.iter().any(|(at, _)| *at == package) {
            continue;
        }
        let paths: BTreeSet<String> = suggestion
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .map(|replacement| placed(root, workspace, &replacement.snippet.file_name))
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

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Result<Linted> {
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return Ok(Linted::default());
    };
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut linted = Linted::default();
    let mut places = BTreeSet::new();
    let Workspaces { roots, broken } = workspaces(files);
    linted
        .failed
        .extend(broken.into_values().map(|(manifest, reason)| FileFailure {
            tool: Linter::Clippy.tool(),
            path: crate::engine::relative(root, &manifest),
            reason,
            stopped: false,
        }));
    for workspace in roots {
        let run = clippy(&cargo, root, &workspace, online, &mut Fixes::default())?;
        linted
            .failed
            .extend(unchecked_files(&cargo, root, &workspace, &wanted, &run));
        linted.found.extend(run.found.into_iter().filter(|item| {
            (item.rule == "cargo/lockfile" || wanted.contains(&item.path))
                && places.insert((
                    item.path.clone(),
                    (item.line, item.column),
                    item.rule.clone(),
                    item.message.clone(),
                ))
        }));
        let failed = run.broken.into_iter().chain(run.killed);
        linted.failed.extend(failed.map(|reason| FileFailure {
            tool: Linter::Clippy.tool(),
            path: crate::engine::relative(root, &workspace.join("Cargo.toml")),
            reason,
            stopped: false,
        }));
    }
    Ok(linted)
}

#[cfg(test)]
mod tests {
    use super::{cargo_error, killed_targets, lockfile_refused, relative_inside};

    #[test]
    fn the_reason_does_not_depend_on_which_build_script_failed_first() {
        let failed = |name: &str| {
            format!("error: failed to run custom build command for `{name} v0.1.0 (/w/{name})`\n")
        };
        let other = "error: could not compile `z` (lib) due to 1 previous error\n";
        let wanted = cargo_error(&failed("x"));
        assert!(wanted.is_some());
        for order in [["x", "y"], ["y", "x"]] {
            let said = format!("{other}{}", order.map(failed).concat());
            let first = cargo_error(&said).and_then(|text| text.lines().next().map(str::to_owned));
            assert_eq!(first, wanted, "{said}");
        }
        assert_eq!(cargo_error(other), None);
    }

    #[test]
    fn a_compiler_was_killed_when_cargo_counts_no_error_or_names_a_cause() {
        let said = "error: could not compile `a` (lib) due to 2 previous errors; 1 warning emitted\nwarning: build failed, waiting for other jobs to finish...\nerror: could not compile `b` (lib test); 1 warning emitted\nerror: could not compile `c` (test \"t\") due to 1 previous error\n\nCaused by:\n  process didn't exit successfully: `rustc` (signal: 9, SIGKILL: kill)\nerror: could not compile `d` (lib)\n";
        assert_eq!(
            killed_targets(said).unwrap(),
            "error: could not compile `b` (lib test), `c` (test \"t\"), `d` (lib)"
        );
        assert_eq!(
            killed_targets("error: could not compile `a` (lib) due to 1 previous error\n"),
            None
        );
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
    fn the_line_of_a_compiler_wrapper_is_not_an_error_of_cargo() {
        let wrapper =
            "error: process didn't exit successfully: `rustc --crate-name a` (exit status: 1)";
        let compile = "error: could not compile `a` (lib) due to 1 previous error";
        let build = "error: failed to run custom build command for `b v0.1.0`";
        assert_eq!(cargo_error(&format!("{wrapper}\n{compile}\n")), None);
        assert_eq!(
            cargo_error(&format!("{wrapper}\n{compile}\n{build}\n")).as_deref(),
            Some(build)
        );
        assert_eq!(cargo_error(wrapper).as_deref(), Some(wrapper));
        for crash in ["signal: 9, SIGKILL: kill", "exit status: 101"] {
            let text = format!(
                "{wrapper}\n{compile}\nerror: process didn't exit successfully: `rustc` ({crash})\nerror: could not compile `b` (lib)\n"
            );
            assert_eq!(cargo_error(&text), None);
            assert_eq!(
                killed_targets(&text).as_deref(),
                Some("error: could not compile `b` (lib)")
            );
        }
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
