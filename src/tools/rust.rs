use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{Context as _, Result};
use serde::Deserialize;

use self::targets::{Package, Target, unlinted};
use super::lint_cache::Linted;
use super::{FileFailure, Fixed, Found, Linter};
use crate::diagnostic::Severity;

mod targets;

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

fn manifest(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
}

fn workspaces(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest(file)).collect();
    manifests
        .into_iter()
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
    #[serde(default)]
    package_id: String,
    message: Option<Message>,
    target: Option<Target>,
    #[serde(default)]
    profile: Profile,
}

#[derive(Default, Deserialize)]
struct Profile {
    test: bool,
}

#[derive(Default)]
struct Checked {
    found: Vec<Found>,
    reached: BTreeSet<PathBuf>,
    tested: BTreeSet<PathBuf>,
    wrong: BTreeSet<String>,
    failure: Option<anyhow::Error>,
}

impl Checked {
    fn or_failure(self) -> Result<Self> {
        match self.failure {
            Some(error) if self.found.is_empty() => Err(error),
            _ => Ok(self),
        }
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
    #[serde(default)]
    children: Vec<Note>,
}

#[derive(Deserialize)]
struct Note {
    message: String,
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
    packages: Vec<Package>,
}

fn metadata(cargo: &Path, workspace: &Path) -> Option<Metadata> {
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(workspace)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

fn private_target(cargo: &Path, root: &Path, workspace: &Path) -> Option<PathBuf> {
    if std::env::var_os("CARGO_TARGET_DIR").is_some() || workspace.join("target").exists() {
        return None;
    }
    let target = metadata(cargo, workspace)?.target_directory;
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

fn finding(path: String, code: &str, message: &Message, span: &Span) -> Found {
    Found {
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
    }
}

fn breaks_the_build(message: &Message) -> bool {
    let Some(code) = &message.code else {
        return true;
    };
    let names_its_lint = |note: &Note| {
        let text = note.message.as_str();
        text == "the lint level is defined here"
            || text.starts_with("requested on the command line with `-")
            || text.starts_with("`-") && text.contains("` implied by `-")
            || text.starts_with("`#[") && text.ends_with(" on by default")
            || text.contains("/rust-2024/unsafe-op-in-unsafe-fn.html")
    };
    compile_error(&code.code)
        && code.code != "E0170"
        && !message.children.iter().any(names_its_lint)
}

#[derive(Default)]
struct Builds {
    reached: BTreeSet<PathBuf>,
    tested: BTreeSet<PathBuf>,
    units: BTreeMap<PathBuf, String>,
    refused: BTreeSet<PathBuf>,
    broken: BTreeSet<PathBuf>,
    wrong: BTreeSet<String>,
}

impl Builds {
    fn finish(
        mut self,
        stderr: &str,
        refused_without_tests: impl FnOnce(&[&str]) -> BTreeSet<PathBuf>,
    ) -> Checked {
        let failed = |source: &Path, kind: &str| {
            self.units.get(source).is_some_and(|unit| {
                let named = format!("could not compile {unit}{kind})");
                stderr.contains(&named)
            })
        };
        let only_refused = &self.refused - &self.broken;
        self.tested.extend(
            only_refused
                .iter()
                .filter(|source| failed(source, " test"))
                .cloned(),
        );
        self.reached.extend(only_refused);
        let unclear: BTreeSet<PathBuf> = self
            .refused
            .intersection(&self.broken)
            .filter(|source| failed(source, "") && failed(source, " test"))
            .cloned()
            .collect();
        if !unclear.is_empty() {
            let is_library = |source: &PathBuf| {
                let unit = self.units.get(source);
                unit.is_some_and(|unit| unit.ends_with("(lib"))
            };
            let targets: &[&str] = if unclear.iter().any(is_library) {
                &["--lib", "--bins", "--examples"]
            } else {
                &["--bins", "--examples"]
            };
            self.reached
                .extend(&unclear & &refused_without_tests(targets));
        }
        Checked {
            reached: self.reached,
            tested: self.tested,
            wrong: self.wrong,
            ..Checked::default()
        }
    }
}

fn refused_sources(output: &Output) -> BTreeSet<PathBuf> {
    let mut refused = BTreeSet::new();
    let mut broken = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(Event {
            message: Some(message),
            target: Some(target),
            ..
        }) = serde_json::from_str::<Event>(line)
        else {
            continue;
        };
        if message.level == "error"
            && message.spans.iter().any(|span| span.is_primary)
            && let Ok(source) = dunce::canonicalize(target.src_path)
        {
            let sources = if breaks_the_build(&message) {
                &mut broken
            } else {
                &mut refused
            };
            _ = sources.insert(source);
        }
    }
    &refused - &broken
}

fn run_clippy(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    online: bool,
    targets: &[&str],
) -> Result<Output> {
    let lock = workspace.join("Cargo.lock");
    let had_lock = lock.is_file();
    let mut command = Command::new(cargo);
    _ = command
        .args(["clippy", "--workspace"])
        .args(targets)
        .args(["--keep-going", "--message-format=json"])
        .current_dir(workspace);
    if had_lock && !ignored(root, &lock) {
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
    Ok(output)
}

fn clippy(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    online: bool,
    fixes: &mut Fixes,
) -> Result<Checked> {
    let lock = workspace.join("Cargo.lock");
    let locked = lock.is_file() && !ignored(root, &lock);
    let output = run_clippy(cargo, root, workspace, online, &["--all-targets"])?;
    if locked
        && !output.status.success()
        && lockfile_refused(&String::from_utf8_lossy(&output.stderr))
    {
        return Ok(Checked {
            found: vec![stale_lockfile(root, &lock)],
            ..Checked::default()
        });
    }
    let mut found = Vec::new();
    let mut builds = Builds::default();
    let mut seen = BTreeSet::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(Event {
            reason,
            package_id,
            message,
            target,
            profile,
        }) = serde_json::from_str::<Event>(line)
        else {
            continue;
        };
        let source = target.and_then(|target| {
            let source = dunce::canonicalize(&target.src_path).ok()?;
            builds
                .units
                .extend([(source.clone(), target.unit(&package_id))]);
            Some(source)
        });
        if reason == "compiler-artifact" {
            builds.reached.extend(source.clone());
            if profile.test {
                builds.tested.extend(source.clone());
            }
        }
        let Some(message) = message else {
            continue;
        };
        if reason != "compiler-message" || !matches!(message.level.as_str(), "error" | "warning") {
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
        let rendered = message.rendered.clone().unwrap_or_else(|| line.to_owned());
        if message.level == "error" {
            if breaks_the_build(&message) {
                _ = fixes.broken.insert((package_id.clone(), path.clone()));
                _ = builds.wrong.insert(path.clone());
                builds.broken.extend(source);
            } else {
                builds.refused.extend(source);
            }
        }
        if !seen.insert(rendered) {
            continue;
        }
        if let Ok(Suggested { message }) = serde_json::from_str(line)
            && let Some(suggestion) = rustfix::collect_suggestions(
                &message,
                &HashSet::<String>::new(),
                rustfix::Filter::MachineApplicableOnly,
            )
        {
            fixes.suggestions.push((package_id, suggestion));
        }
        found.push(finding(path, code, &message, span));
    }
    let failure = (!output.status.success()).then(|| {
        let failed = format!(
            "cargo clippy failed in {}: {}",
            workspace.display(),
            super::reason(&output)
        );
        super::could_not_build(&output, failed)
    });
    fixes.unfinished = failure
        .as_ref()
        .filter(|_| !found.iter().any(|item| item.severity == Severity::Error))
        .map(ToString::to_string);
    Ok(Checked {
        found,
        failure,
        ..builds.finish(&String::from_utf8_lossy(&output.stderr), |targets| {
            let output = run_clippy(cargo, root, workspace, online, targets);
            output.map_or_else(|_| BTreeSet::new(), |output| refused_sources(&output))
        })
    })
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
    'workspaces: for workspace in workspaces(files) {
        let mut offered = Fixes::of(root, &wanted);
        if let Err(error) =
            clippy(&cargo, root, &workspace, online, &mut offered).and_then(Checked::or_failure)
        {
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
                let ran = clippy(&cargo, root, &workspace, online, &mut offered)
                    .and_then(Checked::or_failure);
                let unfinished = offered.unfinished.take().filter(|_| was_finished);
                if let Some(error) = ran.err().or_else(|| unfinished.map(anyhow::Error::msg)) {
                    all.fail(error);
                    undo(root, edits, &mut left);
                    continue 'workspaces;
                }
                let new = &offered.broken - &known;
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
        let updated = match code.finish() {
            Ok(updated) if updated == *text => continue,
            Ok(updated) => updated,
            Err(error) => {
                drop(applied.left.insert(path, std::io::Error::other(error)));
                continue;
            }
        };
        let content = crate::keep::Change::Content;
        if let Some(keep) = crate::keep::refused(&file, text, &updated, content) {
            crate::keep::note_left(&file, keep);
            continue;
        }
        match crate::engine::overwrite(&file, text, &updated, content) {
            Ok(()) => {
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
    let mut unbuilt = None;
    let mut has_run = false;
    for workspace in workspaces(files) {
        let mut checked = clippy(&cargo, root, &workspace, online, &mut Fixes::default())?;
        checked
            .found
            .retain(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path));
        let Some(error) = checked.failure.take() else {
            has_run = true;
            linted.found.extend(checked.found);
            continue;
        };
        let failure = |path: String, reason: String| FileFailure {
            tool: Linter::Clippy.tool(),
            path,
            reason,
            is_excused: error.is::<super::NotBuilt>(),
        };
        if checked.found.is_empty() && checked.reached.is_empty() {
            let manifest = crate::engine::relative(root, &workspace.join("Cargo.toml"));
            linted.failed.push(failure(manifest, error.to_string()));
            unbuilt = unbuilt.or(Some(error));
            continue;
        }
        has_run = true;
        let packages = metadata(&cargo, &workspace).map_or_else(Vec::new, |found| found.packages);
        let missed = unlinted(root, &packages, files, &checked);
        linted
            .failed
            .extend(missed.into_iter().map(|(path, only_tests)| {
                let reason = if only_tests {
                    format!("its unit tests were not built: {error}")
                } else {
                    error.to_string()
                };
                failure(path, reason)
            }));
        linted.found.extend(checked.found);
    }
    if let Some(error) = unbuilt
        && !has_run
        && linted.failed.len() == 1
    {
        return Err(error);
    }
    let mut seen = HashSet::new();
    linted.found.retain(|item| {
        seen.insert((
            item.path.clone(),
            item.line,
            item.column,
            item.rule.clone(),
            item.message.clone(),
        ))
    });
    Ok(linted)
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
