use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use rasp_rustfmt::{Channel, Config};
use serde::Deserialize;

use super::lint_cache::Linted;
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

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> Vec<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .collect()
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

fn note_nightly_options(names: &[&str]) {
    let Some((last, rest)) = names.split_last() else {
        return;
    };
    let names = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!(
            "only nightly rustfmt reads {names} from rustfmt.toml, so Rust files were formatted without; name a nightly toolchain in rust-toolchain.toml or set RUSTUP_TOOLCHAIN=nightly to use nightly options"
        ));
}

fn toolchain(dir: &Path) -> Channel {
    let chosen = std::env::var("RUSTUP_TOOLCHAIN").ok();
    let channel = chosen.or_else(|| {
        dir.ancestors().find_map(|dir| {
            ["rust-toolchain", "rust-toolchain.toml"]
                .iter()
                .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())
        })
    });
    let is_nightly = channel.is_some_and(|text| {
        toml::from_str::<toml::Table>(&text).map_or_else(
            |_| text.trim().starts_with("nightly"),
            |table| {
                table
                    .get("toolchain")
                    .and_then(|toolchain| toolchain.get("channel")?.as_str())
                    .is_some_and(|channel| channel.starts_with("nightly"))
            },
        )
    });
    if is_nightly {
        Channel::Nightly
    } else {
        Channel::Stable
    }
}

fn skipped(config: &Config, source: Option<&Path>, path: &Path) -> Result<bool> {
    let Some(source) = source.filter(|_| !config.ignored().is_empty()) else {
        return Ok(false);
    };
    let resolve = |path: &Path| dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut rules = GitignoreBuilder::new(resolve(source.parent().unwrap_or(source)));
    for rule in config.ignored() {
        _ = rules.add_line(None, &rule.to_string_lossy())?;
    }
    let path = resolve(path);
    let rules = rules.build()?;
    Ok(path.starts_with(rules.path())
        && rules.matched_path_or_any_parents(&path, false).is_ignore())
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let path = std::path::absolute(path)?;
    let dir = path
        .ancestors()
        .skip(1)
        .find(|dir| dir.is_dir())
        .unwrap_or(&path);
    let (config, source) =
        Config::load(dir, edition(&path).as_deref(), toolchain(dir)).map_err(anyhow::Error::msg)?;
    if skipped(&config, source.as_deref(), &path)? {
        return Ok(text.to_owned());
    }
    note_nightly_options(config.left_out());
    rasp_rustfmt::format(text, &config).map_err(anyhow::Error::msg)
}

#[derive(Deserialize)]
struct Metadata {
    workspace_root: PathBuf,
    target_directory: PathBuf,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    manifest_path: PathBuf,
}

fn metadata(cargo: &Path, manifest: &Path) -> Result<Metadata> {
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(manifest)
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

type Targets = BTreeMap<PathBuf, PathBuf>;
type Broken = Vec<(PathBuf, anyhow::Error)>;

fn workspaces(cargo: &Path, files: &[PathBuf]) -> (Targets, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    let mut known = BTreeSet::new();
    let mut targets = BTreeMap::new();
    let mut broken = Vec::new();
    for manifest in manifests {
        if known.contains(&canonical(&manifest)) {
            continue;
        }
        match metadata(cargo, &manifest) {
            Ok(found) => {
                known.extend(found.packages.iter().map(|p| canonical(&p.manifest_path)));
                _ = known.insert(canonical(&found.workspace_root.join("Cargo.toml")));
                targets.extend([(found.workspace_root, found.target_directory)]);
            }
            Err(error) => broken.push((manifest, error)),
        }
    }
    (targets, broken)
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

fn clippy(
    cargo: &Path,
    root: &Path,
    (workspace, target): (&Path, &Path),
    online: bool,
    found: &mut Vec<Found>,
    fixes: &mut Fixes,
) -> Result<()> {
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
        return Ok(());
    }
    let mut explained = false;
    let mut seen = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(Event {
            reason,
            package_id,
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
        let path = crate::engine::relative(root, &workspace.join(&span.file_name));
        let code = message
            .code
            .as_ref()
            .map_or("rustc", |code| code.code.as_str());
        if message.level == "error" && (code == "rustc" || compile_error(code)) {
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
        explained |= message.level == "error";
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
    if !output.status.success() && !explained {
        bail!("cargo clippy failed: {}", super::reason(&output));
    }
    Ok(())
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
    for (workspace, target) in workspaces(&cargo, files).0 {
        let paths = (workspace.as_path(), target.as_path());
        let mut offered = Fixes::default();
        if clippy(&cargo, root, paths, online, &mut Vec::new(), &mut offered).is_err() {
            continue;
        }
        let known = offered.broken.clone();
        for _ in 0..FIX_PASSES {
            let mut edits = apply(root, &workspace, &wanted, offered)?;
            offered = Fixes::default();
            while !edits.is_empty() {
                offered = Fixes::default();
                clippy(&cargo, root, paths, online, &mut Vec::new(), &mut offered)?;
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
    for (workspace, target) in workspaces {
        let paths = (workspace.as_path(), target.as_path());
        if let Err(error) = clippy(
            &cargo,
            root,
            paths,
            online,
            &mut linted.found,
            &mut Fixes::default(),
        ) {
            broken.push((workspace.join("Cargo.toml"), error));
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
            reason: error.to_string(),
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
