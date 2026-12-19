use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{Context as _, Result, bail};
use etcetera::BaseStrategy as _;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use super::Found;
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

pub(crate) fn can_format() -> bool {
    program("RASP_RUSTFMT", "rustfmt").is_some()
}

fn manifest(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
}

fn edition(path: &Path) -> Option<String> {
    let mut inherited = false;
    for manifest in path
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .filter(|manifest| manifest.is_file())
    {
        let text = std::fs::read_to_string(&manifest).ok()?;
        let value: toml::Table = toml::from_str(&text).ok()?;
        let table = if inherited {
            value.get("workspace").and_then(|w| w.get("package"))
        } else {
            value.get("package")
        };
        match table.and_then(|t| t.get("edition")) {
            Some(toml::Value::String(edition)) => return Some(edition.clone()),
            Some(toml::Value::Table(_)) => inherited = true,
            _ if inherited => {}
            _ => return None,
        }
    }
    None
}

fn piped(mut command: Command, stdin: &str) -> Result<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdin.take().context("rustfmt has no stdin")?;
    let text = stdin.to_owned();
    let writer = std::thread::spawn(move || pipe.write_all(text.as_bytes()));
    let output = child.wait_with_output()?;
    drop(writer.join());
    Ok(output)
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let rustfmt = program("RASP_RUSTFMT", "rustfmt")
        .context("rustfmt is not installed; run `rustup component add rustfmt`")?;
    let mut command = Command::new(&rustfmt);
    _ = command
        .arg("--emit=stdout")
        .arg("--quiet")
        .current_dir(path.parent().unwrap_or_else(|| Path::new(".")));
    if let Some(edition) = edition(path) {
        _ = command.arg(format!("--edition={edition}"));
    }
    let output =
        piped(command, text).with_context(|| format!("cannot run {}", rustfmt.display()))?;
    if !output.status.success() {
        bail!(
            "{}",
            String::from_utf8_lossy(&output.stderr)
                .trim()
                .replace("<stdin>", &path.display().to_string())
        );
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn workspaces(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter_map(|file| manifest(file))
        .filter_map(|manifest| {
            let output = Command::new(program("RASP_CARGO", "cargo")?)
                .args(["locate-project", "--workspace", "--message-format=plain"])
                .arg("--manifest-path")
                .arg(&manifest)
                .output()
                .ok()?;
            let path = String::from_utf8(output.stdout).ok()?;
            Some(PathBuf::from(path.trim()).parent()?.to_path_buf())
        })
        .collect()
}

#[derive(Deserialize)]
struct Event {
    reason: String,
    message: Option<Message>,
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

fn private_target(cargo: &Path, root: &Path, workspace: &Path) -> Option<PathBuf> {
    if std::env::var_os("CARGO_TARGET_DIR").is_some() || workspace.join("target").exists() {
        return None;
    }
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let target = serde_json::from_slice::<Metadata>(&output.stdout)
        .ok()?
        .target_directory;
    let mut marked = target.clone().into_os_string();
    marked.push("/");
    if !target.starts_with(root) || target.exists() || ignored(root, Path::new(&marked)) {
        return None;
    }
    let digest = Sha256::digest(workspace.to_string_lossy().as_bytes());
    let key = crate::output::hex(digest.get(..8)?);
    let base = etcetera::choose_base_strategy().ok()?;
    Some(base.cache_dir().join("rasp").join("cargo-target").join(key))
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

fn clippy(cargo: &Path, root: &Path, workspace: &Path, fix: bool) -> Result<Vec<Found>> {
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
    if let Some(target) = private_target(cargo, root, workspace) {
        _ = command.arg("--target-dir").arg(target);
    }
    if fix {
        _ = command.args(["--fix", "--allow-dirty", "--allow-staged", "--allow-no-vcs"]);
    }
    let output = command
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
    if !had_lock && lock.is_file() && !ignored(root, &lock) {
        drop(std::fs::remove_file(&lock));
    }
    if locked
        && !output.status.success()
        && String::from_utf8_lossy(&output.stderr).contains("because --locked was passed")
    {
        return Ok(vec![stale_lockfile(root, &lock)]);
    }
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(Event {
            reason,
            message: Some(message),
        }) = serde_json::from_str::<Event>(line)
        else {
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
        let code = message
            .code
            .as_ref()
            .map_or("rustc", |code| code.code.as_str());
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
            path: crate::engine::relative(root, &workspace.join(&span.file_name)),
            line: span.line_start,
            column: span.column_start,
            end_line: span.line_end,
            end_column: span.column_end,
            message: message.text.clone(),
            fixes: Vec::new(),
        });
    }
    if !output.status.success() && found.is_empty() {
        bail!(
            "cargo clippy failed in {}: {}",
            workspace.display(),
            super::reason(&output)
        );
    }
    Ok(found)
}

pub(crate) fn available() -> bool {
    program("RASP_CARGO", "cargo").is_some()
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<usize> {
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return Ok(0);
    };
    let before: Vec<_> = files.iter().map(|f| std::fs::read(f).ok()).collect();
    for workspace in workspaces(files) {
        drop(clippy(&cargo, root, &workspace, true)?);
    }
    Ok(files
        .iter()
        .zip(before)
        .filter(|(file, old)| std::fs::read(file).ok() != *old)
        .count())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Vec<Found>> {
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return Ok(Vec::new());
    };
    let wanted: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let mut found = Vec::new();
    for workspace in workspaces(files) {
        found.extend(
            clippy(&cargo, root, &workspace, false)?
                .into_iter()
                .filter(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path)),
        );
    }
    Ok(found)
}
