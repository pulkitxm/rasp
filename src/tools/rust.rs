use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, anyhow, bail};
use ignore::gitignore::GitignoreBuilder;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::missing::Absent;
use super::tool_key::Key;
use super::{FileFailure, Fixed, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use compiled::{AS_TEXT, Compiled, NO_HARNESS, NO_TARGET, NO_TESTS, NOT_REACHED, Stop, resolved};
use harness::Lacking;
use trouble::Trouble;

mod as_text;
mod compiled;
mod harness;
mod trouble;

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

const MISSING: &str = "rustfmt is not installed";

type Resolved = Result<PathBuf, String>;

static RESOLVED: LazyLock<Mutex<HashMap<Option<PathBuf>, Resolved>>> =
    LazyLock::new(Mutex::default);

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn can_format() -> bool {
    static CAN: LazyLock<bool> = LazyLock::new(|| {
        program("RASP_RUSTFMT", "rustfmt").is_some() || program("RASP_RUSTUP", "rustup").is_some()
    });
    *CAN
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

fn manifest_of(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
}

pub(super) fn edition(path: &Path) -> Option<String> {
    let read = |manifest: PathBuf| -> Option<toml::Table> {
        toml::from_str(&crate::engine::read_text(&manifest).ok()?).ok()
    };
    let member = manifest_of(path)?;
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
        .find(|config| config.is_file())
}

fn settings_of(path: &Path) -> Option<(PathBuf, toml::Table)> {
    let config = config_of(path)?;
    let table = toml::from_str(&crate::engine::read_text(&config).ok()?).ok()?;
    Some((config, table))
}

pub(super) fn leaves_alone(path: &Path) -> bool {
    ignored_by_config(path)
        || settings_of(path)
            .and_then(|(_, table)| table.get("disable_all_formatting")?.as_bool())
            .unwrap_or_default()
}

pub(super) fn ignored_by_config(path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let Some((config, mut table)) = settings_of(&path) else {
        return false;
    };
    let (Some(toml::Value::Array(patterns)), Some(dir)) = (table.remove("ignore"), config.parent())
    else {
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
    let rustfmt = match resolve(&dir) {
        Ok(rustfmt) => rustfmt,
        Err(reason) if reason != MISSING => bail!("{reason}"),
        Err(_) if super::needed::is_left_alone(super::Formatter::Rustfmt, path, Some(text)) => {
            return Ok(text.to_owned());
        }
        Err(_) => return Err(super::missing::rustfmt_component().into()),
    };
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

fn keep_going(cargo: &Path, command: &Command) -> Result<Output> {
    let run = |keep_going: bool| {
        let mut again = Command::new(command.get_program());
        _ = again.args(command.get_args()).envs(
            command
                .get_envs()
                .filter_map(|(key, value)| Some((key, value?))),
        );
        if let Some(dir) = command.get_current_dir() {
            _ = again.current_dir(dir);
        }
        if keep_going {
            _ = again.arg("--keep-going");
        }
        crate::child::whole_project(&mut again)
            .with_context(|| format!("cannot run {}", cargo.display()))
    };
    let output = run(true)?;
    let is_too_old = !output.status.success()
        && String::from_utf8_lossy(&output.stderr).contains("`--keep-going` flag is unstable");
    if is_too_old { run(false) } else { Ok(output) }
}

fn workspace_of(cargo: &Path, manifest: &Path) -> Result<PathBuf> {
    let output = Command::new(cargo)
        .args(["locate-project", "--workspace", "--message-format=plain"])
        .arg("--manifest-path")
        .arg(manifest)
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .with_context(|| format!("cannot run {}", cargo.display()))?;
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    match path.parent() {
        Some(dir) if output.status.success() && path.is_absolute() => Ok(dir.to_path_buf()),
        _ => bail!("{}", super::reason(&output)),
    }
}

fn workspaces(
    cargo: &Path,
    root: &Path,
    files: &[PathBuf],
) -> (BTreeMap<PathBuf, BTreeSet<PathBuf>>, Vec<FileFailure>) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest_of(file)).collect();
    let mut found: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
    let mut failed = Vec::new();
    for manifest in manifests {
        match workspace_of(cargo, &manifest) {
            Ok(workspace) => _ = found.entry(workspace).or_default().insert(manifest),
            Err(error) => failed.push(FileFailure {
                tool: "cargo",
                path: crate::engine::relative(root, &manifest),
                reason: format!("{error:#}"),
            }),
        }
    }
    (found, failed)
}

#[derive(Deserialize)]
struct Event {
    reason: String,
    #[serde(default)]
    package_id: String,
    #[serde(default)]
    manifest_path: PathBuf,
    target: Option<Target>,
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
    without_place: BTreeSet<(PathBuf, String)>,
    trouble: Option<Trouble>,
    compiled: Compiled,
    read: BTreeMap<String, String>,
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
    build_directory: Option<PathBuf>,
    #[serde(default)]
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    name: String,
    #[serde(default)]
    manifest_path: PathBuf,
    #[serde(default)]
    features: BTreeMap<String, Vec<String>>,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    name: String,
    src_path: PathBuf,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
    #[serde(default = "tests_by_default")]
    test: bool,
}

const fn tests_by_default() -> bool {
    true
}

impl Package {
    fn enabled(&self) -> HashSet<&str> {
        let mut enabled = HashSet::from(["default"]);
        let mut left = vec!["default"];
        while let Some(name) = left.pop() {
            for part in self.features.get(name).into_iter().flatten() {
                if enabled.insert(part) {
                    left.push(part);
                }
            }
        }
        enabled
    }
}

impl Target {
    fn is(&self, kinds: &[&str]) -> bool {
        self.kind.iter().any(|kind| kinds.contains(&kind.as_str()))
    }

    fn is_program(&self) -> bool {
        !self.is(&["example", "test", "bench", "custom-build"])
    }

    fn is_library(&self) -> bool {
        !self.is(&["bin", "example", "test", "bench", "custom-build"])
    }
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

fn suggestion(line: &str) -> Option<rustfix::Suggestion> {
    let Suggested { message } = serde_json::from_str(line).ok()?;
    rustfix::collect_suggestions(
        &message,
        &HashSet::<String>::new(),
        rustfix::Filter::MachineApplicableOnly,
    )
}

fn located(root: &Path, workspace: &Path, name: &str) -> String {
    let path = workspace.join(name);
    let has_parent = path
        .components()
        .any(|part| part == std::path::Component::ParentDir);
    let path = has_parent
        .then(|| dunce::canonicalize(&path).ok())
        .flatten()
        .unwrap_or(path);
    crate::engine::relative(root, &path)
}

fn compile_error(code: &str) -> bool {
    code.strip_prefix('E')
        .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

struct Reader<'a> {
    root: &'a Path,
    workspace: &'a Path,
    lacking: &'a Lacking,
    fixes: &'a mut Fixes,
    seen: BTreeSet<String>,
    offered: Vec<Offer>,
    found: Vec<Found>,
}

struct Offer {
    package: String,
    suggestion: rustfix::Suggestion,
    tests_may_need: Option<PathBuf>,
}

impl Reader<'_> {
    fn take(&mut self, line: &str, may_be_superseded: bool) {
        if line.starts_with(r#"{"reason":"compiler-artifact""#) {
            self.fixes.compiled.add(self.workspace, line);
            return;
        }
        let Ok(event) = serde_json::from_str::<Event>(line) else {
            return;
        };
        if may_be_superseded && self.lacking.supersedes(&event) {
            return;
        }
        let Event {
            reason,
            package_id,
            manifest_path,
            target,
            message: Some(message),
        } = event
        else {
            return;
        };
        if reason != "compiler-message" || !matches!(message.level.as_str(), "error" | "warning") {
            return;
        }
        let code = message
            .code
            .as_ref()
            .map_or("rustc", |code| code.code.as_str());
        let is_broken = message.level == "error" && (code == "rustc" || compile_error(code));
        let span = message.spans.iter().find(|span| span.is_primary);
        if span.is_none() && (!is_broken || message.text.starts_with("aborting due to ")) {
            return;
        }
        if message.level == "error" {
            self.fixes
                .compiled
                .stop_at(line, if is_broken { Stop::Error } else { Stop::Lint });
        }
        let Some(span) = span else {
            let path = crate::engine::relative(self.root, &manifest_path);
            _ = self.fixes.broken.insert((package_id, path));
            _ = self
                .fixes
                .without_place
                .insert((manifest_path, message.text));
            return;
        };
        if !self
            .seen
            .insert(message.rendered.clone().unwrap_or_else(|| line.to_owned()))
        {
            return;
        }
        let path = located(self.root, self.workspace, &span.file_name);
        if is_broken {
            _ = self.fixes.broken.insert((package_id.clone(), path.clone()));
        }
        if let Some(suggestion) = suggestion(line) {
            self.offered.push(Offer {
                package: package_id,
                suggestion,
                tests_may_need: target
                    .filter(|_| code.starts_with("unused"))
                    .map(|target| resolved(&target.src_path)),
            });
        }
        let rule = code
            .strip_prefix("clippy::")
            .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"));
        self.found.push(Found {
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
}

fn may_write_lock(workspace: &Path) -> Result<()> {
    if crate::child::stops_whole_projects() {
        bail!(
            "{} has no Cargo.lock, and clippy would write one: run `cargo generate-lockfile` once",
            workspace.display()
        );
    }
    Ok(())
}

fn clippy(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    online: bool,
    fixes: &mut Fixes,
) -> Result<Vec<Found>> {
    let lock = workspace.join("Cargo.lock");
    let had_lock = lock.is_file();
    let is_kept = !ignored(root, &lock);
    if !had_lock && is_kept {
        may_write_lock(workspace)?;
    }
    let locked = had_lock && is_kept;
    let target = private_target(cargo, root, workspace);
    let command = |selection: &[&str]| {
        let mut command = Command::new(cargo);
        _ = command
            .arg("clippy")
            .args(selection)
            .arg("--message-format=json")
            .env("CARGO_TERM_COLOR", "never")
            .env("CARGO_TERM_PROGRESS_WHEN", "never")
            .env("CARGO_TERM_VERBOSE", "false")
            .current_dir(workspace);
        if locked {
            _ = command.arg("--locked");
        }
        if !online {
            _ = command.arg("--offline");
        }
        if let Some(target) = &target {
            _ = command.arg("--target-dir").arg(target);
        }
        command
    };
    let started = SystemTime::now() - Duration::from_secs(1);
    let output = keep_going(cargo, &command(&["--workspace", "--all-targets"]))?;
    let known = (!output.status.success())
        .then(|| metadata(cargo, workspace))
        .flatten()
        .map(harness::with_benches);
    let mut lacking = Lacking::of(&String::from_utf8_lossy(&output.stdout), known.as_ref());
    let untested = match &known {
        Some(known) if !lacking.is_empty() => {
            Some(keep_going(cargo, &command(&harness::selection(known)))?)
        }
        _ => None,
    };
    if !had_lock && lock.is_file() && is_kept {
        drop(std::fs::remove_file(&lock));
    }
    if locked
        && !output.status.success()
        && lockfile_refused(&String::from_utf8_lossy(&output.stderr))
    {
        return Ok(vec![stale_lockfile(root, &lock)]);
    }
    let mut reader = Reader {
        root,
        workspace,
        lacking: &lacking,
        fixes,
        seen: BTreeSet::new(),
        offered: Vec::new(),
        found: Vec::new(),
    };
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        reader.take(line, untested.is_some());
    }
    if let Some(output) = &untested {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            reader.take(line, false);
        }
    }
    let Reader { found, offered, .. } = reader;
    let has_error = !fixes.without_place.is_empty()
        || found.iter().any(|item| item.severity == Severity::Error);
    fixes.trouble = trouble::of(&output, has_error || untested.is_some(), online).or_else(|| {
        untested
            .as_ref()
            .and_then(|output| trouble::of(output, has_error, online))
    });
    let is_clean_without_tests = untested
        .as_ref()
        .is_some_and(|output| output.status.success());
    if is_clean_without_tests && !has_error && fixes.trouble.is_none() {
        lacking.excuse_every_test();
    }
    if let Some(known) = &known {
        fixes.compiled.refuse(&known.packages, lacking);
        fixes
            .compiled
            .add_stopped_tests(&known.packages, &String::from_utf8_lossy(&output.stderr));
        if fixes.compiled.needs_proof() {
            let folder = known
                .build_directory
                .as_ref()
                .unwrap_or(&known.target_directory);
            let folders: Vec<PathBuf> = std::iter::once(folder.clone()).chain(target).collect();
            fixes.compiled.prove(workspace, &folders, started);
        }
    } else if !output.status.success() {
        fixes.compiled.refuse(&[], lacking);
    }
    fixes.suggestions = offered
        .into_iter()
        .filter(|offer| {
            !offer
                .tests_may_need
                .as_ref()
                .is_some_and(|target| fixes.compiled.misses_the_tests_of(target))
        })
        .map(|offer| (offer.package, offer.suggestion))
        .collect();
    fixes.compiled.set_text_apart(package_of, || {
        known
            .or_else(|| metadata(cargo, workspace))
            .into_iter()
            .flat_map(|known| known.packages)
            .flat_map(|package| package.targets)
            .map(|target| target.src_path)
            .collect()
    });
    Ok(found)
}

fn package_of(file: &Path) -> Option<PathBuf> {
    Some(manifest_of(file)?.parent()?.to_path_buf())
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
    'workspaces: for workspace in workspaces(&cargo, root, files).0.into_keys() {
        let mut offered = Fixes::of(root, &wanted);
        if let Err(error) = clippy(&cargo, root, &workspace, online, &mut offered) {
            all.fail(error);
            continue;
        }
        let known = offered.broken.clone();
        let was_finished = offered.trouble.is_none();
        for _ in 0..FIX_PASSES {
            let applied = apply(root, &workspace, &wanted, offered);
            left.extend(applied.left);
            wanted.retain(|path| !left.contains_key(path));
            let mut edits = applied.done;
            offered = Fixes::default();
            while !edits.is_empty() {
                offered = Fixes::of(root, &wanted);
                let ran = clippy(&cargo, root, &workspace, online, &mut offered);
                let trouble = offered.trouble.take().filter(|_| was_finished);
                let unfinished = trouble.map(|trouble| {
                    let reason = trouble.reason();
                    anyhow!("cargo clippy failed in {}: {reason}", workspace.display())
                });
                if let Some(error) = ran.err().or(unfinished) {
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
            .map(|replacement| located(root, workspace, &replacement.snippet.file_name))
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
    let mut linted = Linted::default();
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        bail!("cargo is not installed");
    };
    let mut packages: HashMap<PathBuf, Vec<&PathBuf>> = HashMap::new();
    let mut known: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    let mut outside = Vec::new();
    for file in files {
        let Some(folder) = file.parent() else {
            continue;
        };
        match known.entry(folder).or_insert_with(|| manifest_of(file)) {
            Some(manifest) => packages.entry(manifest.clone()).or_default().push(file),
            None => outside.push(file),
        }
    }
    let of = |manifests: &mut dyn Iterator<Item = &PathBuf>| -> Vec<&PathBuf> {
        manifests
            .filter_map(|manifest| packages.get(manifest))
            .flatten()
            .copied()
            .collect()
    };
    let (workspaces, unknown) = workspaces(&cargo, root, files);
    for unknown in unknown {
        let trouble = trouble::of_manifest(&unknown.reason);
        let manifest = root.join(&unknown.path);
        let sources = of(&mut std::iter::once(&manifest));
        if let Trouble::Failed(_) = trouble {
            linted.failed.push(unknown);
            linted.unlinted.extend(
                sources
                    .iter()
                    .map(|file| crate::engine::relative(root, file)),
            );
        } else {
            settle(root, trouble, &unknown.path, &sources, &mut linted);
        }
    }
    for (workspace, manifests) in workspaces {
        let sources = of(&mut manifests.iter());
        lint_workspace(
            &cargo,
            root,
            &workspace,
            (&sources, &mut outside),
            online,
            &mut linted,
        )?;
    }
    linted.skipped.extend(outside_a_package(root, &outside));
    Ok(linted)
}

pub(super) fn in_package(file: &Path) -> bool {
    manifest_of(file).is_some()
}

pub(super) fn in_template(file: &Path) -> bool {
    let is_template = |text: &str| text.contains("{{");
    manifest_of(file)
        .and_then(|manifest| crate::engine::read_text(manifest).ok())
        .is_some_and(|text| {
            toml::from_str::<toml::Table>(&text).map_or_else(
                |error| is_template(&error.to_string()),
                |table| {
                    let name = table.get("package").and_then(|package| package.get("name"));
                    name.and_then(toml::Value::as_str).is_some_and(is_template)
                },
            )
        })
}

pub(super) fn in_a_template(root: &Path, files: &[PathBuf]) -> impl Iterator<Item = Skipped> {
    files
        .iter()
        .map(|file| Skipped::new(&crate::engine::relative(root, file), trouble::TEMPLATE))
}

pub(super) fn outside_a_package(
    root: &Path,
    files: &[impl AsRef<Path>],
) -> impl Iterator<Item = Skipped> {
    files.iter().map(|file| {
        Skipped::new(
            &crate::engine::relative(root, file.as_ref()),
            "outside a cargo package, so not linted",
        )
    })
}

fn settle(
    root: &Path,
    trouble: Trouble,
    manifest: &str,
    sources: &[&PathBuf],
    linted: &mut Linted,
) {
    if let Some((program, what, install)) = trouble.missing(manifest) {
        let files = sources.iter().map(|file| (*file).clone()).collect();
        linted
            .absent
            .push(Absent::part_of_rust(program, what, install, files));
        return;
    }
    if let Some(note) = trouble.note(manifest) {
        super::note(note);
    }
    if let Some(why) = trouble.waiting_for() {
        linted.skipped.extend(
            sources
                .iter()
                .map(|file| Skipped::new(&crate::engine::relative(root, file), why)),
        );
    }
    if let Trouble::Failed(reason) = trouble {
        linted.failed.push(FileFailure {
            tool: "clippy",
            path: manifest.to_owned(),
            reason,
        });
    }
}

fn settle_paths(root: &Path, wanted: &BTreeSet<String>, found: &mut Vec<Found>) {
    for item in &mut *found {
        if !wanted.contains(&item.path)
            && let Ok(target) = dunce::canonicalize(root.join(&item.path))
        {
            let target = crate::engine::relative(root, &target);
            if wanted.contains(&target) {
                item.path = target;
            }
        }
    }
    let mut seen = BTreeSet::new();
    found.retain(|item| {
        let place = (item.path.clone(), item.line, item.column);
        seen.insert((place, item.rule.clone(), item.message.clone()))
    });
}

fn not_reached(
    root: &Path,
    sources: &[&PathBuf],
    found: &[Found],
    why_not: impl Fn(&Path) -> Option<&'static str>,
) -> Vec<Skipped> {
    sources
        .iter()
        .filter_map(|file| Some((crate::engine::relative(root, file), why_not(file)?)))
        .filter(|(path, why)| {
            !found.iter().any(|item| {
                item.path == *path && (item.severity == Severity::Error || *why != NO_TESTS)
            })
        })
        .map(|(path, why)| Skipped::new(&path, why))
        .collect()
}

fn lint_workspace(
    cargo: &Path,
    root: &Path,
    workspace: &Path,
    (sources, outside): (&[&PathBuf], &mut Vec<&PathBuf>),
    online: bool,
    linted: &mut Linted,
) -> Result<()> {
    let mut run = Fixes::default();
    let mut found = clippy(cargo, root, workspace, online, &mut run)?;
    let manifest = crate::engine::relative(root, &workspace.join("Cargo.toml"));
    let wanted: BTreeSet<String> = sources
        .iter()
        .chain(&*outside)
        .map(|file| crate::engine::relative(root, file))
        .collect();
    settle_paths(root, &wanted, &mut found);
    let is_stale = found.iter().any(|item| item.rule == "cargo/lockfile");
    let is_told = |item: &&Found| item.severity == Severity::Error && wanted.contains(&item.path);
    let own: HashSet<PathBuf> = sources
        .iter()
        .filter_map(|file| dunce::canonicalize(manifest_of(file)?).ok())
        .collect();
    let mut stops_here = false;
    let mut elsewhere = Vec::new();
    for (path, message) in std::mem::take(&mut run.without_place) {
        let is_own = dunce::canonicalize(&path).is_ok_and(|path| own.contains(&path));
        let path = crate::engine::relative(root, &path);
        if is_own {
            stops_here = true;
            linted.failed.push(FileFailure {
                tool: "clippy",
                path,
                reason: message,
            });
        } else {
            elsewhere.push((path, message));
        }
    }
    let left = not_reached(root, sources, &found, |file| {
        if is_stale {
            Some(NOT_REACHED)
        } else {
            run.compiled.why_not(file)
        }
    });
    let is_unexplained = !is_stale
        && !stops_here
        && !found.iter().any(|item| is_told(&item))
        && left
            .iter()
            .any(|file| ![NO_TARGET, NO_HARNESS, AS_TEXT].contains(&&*file.reason));
    let packages: Vec<Option<PathBuf>> = left
        .iter()
        .map(|file| package_of(&root.join(&file.path)))
        .collect();
    let stopper = found
        .iter()
        .filter(|item| item.severity == Severity::Error && !wanted.contains(&item.path))
        .min_by_key(|item| !packages.contains(&package_of(&root.join(&item.path))))
        .filter(|_| is_unexplained);
    let failure = |reason| FileFailure {
        tool: "clippy",
        path: manifest.clone(),
        reason,
    };
    if is_unexplained && run.trouble.is_none() && stopper.is_none() && elsewhere.is_empty() {
        linted.failed.push(failure(
            "cargo clippy stopped before it reached every file and named no error".to_owned(),
        ));
    }
    for (path, message) in elsewhere {
        if is_unexplained && stopper.is_none() {
            linted.failed.push(failure(format!(
                "{path} has an error that stops it: {message}"
            )));
        } else {
            super::note(format!(
                "clippy also stopped at {path}, a package outside this run: {message}"
            ));
        }
    }
    if let Some(error) = stopper {
        linted.failed.push(failure(format!(
            "{}:{}:{} has an error that stops it: {}",
            error.path, error.line, error.column, error.message
        )));
    }
    if let Some(file) = sources.iter().find(|file| run.compiled.is_untested(file)) {
        super::note(format!(
            "clippy did not lint the test code of {}, because the test harness of Rust cannot be built for its target",
            crate::engine::relative(root, file)
        ));
    }
    let is_named = |path: &str| found.iter().any(|item| item.path == path);
    outside
        .retain(|file| !run.compiled.has(file) && !is_named(&crate::engine::relative(root, file)));
    if stopper.is_none()
        && let Some(error) = found.iter().find(|item| {
            item.severity == Severity::Error
                && item.rule != "cargo/lockfile"
                && !wanted.contains(&item.path)
        })
    {
        super::note(format!(
            "clippy also stopped at {}:{}:{}, a file outside this run: {}",
            error.path, error.line, error.column, error.message
        ));
    }
    linted.found.extend(
        found
            .into_iter()
            .filter(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path)),
    );
    let trouble = run
        .trouble
        .map(|trouble| trouble.of_every(sources.iter().filter_map(|file| manifest_of(file))));
    let is_waiting = trouble
        .as_ref()
        .is_some_and(|trouble| trouble.waiting_for().is_some());
    if !is_waiting {
        linted.skipped.extend(left);
    }
    if let Some(trouble) = trouble {
        settle(root, trouble, &manifest, sources, linted);
    }
    Ok(())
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
