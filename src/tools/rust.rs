use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result, bail};
use rayon::prelude::*;
use serde::Deserialize;

use super::Found;
use super::batch::{self, Batch};
use super::tool_key::Key;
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
    let mut inherited = false;
    for manifest in path
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .filter(|manifest| manifest.is_file())
    {
        let text = crate::engine::read_text(&manifest).ok()?;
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

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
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

const BATCH: usize = 32;

const CONFIGS: [&str; 2] = ["rustfmt.toml", ".rustfmt.toml"];

fn ignores_paths(config: &Path) -> bool {
    std::fs::read_to_string(config).map_or(true, |text| {
        toml::from_str::<toml::Table>(&text).map_or(true, |table| table.contains_key("ignore"))
    })
}

fn as_rustc_reads(text: &str) -> Cow<'_, str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

type Group = (PathBuf, Option<PathBuf>, Option<String>);

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    let texts: Vec<_> = files.iter().map(|(_, text)| as_rustc_reads(text)).collect();
    let files: Vec<(&Path, &str)> = files
        .iter()
        .zip(&texts)
        .map(|((path, _), text)| (*path, &**text))
        .collect();
    let files = files.as_slice();
    let Some((mirror, configs)) = batch::mirror(files, &CONFIGS) else {
        return batch::alone(files, format);
    };
    let ignoring: BTreeSet<&Path> = configs
        .iter()
        .filter(|config| ignores_paths(config))
        .filter_map(|config| config.parent())
        .collect();
    let mut groups: BTreeMap<Group, Vec<usize>> = BTreeMap::new();
    let mut single = Vec::new();
    for (index, (path, _)) in files.iter().enumerate() {
        let dir = file_dir(path);
        match resolve(&dir) {
            Ok(rustfmt) if !dir.ancestors().any(|dir| ignoring.contains(dir)) => groups
                .entry((rustfmt, scope(&dir), edition(path)))
                .or_default()
                .push(index),
            _ => single.push(index),
        }
    }
    let mut results: Vec<_> = single
        .par_iter()
        .filter_map(|index| {
            let (path, text) = files.get(*index)?;
            Some((*index, format(path, text)))
        })
        .collect();
    for ((rustfmt, scope, edition), indices) in &groups {
        let cwd = scope.clone().or_else(|| {
            let (path, _) = files.get(*indices.first()?)?;
            Some(file_dir(path))
        });
        let batch = Batch {
            mirror: &mirror,
            files,
            in_place: &|targets| {
                let mut command = Command::new(rustfmt);
                _ = command
                    .args(["--emit=files", "--quiet", "--config"])
                    .arg("skip_children=true,format_generated_files=true")
                    .args(edition.iter().map(|edition| format!("--edition={edition}")))
                    .args(targets)
                    .env("RUSTUP_AUTO_INSTALL", "0");
                if let Some(cwd) = &cwd {
                    _ = command.current_dir(cwd);
                }
                let limits = crate::child::Limits::per_file(1);
                Ok(crate::child::output(&mut command, None, limits)?
                    .status
                    .success())
            },
            alone: &format,
        };
        let chunks: Vec<_> = indices
            .par_chunks(BATCH)
            .map(|chunk| batch.format(chunk))
            .collect();
        results.extend(chunks.into_iter().flatten());
    }
    batch::in_order(files.len(), results)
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

fn clippy(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    fix: bool,
    online: bool,
) -> Result<Vec<Found>> {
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
        && lockfile_refused(&String::from_utf8_lossy(&output.stderr))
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

pub(crate) fn fix(root: &Path, files: &[PathBuf], online: bool) -> Result<usize> {
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return Ok(0);
    };
    let before: Vec<_> = files.iter().map(|f| std::fs::read(f).ok()).collect();
    for workspace in workspaces(files) {
        drop(clippy(&cargo, root, &workspace, true, online)?);
    }
    Ok(files
        .iter()
        .zip(before)
        .filter(|(file, old)| std::fs::read(file).ok() != *old)
        .count())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Result<Vec<Found>> {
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
            clippy(&cargo, root, &workspace, false, online)?
                .into_iter()
                .filter(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path)),
        );
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{can_format, format, format_all, lockfile_refused, relative_inside};

    #[test]
    fn a_batch_prints_what_each_file_prints_alone() {
        if !can_format() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (name, text) in [
            (
                "Cargo.toml",
                "[package]\nname = \"a\"\nedition = \"2024\"\n",
            ),
            (
                "old/Cargo.toml",
                "[package]\nname = \"b\"\nedition = \"2015\"\n",
            ),
            ("wide/rustfmt.toml", "tab_spaces = 8\n"),
            ("skips/.rustfmt.toml", "ignore = [\"a.rs\"]\n"),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let good = "use b::{c,a};\nfn  f( ){\nlet x=1 ;\n}";
        let sources = [
            ("a.rs", good),
            ("broken.rs", "fn {{{ let\n"),
            ("lib.rs", "mod a;\nmod missing;\nfn  g( ){}\n"),
            ("old/async.rs", "fn async( ) { }\n"),
            ("new_async.rs", "fn async( ) { }\n"),
            ("wide/b c.rs", good),
            ("skips/a.rs", good),
            ("generated.rs", "// @generated\nfn  h( ){}\n"),
            ("empty.rs", ""),
            ("crlf.rs", "fn  a( ){}\r\nfn b( ) {}\r\n"),
            ("kept.rs", "#![rustfmt::skip]\nfn  k( ){}\n"),
            ("bom.rs", "\u{feff}fn  m( ){}\n"),
            ("formatted_crlf.rs", "fn a() {}\r\n"),
            ("formatted_bom.rs", "\u{feff}fn m() {}\n"),
        ];
        let paths: Vec<_> = sources.iter().map(|(name, _)| root.join(name)).collect();
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(sources)
            .map(|(path, (_, text))| (path.as_path(), text))
            .collect();
        let batched = format_all(&files);
        let failed: Vec<&str> = sources
            .iter()
            .zip(&batched)
            .filter(|(_, result)| result.is_err())
            .map(|((name, _), _)| *name)
            .collect();
        assert_eq!(failed, ["broken.rs", "new_async.rs"]);
        for ((path, text), batched) in files.iter().zip(batched) {
            let alone = format(path, text).map_err(|error| error.to_string());
            assert_eq!(
                batched.map_err(|error| error.to_string()),
                alone,
                "{path:?}"
            );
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
