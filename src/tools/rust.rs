use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Context as _, Result, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;

use self::targets::{Package, Target, unlinted};
use super::lint_cache::Linted;
use super::tool_key::Key;
use super::{FileFailure, Found, Linter};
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
    for workspace in workspaces(files) {
        let mut offered = Fixes::default();
        drop(clippy(&cargo, root, &workspace, online, &mut offered)?.or_failure()?);
        let known = offered.broken.clone();
        for _ in 0..FIX_PASSES {
            let mut edits = apply(root, &workspace, &wanted, offered)?;
            offered = Fixes::default();
            while !edits.is_empty() {
                offered = Fixes::default();
                drop(clippy(&cargo, root, &workspace, online, &mut offered)?.or_failure()?);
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
            excused: error.is::<super::NotBuilt>(),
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
