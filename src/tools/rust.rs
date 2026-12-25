use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use twox_hash::XxHash3_128;

use super::lint_cache::Linted;
use super::missing::Absent;
use super::{Behind, FileFailure, Fixed, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;
use crate::engine::Unsaved;
use crate::skipped::Skipped;
use compiled::{AS_TEXT, Compiled, NO_HARNESS, NO_TARGET, NO_TESTS, NOT_REACHED, Stop};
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

fn manifest_of(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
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

#[derive(Deserialize)]
struct Workspace {
    #[serde(rename = "workspace_root")]
    root: PathBuf,
    #[serde(rename = "target_directory")]
    target: PathBuf,
    build_directory: Option<PathBuf>,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    dependencies: Vec<Dependency>,
    #[serde(default)]
    features: BTreeMap<String, Vec<String>>,
    #[serde(skip)]
    enabled: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    rename: Option<String>,
    kind: Option<String>,
    target: Option<String>,
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    features: Vec<String>,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
    name: String,
    src_path: PathBuf,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Dependency {
    fn known_as(&self) -> &str {
        self.rename.as_ref().unwrap_or(&self.name)
    }

    fn is_used(&self, platform: Option<&Platform>) -> bool {
        let here = match (&self.target, platform) {
            (Some(target), Some(platform)) => platform.meets(target),
            _ => true,
        };
        here && self.kind.as_deref() != Some("build")
    }
}

struct Platform {
    triple: String,
    settings: BTreeSet<String>,
}

impl Platform {
    fn here(root: &Path) -> Option<Self> {
        let rustc = program("RUSTC", "rustc")?;
        let run = |args: &[&str]| {
            let output = Command::new(&rustc).args(args).current_dir(root).output();
            let output = output.ok().filter(|output| output.status.success())?;
            String::from_utf8(output.stdout).ok()
        };
        let version = run(&["-vV"])?;
        Some(Self {
            triple: version
                .lines()
                .find_map(|line| line.strip_prefix("host: "))?
                .trim()
                .to_owned(),
            settings: run(&["--print", "cfg"])?
                .lines()
                .map(str::to_owned)
                .collect(),
        })
    }

    fn meets(&self, target: &str) -> bool {
        inside(target, "cfg").map_or_else(|| target == self.triple, |cfg| self.holds(cfg))
    }

    fn holds(&self, condition: &str) -> bool {
        if let Some(inner) = inside(condition, "not") {
            return !self.holds(inner.trim_end_matches(','));
        }
        if let Some(inner) = inside(condition, "all") {
            return conditions(inner).iter().all(|part| self.holds(part));
        }
        if let Some(inner) = inside(condition, "any") {
            return conditions(inner).iter().any(|part| self.holds(part));
        }
        let setting: String = condition.split_whitespace().collect();
        setting == "true" || self.settings.contains(&setting)
    }
}

fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.trim().strip_prefix(name)?.trim_start();
    Some(rest.strip_prefix('(')?.strip_suffix(')')?.trim())
}

fn conditions(text: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    text.split(|letter| {
        match letter {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        letter == ',' && depth == 0
    })
    .map(str::trim)
    .filter(|part| !part.is_empty())
    .collect()
}

impl Package {
    fn folder(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(&self.manifest_path)
    }

    fn builds(&self, target: &Target) -> bool {
        let tested = target.test || !target.is(&["test"]);
        tested && self.enables(target)
    }

    fn enables(&self, target: &Target) -> bool {
        target
            .required_features
            .iter()
            .all(|feature| self.enabled.contains(feature))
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

#[derive(Debug)]
struct Refused {
    said: String,
    reason: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for Refused {}

fn metadata(cargo: &Path, manifest: &Path) -> Result<Workspace> {
    let manifest = std::path::absolute(manifest)?;
    let mut found = metadata_from(cargo, &manifest)?;
    let root = canonical(&found.root);
    let configured = |dir: &Path| {
        ["config.toml", "config"]
            .iter()
            .any(|name| dir.join(".cargo").join(name).is_file())
    };
    let below_root = canonical(&manifest)
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(&root) && *dir != root)
        .any(configured);
    if below_root {
        let from_root = metadata_from(cargo, &root.join("Cargo.toml"))?;
        found.target = from_root.target;
        found.build_directory = from_root.build_directory;
    }
    Ok(found)
}

fn metadata_from(cargo: &Path, manifest: &Path) -> Result<Workspace> {
    let mut command = Command::new(cargo);
    _ = command
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(manifest)
        .env("CARGO_TERM_COLOR", "never")
        .current_dir(manifest.parent().unwrap_or(manifest));
    let output = crate::child::output(&mut command, None, Limits::per_file(1))
        .map_err(|error| crate::child::blame(error, "cargo", cargo))?;
    if !output.status.success() {
        return Err(anyhow::Error::new(Refused {
            said: String::from_utf8_lossy(&output.stderr).into_owned(),
            reason: super::reason(&output),
        }));
    }
    let mut found: Workspace =
        serde_json::from_slice(&output.stdout).context("cargo metadata printed invalid JSON")?;
    for target in found.packages.iter_mut().flat_map(|p| &mut p.targets) {
        target.src_path = canonical(&target.src_path);
    }
    let conditions = found
        .packages
        .iter()
        .flat_map(|package| &package.dependencies)
        .any(|dep| dep.target.is_some());
    let gated = found
        .packages
        .iter()
        .flat_map(|package| &package.targets)
        .any(|target| !target.required_features.is_empty());
    let platform = (conditions && gated)
        .then(|| Platform::here(&found.root))
        .flatten();
    enable_features(&mut found.packages, platform.as_ref());
    harness::add_benches(&mut found.packages);
    Ok(found)
}

fn enable_features(packages: &mut [Package], platform: Option<&Platform>) {
    let mut enabled = BTreeSet::new();
    let wanted = |dep: &Dependency| {
        let features = dep.features.iter();
        features
            .map(|feature| (dep.name.clone(), feature.clone()))
            .collect::<Vec<_>>()
    };
    let mut open: Vec<(String, String)> = Vec::new();
    for package in packages.iter() {
        open.push((package.name.clone(), "default".to_owned()));
        open.extend(
            package
                .dependencies
                .iter()
                .filter(|dep| dep.is_used(platform) && !dep.optional)
                .flat_map(wanted),
        );
    }
    while let Some((name, feature)) = open.pop() {
        if !enabled.insert((name.clone(), feature.clone())) {
            continue;
        }
        let Some(package) = packages.iter().find(|package| package.name == name) else {
            continue;
        };
        for value in package.features.get(&feature).into_iter().flatten() {
            let (dep, feature) = value
                .split_once('/')
                .map_or((value.as_str(), None), |(dep, feature)| {
                    (dep, Some(feature))
                });
            let known = dep.trim_start_matches("dep:").trim_end_matches('?');
            let used = package
                .dependencies
                .iter()
                .find(|dep| dep.known_as() == known && dep.is_used(platform));
            if feature.is_none() || !dep.ends_with('?') {
                open.push((name.clone(), dep.to_owned()));
                if feature.is_some() || dep.starts_with("dep:") {
                    open.extend(used.into_iter().flat_map(wanted));
                }
            }
            if let (Some(feature), Some(used)) = (feature, used) {
                open.push((used.name.clone(), feature.to_owned()));
            }
        }
    }
    for package in packages {
        package.enabled = enabled
            .iter()
            .filter(|(name, _)| *name == package.name)
            .map(|(_, feature)| feature.clone())
            .chain(package.dependencies.iter().flat_map(|dep| {
                let known = dep.known_as();
                enabled
                    .iter()
                    .filter(|(name, _)| *name == dep.name)
                    .map(move |(_, feature)| format!("{known}/{feature}"))
            }))
            .collect();
    }
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn told_path(root: &Path, workspace: &Path, name: &str) -> String {
    let path = workspace.join(name);
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == std::path::Component::ParentDir {
            _ = plain.pop();
        } else {
            plain.push(part);
        }
    }
    if plain != path && canonical(&plain) != canonical(&path) {
        plain = path;
    }
    let real = canonical(&plain);
    let shown = real
        .strip_prefix(canonical(root))
        .map_or(plain, |inside| root.join(inside));
    crate::engine::relative(root, &shown)
}

type Broken = Vec<(PathBuf, anyhow::Error)>;

fn workspaces(cargo: &Path, files: &[PathBuf]) -> (Vec<Workspace>, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest_of(file)).collect();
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
    #[serde(default)]
    manifest_path: PathBuf,
    target: Option<Built>,
    profile: Option<Profile>,
    message: Option<Message>,
    #[serde(default)]
    filenames: Vec<PathBuf>,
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
    manifest: PathBuf,
    path: String,
    place: Option<(usize, usize)>,
    rule: String,
    text: String,
    stops: bool,
}

impl CrateError {
    fn reason(&self) -> String {
        let (path, text) = (&self.path, &self.text);
        self.place.map_or_else(
            || format!("{path} has an error that stops it: {text}"),
            |(line, column)| format!("{path}:{line}:{column} has an error that stops it: {text}"),
        )
    }
}

struct Offer {
    package: String,
    suggestion: rustfix::Suggestion,
    tests_may_need: Option<PathBuf>,
}

#[derive(Default)]
struct Run {
    found: Vec<Found>,
    offered: Vec<Offer>,
    broken: BTreeSet<(String, String)>,
    errors: Vec<CrateError>,
    built: BTreeSet<(PathBuf, bool)>,
    artifacts: Vec<(PathBuf, PathBuf)>,
    compiled: Compiled,
    trouble: Option<Trouble>,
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
        let built = |test: bool| {
            self.built.contains(&(target.src_path.clone(), test))
                || (test && self.compiled.is_excused(&target.src_path))
        };
        if target.is(&["test", "bench", "example"]) {
            built(true) || built(false)
        } else {
            built(false) && (!target.test || built(true))
        }
    }

    fn expected(&self, package: &Package, target: &Target) -> bool {
        package.builds(target) || self.errors_in(&[target]).next().is_some()
    }

    fn is_stale(&self) -> bool {
        self.found.iter().any(|item| item.rule == "cargo/lockfile")
    }

    fn unfinished<'a>(&self, package: &'a Package) -> Vec<&'a Target> {
        if self.failure.is_none() {
            return Vec::new();
        }
        package
            .targets
            .iter()
            .filter(|target| !self.finished(target) && self.expected(package, target))
            .collect()
    }

    fn unchecked(&self, workspace: &Workspace) -> BTreeSet<String> {
        workspace
            .packages
            .iter()
            .filter(|package| !self.unfinished(package).is_empty())
            .map(|package| package.id.clone())
            .collect()
    }

    fn has_started(&self) -> bool {
        !self.built.is_empty() || !self.errors.is_empty()
    }

    fn read(&mut self, root: &Path, workspace: &Path, output: &Output, lacking: Option<&Lacking>) {
        let mut seen = BTreeSet::new();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Ok(event) = serde_json::from_str::<Event>(line) else {
                continue;
            };
            if event.reason == "compiler-artifact" {
                self.compiled.add(workspace, line);
                if let (Some(target), Some(profile)) = (event.target, event.profile) {
                    let source = canonical(&target.src_path);
                    let artifact = event.filenames.into_iter().next();
                    self.artifacts
                        .extend(artifact.map(|artifact| (source.clone(), artifact)));
                    _ = self.built.insert((source, profile.test));
                }
            } else if event.reason == "compiler-message"
                && !lacking.is_some_and(|lacking| lacking.supersedes(&event))
                && let Some(message) = event.message
                && matches!(message.level.as_str(), "error" | "warning")
            {
                let from = From {
                    line,
                    package: event.package_id,
                    manifest: event.manifest_path,
                    target: event.target.map(|target| canonical(&target.src_path)),
                };
                self.hear(root, workspace, from, message, &mut seen);
            }
        }
    }

    fn hear(
        &mut self,
        root: &Path,
        workspace: &Path,
        from: From<'_>,
        mut message: Message,
        seen: &mut BTreeSet<String>,
    ) {
        message.point_where_it_is_shown();
        let path = message.primary().map_or_else(
            || crate::engine::relative(root, &from.manifest),
            |span| told_path(root, workspace, &span.file_name),
        );
        if message.level == "error" && !message.is_a_summary() {
            self.record_error(&from, &path, &message);
        }
        let told = message.rendered.as_deref().unwrap_or(from.line);
        let told = message.primary().map_or_else(
            || told.to_owned(),
            |span| told.replace(&span.file_name, &path),
        );
        if seen.insert(told) {
            self.record(from, path, &message);
        }
    }

    fn record_error(&mut self, from: &From<'_>, path: &str, message: &Message) {
        let (primary, stops) = (message.primary(), message.stops_the_crate());
        if primary.is_none() && !stops {
            return;
        }
        self.compiled
            .stop_at(from.line, if stops { Stop::Error } else { Stop::Lint });
        if stops {
            _ = self.broken.insert((from.package.clone(), path.to_owned()));
        }
        if let Some(target) = &from.target {
            self.errors.push(CrateError {
                target: target.clone(),
                manifest: from.manifest.clone(),
                path: path.to_owned(),
                place: primary.map(|span| (span.line_start, span.column_start)),
                rule: message.rule(),
                text: message.text.clone(),
                stops,
            });
        }
    }

    fn record(&mut self, from: From<'_>, path: String, message: &Message) {
        let Some(span) = message.primary() else {
            return;
        };
        if let Ok(Suggested { message: told }) = serde_json::from_str(from.line)
            && let Some(suggestion) = rustfix::collect_suggestions(
                &told,
                &HashSet::<String>::new(),
                rustfix::Filter::MachineApplicableOnly,
            )
        {
            self.offered.push(Offer {
                package: from.package,
                suggestion,
                tests_may_need: from.target.filter(|_| message.code().starts_with("unused")),
            });
        }
        self.found.push(Found {
            rule: message.rule(),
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

struct From<'a> {
    line: &'a str,
    package: String,
    manifest: PathBuf,
    target: Option<PathBuf>,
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

impl Message {
    fn is_a_summary(&self) -> bool {
        self.text.starts_with("aborting due to ")
    }

    fn rule(&self) -> String {
        let code = self.code();
        code.strip_prefix("clippy::")
            .map_or_else(|| format!("rustc/{code}"), |lint| format!("clippy/{lint}"))
    }

    fn code(&self) -> &str {
        self.code.as_ref().map_or("rustc", |code| &code.code)
    }

    fn primary(&self) -> Option<&Span> {
        self.spans.iter().find(|span| span.is_primary)
    }

    fn point_where_it_is_shown(&mut self) {
        let told = self.rendered.as_deref().unwrap_or_default();
        let Some(primary) = self.spans.iter_mut().find(|span| span.is_primary) else {
            return;
        };
        let used = told
            .lines()
            .filter_map(|line| line.trim_start().strip_prefix("--> "))
            .find_map(|shown| primary.of_a_macro_used_at(shown));
        if let Some(used) = used {
            *primary = Span {
                is_primary: true,
                ..used
            };
        }
    }

    fn stops_the_crate(&self) -> bool {
        self.level == "error" && (self.code() == "rustc" || compile_error(self.code()))
    }
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

#[derive(Clone, Deserialize)]
struct Span {
    file_name: String,
    is_primary: bool,
    line_start: usize,
    line_end: usize,
    column_start: usize,
    column_end: usize,
    expansion: Option<Box<Expansion>>,
}

#[derive(Clone, Deserialize)]
struct Expansion {
    span: Span,
}

impl Span {
    fn of_a_macro_used_at(&self, shown: &str) -> Option<Self> {
        std::iter::successors(Some(self), |span| {
            span.expansion.as_deref().map(|expansion| &expansion.span)
        })
        .find(|span| {
            shown
                == format!(
                    "{}:{}:{}",
                    span.file_name, span.line_start, span.column_start
                )
        })
        .cloned()
    }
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

fn may_write_lock(workspace: &Path) -> Result<()> {
    if crate::child::stops_whole_projects() {
        bail!(
            "{} has no Cargo.lock, and clippy would write one: run `cargo generate-lockfile` once",
            workspace.display()
        );
    }
    Ok(())
}

fn clippy(cargo: &Path, root: &Path, workspace: &Workspace, online: bool) -> Result<Run> {
    let lock = workspace.root.join("Cargo.lock");
    let had_lock = lock.is_file();
    let is_kept = !ignored(root, &lock);
    if !had_lock && is_kept {
        may_write_lock(&workspace.root)?;
    }
    let locked = had_lock && is_kept;
    let target = private_target(root, &workspace.root, &workspace.target);
    let command = |selection: &[&str]| {
        let mut command = Command::new(cargo);
        _ = command
            .arg("clippy")
            .args(selection)
            .arg("--message-format=json")
            .env("CARGO_TERM_COLOR", "never")
            .env("CARGO_TERM_PROGRESS_WHEN", "never")
            .env("CARGO_TERM_VERBOSE", "false")
            .current_dir(&workspace.root);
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
    let packages = &workspace.packages;
    let output = keep_going(cargo, &command(&["--workspace", "--all-targets"]))?;
    let has_failed = !output.status.success();
    let mut lacking = if has_failed {
        Lacking::of(&String::from_utf8_lossy(&output.stdout), packages)
    } else {
        Lacking::default()
    };
    let untested = (!lacking.is_empty())
        .then(|| keep_going(cargo, &command(&harness::selection(packages))))
        .transpose()?;
    if !had_lock && lock.is_file() && is_kept {
        drop(std::fs::remove_file(&lock));
    }
    let said = String::from_utf8_lossy(&output.stderr);
    if locked && has_failed && lockfile_refused(&said) {
        return Ok(Run {
            found: vec![stale_lockfile(root, &lock)],
            ..Run::default()
        });
    }
    let mut run = Run::default();
    run.read(
        root,
        &workspace.root,
        &output,
        untested.as_ref().map(|_| &lacking),
    );
    if let Some(output) = &untested {
        run.read(root, &workspace.root, output, None);
    }
    let has_error = !run.errors.is_empty();
    run.trouble = trouble::of(&output, has_error || untested.is_some(), online).or_else(|| {
        let output = untested.as_ref()?;
        trouble::of(output, has_error, online)
    });
    let is_clean_without_tests = !has_error
        && run.trouble.is_none()
        && untested
            .as_ref()
            .is_some_and(|output| output.status.success());
    if is_clean_without_tests {
        lacking.excuse_every_test();
    }
    if has_failed {
        run.compiled.refuse(packages, lacking);
        run.compiled.add_stopped_tests(packages, &said);
        if run.compiled.needs_proof() {
            let folder = workspace
                .build_directory
                .as_ref()
                .unwrap_or(&workspace.target);
            let folders: Vec<PathBuf> = std::iter::once(folder.clone()).chain(target).collect();
            run.compiled.prove(&workspace.root, &folders, started);
        }
    }
    let compiled = &run.compiled;
    run.offered.retain(|offer| {
        let target = offer.tests_may_need.as_ref();
        !target.is_some_and(|target| compiled.misses_the_tests_of(target))
    });
    run.compiled.set_text_apart(package_of, || {
        packages
            .iter()
            .flat_map(|package| &package.targets)
            .map(|target| target.src_path.clone())
            .collect()
    });
    if has_failed && !is_clean_without_tests {
        run.failure = untested
            .filter(|output| !output.status.success())
            .or(Some(output));
    }
    Ok(run)
}

fn package_of(file: &Path) -> Option<PathBuf> {
    Some(manifest_of(file)?.parent()?.to_path_buf())
}

pub(crate) fn available() -> bool {
    program("RASP_CARGO", "cargo").is_some()
}

const FIX_PASSES: usize = 4;

struct Edit {
    packages: BTreeSet<String>,
    names: Vec<String>,
}

type Edits = BTreeMap<String, Edit>;
type Digests = HashMap<String, u128>;
type Left = BTreeMap<String, std::io::Error>;

#[derive(Default)]
struct Applied {
    done: Edits,
    left: Left,
}

pub(crate) fn fix(root: &Path, files: &[PathBuf], online: bool) -> Fixed {
    let mut result = Fixed::default();
    let Some(cargo) = program("RASP_CARGO", "cargo") else {
        return result;
    };
    let mut by_manifest: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for file in files {
        if let Some(manifest) = manifest_of(&canonical(file)) {
            let of_package = by_manifest.entry(canonical(&manifest)).or_default();
            of_package.push(file.clone());
        }
    }
    let mut checked = Vec::new();
    for workspace in workspaces(&cargo, files).0 {
        let own: Vec<PathBuf> = workspace
            .packages
            .iter()
            .map(|package| package.manifest_path.clone())
            .chain([workspace.root.join("Cargo.toml")])
            .filter_map(|manifest| by_manifest.remove(&canonical(&manifest)))
            .flatten()
            .collect();
        let offered = (!own.is_empty())
            .then(|| check(&cargo, root, &workspace, &own, online))
            .transpose()
            .unwrap_or_else(|error| {
                result.fail(error);
                None
            });
        checked.push((workspace, own, offered));
    }
    let held = held(&checked);
    let mut shared = held_by_several(&held);
    shared.extend(linked_to_several(files, &checked, &held));
    let mut fixed = BTreeSet::new();
    let mut left = Left::new();
    for (workspace, own, offered) in checked {
        let Some(offered) = offered else {
            continue;
        };
        let wanted = own
            .iter()
            .filter(|file| !shared.contains(&canonical(file)))
            .map(|file| crate::engine::relative(root, file))
            .collect();
        let check = || check(&cargo, root, &workspace, &own, online);
        let outcome = (&mut fixed, &mut left);
        if let Err(error) = fix_workspace(root, &workspace, offered, &check, wanted, outcome) {
            result.fail(error);
        }
    }
    fixed.retain(|path| !left.contains_key(path));
    result.files = fixed.len();
    for (path, error) in left {
        result.fail(Unsaved::new(&root.join(path), error));
    }
    result
}

fn linked_to_several(
    files: &[PathBuf],
    checked: &[(Workspace, Vec<PathBuf>, Option<Checked>)],
    held: &[BTreeSet<PathBuf>],
) -> Vec<PathBuf> {
    let homes = |file: &Path| {
        let at_home = |own: &[PathBuf]| own.iter().any(|path| path == file);
        let real = canonical(file);
        let mut homes: BTreeSet<Option<usize>> = checked
            .iter()
            .enumerate()
            .filter(|(index, (_, own, _))| {
                at_home(own) || held.get(*index).is_some_and(|held| held.contains(&real))
            })
            .map(|(index, _)| Some(index))
            .collect();
        if homes.is_empty() && manifest_of(&real).is_some() {
            _ = homes.insert(None);
        }
        homes
    };
    rasp_write::names_of_linked(files.iter().map(PathBuf::as_path))
        .into_iter()
        .filter(|names| {
            let homes: BTreeSet<_> = names.iter().flat_map(|name| homes(name)).collect();
            homes.len() > 1
        })
        .flatten()
        .map(canonical)
        .collect()
}

type Twins = BTreeMap<String, Vec<String>>;

fn twins<'a>(root: &Path, files: impl Iterator<Item = &'a String>) -> Twins {
    let files: Vec<PathBuf> = files.map(|path| root.join(path)).collect();
    let mut twins = Twins::new();
    for names in rasp_write::names_of_linked(files.iter().map(PathBuf::as_path)) {
        let mut names: Vec<String> = names
            .into_iter()
            .map(|name| crate::engine::relative(root, name))
            .collect();
        names.sort();
        twins.extend(names.iter().map(|name| (name.clone(), names.clone())));
    }
    twins
}

fn package_id(workspace: &Workspace, file: &Path) -> Option<String> {
    let manifest = canonical(&manifest_of(file)?);
    let package = workspace
        .packages
        .iter()
        .find(|package| canonical(&package.manifest_path) == manifest)?;
    Some(package.id.clone())
}

type Checked = (Digests, Run);

fn check(
    cargo: &Path,
    root: &Path,
    workspace: &Workspace,
    own: &[PathBuf],
    online: bool,
) -> Result<Checked> {
    let before = own
        .iter()
        .filter_map(|file| {
            let digest = XxHash3_128::oneshot(&rasp_write::read(file).ok()?);
            Some((crate::engine::relative(root, file), digest))
        })
        .collect();
    Ok((before, clippy(cargo, root, workspace, online)?))
}

fn held(checked: &[(Workspace, Vec<PathBuf>, Option<Checked>)]) -> Vec<BTreeSet<PathBuf>> {
    if checked.len() < 2 {
        return Vec::new();
    }
    let of_workspace = |(workspace, _, offered): &(Workspace, _, Option<Checked>)| {
        let mut own: BTreeSet<PathBuf> = workspace
            .packages
            .iter()
            .flat_map(|package| {
                package.targets.iter().flat_map(|target| {
                    super::rust_modules::may_hold(&target.src_path, package.folder())
                })
            })
            .collect();
        for (_, artifact) in offered.iter().flat_map(|(_, run)| &run.artifacts) {
            let listed = super::rust_modules::listed_by_rustc(artifact, &workspace.root);
            own.extend(listed.into_iter().flatten());
        }
        own
    };
    checked.iter().map(of_workspace).collect()
}

fn held_by_several(held: &[BTreeSet<PathBuf>]) -> BTreeSet<PathBuf> {
    let mut shared = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for file in held.iter().flatten() {
        if !seen.insert(file) {
            _ = shared.insert(file.clone());
        }
    }
    shared
}

fn fix_workspace(
    root: &Path,
    workspace: &Workspace,
    (mut before, mut offered): Checked,
    check: &dyn Fn() -> Result<Checked>,
    mut wanted: BTreeSet<String>,
    (fixed, left): (&mut BTreeSet<String>, &mut Left),
) -> Result<()> {
    let mut known = (offered.broken.clone(), offered.unchecked(workspace));
    let twins = twins(root, before.keys());
    for _ in 0..FIX_PASSES {
        let applied = apply(root, (workspace, &twins), &wanted, &before, offered);
        left.extend(applied.left);
        wanted.retain(|path| !left.contains_key(path));
        let mut edits = applied.done;
        (before, offered) = loop {
            if edits.is_empty() {
                return Ok(());
            }
            let (read, run) = match check() {
                Ok(checked) => checked,
                Err(error) => {
                    undo(root, edits.into_keys(), left);
                    return Err(error);
                }
            };
            if let Some(output) = &run.failure
                && !run.has_started()
            {
                undo(root, edits.into_keys(), left);
                bail!(
                    "cargo clippy failed in {}: {}",
                    workspace.root.display(),
                    super::reason_from(output, "error")
                );
            }
            let new = (&run.broken - &known.0, &run.unchecked(workspace) - &known.1);
            let guilty = if new.0.is_empty() && new.1.is_empty() {
                unverified(root, workspace, &run, &edits)
            } else {
                culprits(&edits, &new)
            };
            if guilty.is_empty() {
                break (read, run);
            }
            let taken_back;
            (taken_back, edits) = edits
                .into_iter()
                .partition(|(path, _)| guilty.contains(path));
            for name in taken_back.values().flat_map(|edit| &edit.names) {
                _ = wanted.remove(name);
            }
            undo(root, taken_back.into_keys(), left);
        };
        known = (offered.broken.clone(), offered.unchecked(workspace));
        for path in edits.keys() {
            crate::write::keep(&root.join(path));
        }
        fixed.extend(
            edits
                .into_values()
                .filter_map(|edit| edit.names.into_iter().next()),
        );
    }
    Ok(())
}

fn unverified(root: &Path, workspace: &Workspace, run: &Run, edits: &Edits) -> Vec<String> {
    if run.failure.is_none() {
        return Vec::new();
    }
    let holders = Holders::of(workspace, run);
    edits
        .iter()
        .filter(|(_, edit)| {
            let mut names = edit.names.iter();
            names.any(|name| !holders.missed(&root.join(name)).is_empty())
        })
        .map(|(path, _)| path.clone())
        .collect()
}

fn undo(root: &Path, edits: impl Iterator<Item = String>, left: &mut Left) {
    for path in edits {
        if let Err(error) = crate::write::take_back(&root.join(&path)) {
            let error = std::io::Error::other(format!(
                "clippy did not confirm that the crate still compiles, and {}: {error}",
                crate::write::NOT_TAKEN_BACK
            ));
            drop(left.insert(path, error));
        }
    }
}

type Broke = (BTreeSet<(String, String)>, BTreeSet<String>);

fn culprits(edits: &Edits, (broken, unchecked): &Broke) -> Vec<String> {
    let of = |guilty: &dyn Fn(&Edit) -> bool| -> Vec<String> {
        edits
            .iter()
            .filter(|(_, edit)| guilty(edit))
            .map(|(path, _)| path.clone())
            .collect()
    };
    let by_file = of(&|edit| broken.iter().any(|(_, at)| edit.names.contains(at)));
    if !by_file.is_empty() {
        return by_file;
    }
    let by_package = of(&|edit| {
        !unchecked.is_disjoint(&edit.packages)
            || broken.iter().any(|(at, _)| edit.packages.contains(at))
    });
    if !by_package.is_empty() {
        return by_package;
    }
    of(&|_| true)
}

fn apply(
    root: &Path,
    (workspace, twins): (&Workspace, &Twins),
    wanted: &BTreeSet<String>,
    read: &Digests,
    fixes: Run,
) -> Applied {
    let mut by_file: BTreeMap<String, (String, Vec<rustfix::Suggestion>)> = BTreeMap::new();
    for Offer {
        package,
        suggestion,
        ..
    } in fixes.offered
    {
        if fixes.broken.iter().any(|(at, _)| *at == package) {
            continue;
        }
        let paths: BTreeSet<String> = suggestion
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .map(|replacement| told_path(root, &workspace.root, &replacement.snippet.file_name))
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
        let names = twins
            .get(&path)
            .cloned()
            .unwrap_or_else(|| vec![path.clone()]);
        if names.iter().any(|name| applied.done.contains_key(name)) {
            continue;
        }
        let Some(digest) = read.get(&path) else {
            continue;
        };
        let file = root.join(&path);
        let saved = std::fs::read_to_string(&file).and_then(|before| {
            if XxHash3_128::oneshot(before.as_bytes()) != *digest {
                return Err(crate::write::changed());
            }
            let mut code = rustfix::CodeFix::new(&before);
            for suggestion in suggestions.iter().rev() {
                drop(code.apply(suggestion));
            }
            let after = code.finish().map_err(std::io::Error::other)?;
            let is_changed = after != before;
            if is_changed {
                crate::write::try_out(&file, &before, &after)?;
            }
            Ok(is_changed)
        });
        match saved {
            Ok(false) => {}
            Ok(true) => {
                let twins = names.iter().filter(|name| **name != path);
                let packages = twins
                    .filter_map(|name| package_id(workspace, &root.join(name)))
                    .chain([package])
                    .collect();
                drop(applied.done.insert(path, Edit { packages, names }));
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
    let mut packages: BTreeMap<PathBuf, Vec<&PathBuf>> = BTreeMap::new();
    let mut known: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    let mut outside = Vec::new();
    for file in files {
        let Some(folder) = file.parent() else {
            continue;
        };
        let manifest = known
            .entry(folder)
            .or_insert_with(|| manifest_of(file).map(|manifest| canonical(&manifest)));
        match manifest {
            Some(manifest) => packages.entry(manifest.clone()).or_default().push(file),
            None => outside.push(file),
        }
    }
    let (workspaces, broken) = workspaces(&cargo, files);
    let mut told: Vec<(String, PathBuf)> = Vec::new();
    for (manifest, error) in broken {
        let sources = packages.remove(&canonical(&manifest)).unwrap_or_default();
        let path = crate::engine::relative(root, &manifest);
        let folder = manifest.parent().map_or_default(Path::to_path_buf);
        let reason = format!("{error:#}");
        let said = error
            .downcast_ref::<Refused>()
            .map_or(&reason, |refused| &refused.said);
        let trouble = trouble::of_manifest(said, &reason, manifest, online);
        if let Trouble::Failed(reason) = trouble {
            linted.unlinted.extend(paths(root, &sources));
            let is_told = told
                .iter()
                .any(|(said, above)| *said == reason && folder.starts_with(above));
            if !is_told {
                told.push((reason.clone(), folder));
                linted.failed.push(clippy_failure(path, reason));
            }
        } else {
            settle(root, trouble, &path, &sources, &mut linted);
        }
    }
    for workspace in workspaces {
        let sources: Vec<&PathBuf> = workspace
            .packages
            .iter()
            .map(|package| package.manifest_path.clone())
            .chain([workspace.root.join("Cargo.toml")])
            .filter_map(|manifest| packages.remove(&canonical(&manifest)))
            .flatten()
            .collect();
        if !sources.is_empty() {
            lint_workspace(
                &cargo,
                root,
                &workspace,
                (&sources, &mut outside),
                online,
                &mut linted,
            );
        }
    }
    for path in packages.values().flat_map(|files| paths(root, files)) {
        linted.skipped.push(Skipped::new(&path, trouble::UNLISTED));
    }
    linted.skipped.extend(outside_a_package(root, &outside));
    let mut seen = BTreeSet::new();
    linted.found.retain(|item| {
        let place = (item.path.clone(), item.line, item.column);
        seen.insert((place, item.rule.clone(), item.message.clone()))
    });
    Ok(linted)
}

fn paths(root: &Path, files: &[&PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect()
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
            paths(root, sources)
                .iter()
                .map(|path| Skipped::new(path, why)),
        );
        return;
    }
    linted
        .failed
        .push(clippy_failure(manifest.to_owned(), trouble.reason()));
}

fn settle_paths(root: &Path, files: &[&PathBuf], wanted: &BTreeSet<String>, run: &mut Run) {
    let found = run.found.iter_mut().map(|item| &mut item.path);
    let errors = run.errors.iter_mut().map(|error| &mut error.path);
    let mut unknown: Vec<&mut String> = found
        .chain(errors)
        .filter(|path| !wanted.contains(*path))
        .collect();
    if unknown.is_empty() {
        return;
    }
    let real_root = canonical(root);
    let links: HashMap<String, String> = files
        .iter()
        .map(|file| {
            let real = crate::engine::relative(&real_root, &canonical(file));
            (real, crate::engine::relative(root, file))
        })
        .collect();
    for path in &mut unknown {
        if let Some(link) = links.get(*path) {
            link.clone_into(path);
        }
    }
}

const fn clippy_failure(path: String, reason: String) -> FileFailure {
    FileFailure {
        tool: "clippy",
        path,
        reason,
    }
}

const NOT_NAMED: &str = "cargo clippy stopped before it reached every file and named no error";

fn lint_workspace(
    cargo: &Path,
    root: &Path,
    workspace: &Workspace,
    (sources, outside): (&[&PathBuf], &mut Vec<&PathBuf>),
    online: bool,
    linted: &mut Linted,
) {
    let manifest = crate::engine::relative(root, &workspace.root.join("Cargo.toml"));
    let mut run = match clippy(cargo, root, workspace, online) {
        Ok(run) => run,
        Err(error) => {
            linted
                .failed
                .push(clippy_failure(manifest, format!("{error:#}")));
            linted.unlinted.extend(paths(root, sources));
            return;
        }
    };
    let asked: Vec<&PathBuf> = sources.iter().chain(&*outside).copied().collect();
    let wanted: BTreeSet<String> = paths(root, &asked).into_iter().collect();
    settle_paths(root, &asked, &wanted, &mut run);
    let trouble = run.trouble.take().map(|trouble| {
        let manifests = sources.iter().filter_map(|file| manifest_of(file));
        trouble.of_every(manifests)
    });
    let left = if trouble
        .as_ref()
        .is_some_and(|trouble| trouble.waiting_for().is_some())
    {
        Vec::new()
    } else {
        not_reached(root, workspace, sources, &run)
    };
    let mut failures = BTreeMap::new();
    match trouble {
        Some(Trouble::Crashed(reason)) => {
            let path = crashed_package(workspace, &run)
                .map(|package| crate::engine::relative(root, &package.manifest_path));
            drop(failures.insert(path.unwrap_or(manifest), reason));
            blame(
                root,
                workspace,
                &run,
                (sources, &wanted, &left),
                &mut failures,
                linted,
            );
        }
        Some(trouble) => settle(root, trouble, &manifest, sources, linted),
        None => blame(
            root,
            workspace,
            &run,
            (sources, &wanted, &left),
            &mut failures,
            linted,
        ),
    }
    tell_the_rest(root, &run, sources, &wanted, &failures);
    linted.failed.extend(
        failures
            .into_iter()
            .map(|(path, reason)| clippy_failure(path, reason)),
    );
    linted
        .skipped
        .extend(left.into_iter().map(|left| left.file));
    outside.retain(|file| {
        let path = crate::engine::relative(root, file);
        !run.compiled.has(file) && !run.found.iter().any(|item| item.path == path)
    });
    linted.found.extend(
        run.found
            .into_iter()
            .filter(|item| item.rule == "cargo/lockfile" || wanted.contains(&item.path)),
    );
}

struct Unread<'a> {
    source: &'a Path,
    file: Skipped,
    why: &'static str,
}

fn not_reached<'a>(
    root: &Path,
    workspace: &Workspace,
    sources: &[&'a PathBuf],
    run: &Run,
) -> Vec<Unread<'a>> {
    let is_stale = run.is_stale();
    let mut holders = None;
    let mut left = Vec::new();
    for source in sources {
        let mut why = if is_stale {
            NOT_REACHED
        } else if let Some(why) = run.compiled.why_not(source) {
            why
        } else {
            continue;
        };
        let path = crate::engine::relative(root, source);
        let is_told = |item: &Found| {
            item.path == path && (item.severity == Severity::Error || why != NO_TESTS)
        };
        if run.found.iter().any(is_told) {
            continue;
        }
        if why == NOT_REACHED
            && !is_stale
            && !holders
                .get_or_insert_with(|| Holders::of(workspace, run))
                .may_miss(source, run)
        {
            why = NO_TARGET;
        }
        left.push(Unread {
            source,
            file: Skipped::new(&path, why),
            why,
        });
    }
    left
}

fn blame(
    root: &Path,
    workspace: &Workspace,
    run: &Run,
    (sources, wanted, left): (&[&PathBuf], &BTreeSet<String>, &[Unread<'_>]),
    failures: &mut BTreeMap<String, String>,
    linted: &mut Linted,
) {
    let own: BTreeSet<PathBuf> = sources
        .iter()
        .filter_map(|file| manifest_of(file))
        .map(|manifest| canonical(&manifest))
        .collect();
    let is_own =
        |error: &CrateError| error.place.is_none() && own.contains(&canonical(&error.manifest));
    for error in run.errors.iter().filter(|error| is_own(error)) {
        _ = failures
            .entry(error.path.clone())
            .or_insert_with(|| error.text.clone());
    }
    if run.is_stale() {
        return;
    }
    let missed = |left: &&Unread<'_>| ![NO_TARGET, NO_HARNESS, AS_TEXT].contains(&left.why);
    let mut missed = left.iter().filter(missed).peekable();
    if missed.peek().is_none() {
        return;
    }
    let holders = Holders::of(workspace, run);
    let sections = run.failure.as_ref().map_or_else(Vec::new, |output| {
        trouble::sections(&String::from_utf8_lossy(&output.stderr))
    });
    for left in missed {
        let targets = holders.missed(left.source);
        let package = holders.package(left.source).or_else(|| {
            let holds = |package: &&Package| {
                let mut of_package = package.targets.iter();
                of_package.any(|of_package| {
                    targets
                        .iter()
                        .any(|target| std::ptr::eq(*target, of_package))
                })
            };
            workspace.packages.iter().find(holds)
        });
        let manifest = package.map_or_else(
            || workspace.root.join("Cargo.toml"),
            |package| package.manifest_path.clone(),
        );
        let path = crate::engine::relative(root, &manifest);
        match cause(&holders, run, &sections, package, &targets) {
            Cause::Said(reason) => _ = failures.entry(path).or_insert(reason),
            Cause::Errors(errors) => {
                let told: Vec<&CrateError> = errors
                    .iter()
                    .copied()
                    .filter(|error| wanted.contains(&error.path) || is_own(error))
                    .collect();
                if let Some(error) = told.first() {
                    linted.behind.push(Behind {
                        failure: clippy_failure(path, error.reason()),
                        rules: told
                            .iter()
                            .map(|error| (error.rule.clone(), error.path.clone()))
                            .collect(),
                    });
                } else if let Some(error) = errors.first() {
                    _ = failures.entry(path).or_insert_with(|| error.reason());
                }
            }
        }
    }
    linted
        .behind
        .retain(|behind| !failures.contains_key(&behind.failure.path));
}

enum Cause<'a> {
    Errors(Vec<&'a CrateError>),
    Said(String),
}

fn needed_by<'a>(workspace: &'a Workspace, package: Option<&'a Package>) -> Vec<&'a str> {
    let mut names: Vec<&str> = package
        .map(|package| package.name.as_str())
        .into_iter()
        .collect();
    let mut at = 0;
    while let Some(name) = names.get(at).copied() {
        at += 1;
        let of_name = workspace.packages.iter().filter(|other| other.name == name);
        for dependency in of_name.flat_map(|package| &package.dependencies) {
            if !names.contains(&dependency.name.as_str()) {
                names.push(&dependency.name);
            }
        }
    }
    names
}

fn errors_of<'a>(run: &'a Run, targets: &[&Target]) -> Vec<&'a CrateError> {
    run.errors
        .iter()
        .filter(|error| targets.iter().any(|target| target.src_path == error.target))
        .collect()
}

fn cause<'a>(
    holders: &Holders<'_>,
    run: &'a Run,
    sections: &[String],
    package: Option<&Package>,
    targets: &[&Target],
) -> Cause<'a> {
    let workspace = holders.workspace;
    let names = needed_by(workspace, package);
    let of = |is_wanted: &dyn Fn(&Package, &Target) -> bool| -> Vec<&'a CrateError> {
        let wanted: Vec<&Target> = workspace
            .packages
            .iter()
            .flat_map(|package| package.targets.iter().map(move |target| (package, target)))
            .filter(|(package, target)| is_wanted(package, target))
            .map(|(_, target)| target)
            .collect();
        errors_of(run, &wanted)
    };
    let is_own = |other: &Package| package.is_some_and(|package| package.id == other.id);
    let comes_first = |target: &Target| target.is_library() || target.is(&["custom-build"]);
    let from_outside = || -> Vec<&'a CrateError> {
        let is_member =
            |error: &&CrateError| holders.members.contains_key(&canonical(&error.manifest));
        let errors = run.errors.iter();
        errors.filter(|error| !is_member(error)).collect()
    };
    let known: [&dyn Fn() -> Vec<&'a CrateError>; 3] = [
        &|| errors_of(run, targets),
        &|| of(&|other, target| is_own(other) && comes_first(target)),
        &|| of(&|other, target| names.contains(&&*other.name) && comes_first(target)),
    ];
    if let Some(errors) = known
        .iter()
        .map(|errors| errors())
        .find(|errors| !errors.is_empty())
    {
        return Cause::Errors(errors);
    }
    let about = trouble::first_about(sections, names.iter().copied());
    if let Some(section) = about.filter(|section| trouble::is_no_lint(section)) {
        return Cause::Said(trouble::told(section));
    }
    let outside = from_outside();
    if !outside.is_empty() {
        return Cause::Errors(outside);
    }
    let of_package = of(&|other, _| is_own(other));
    if !of_package.is_empty() {
        return Cause::Errors(of_package);
    }
    if !run.errors.is_empty() {
        return Cause::Errors(run.errors.iter().collect());
    }
    Cause::Said(
        about
            .or_else(|| sections.first())
            .map_or_else(|| NOT_NAMED.to_owned(), |section| trouble::told(section)),
    )
}

fn crashed_package<'a>(workspace: &'a Workspace, run: &Run) -> Option<&'a Package> {
    let output = run.failure.as_ref()?;
    let sections = trouble::sections(&String::from_utf8_lossy(&output.stderr));
    let crashed: Vec<String> = sections
        .into_iter()
        .filter(|section| trouble::is_no_lint(section))
        .collect();
    workspace.packages.iter().find(|package| {
        trouble::first_about(&crashed, std::iter::once(package.name.as_str())).is_some()
    })
}

fn tell_the_rest(
    root: &Path,
    run: &Run,
    sources: &[&PathBuf],
    wanted: &BTreeSet<String>,
    failures: &BTreeMap<String, String>,
) {
    let mut told = BTreeSet::new();
    for error in run.errors.iter().filter(|error| error.place.is_none()) {
        let is_named = failures.values().any(|said| said.contains(&error.text));
        if !is_named && told.insert((&error.path, &error.text)) {
            super::note(format!(
                "clippy also stopped at {}, a package outside this run: {}",
                error.path, error.text
            ));
        }
    }
    if let Some(file) = sources.iter().find(|file| run.compiled.is_untested(file)) {
        super::note(format!(
            "clippy did not lint the test code of {}, because the test harness of Rust cannot be built for its target",
            crate::engine::relative(root, file)
        ));
    }
    let outside = run.errors.iter().find_map(|error| {
        let place = error.place.filter(|_| !wanted.contains(&error.path))?;
        Some((error, place))
    });
    if failures.is_empty()
        && let Some((error, (line, column))) = outside
    {
        super::note(format!(
            "clippy also stopped at {}:{line}:{column}, a file outside this run: {}",
            error.path, error.text
        ));
    }
}

struct Holders<'a> {
    workspace: &'a Workspace,
    members: BTreeMap<PathBuf, &'a Package>,
    missed: Vec<(&'a Target, BTreeSet<PathBuf>)>,
    checked: BTreeSet<PathBuf>,
}

impl<'a> Holders<'a> {
    fn of(workspace: &'a Workspace, run: &Run) -> Self {
        let mut listed: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for (target, artifact) in &run.artifacts {
            if let Some(files) = super::rust_modules::listed_by_rustc(artifact, &workspace.root) {
                listed.entry(canonical(target)).or_default().extend(files);
            }
        }
        let mut missed = Vec::new();
        let mut checked = BTreeSet::new();
        for package in &workspace.packages {
            for target in &package.targets {
                let files = || super::rust_modules::may_hold(&target.src_path, package.folder());
                if run.finished(target) {
                    checked.extend(listed.remove(&target.src_path).unwrap_or_else(files));
                } else if run.expected(package, target) {
                    missed.push((target, files()));
                }
            }
        }
        Self {
            workspace,
            members: workspace
                .packages
                .iter()
                .map(|package| (canonical(&package.manifest_path), package))
                .collect(),
            missed,
            checked,
        }
    }

    fn missed(&self, file: &Path) -> Vec<&'a Target> {
        let Some(manifest) = manifest_of(file).map(|manifest| canonical(&manifest)) else {
            return Vec::new();
        };
        let package = self.members.get(&manifest);
        if package.is_none() && manifest != canonical(&self.workspace.root.join("Cargo.toml")) {
            return Vec::new();
        }
        let file = canonical(file);
        let holders: Vec<&'a Target> = self
            .missed
            .iter()
            .filter(|(_, files)| files.contains(&file))
            .map(|(target, _)| *target)
            .collect();
        if !holders.is_empty() || self.checked.contains(&file) {
            return holders;
        }
        let missed = |target: &&Target| {
            let missed = |(other, _): &(&Target, _)| other.src_path == target.src_path;
            self.missed.iter().any(missed)
        };
        package
            .into_iter()
            .flat_map(|package| nearest(&file, package))
            .filter(missed)
            .collect()
    }

    fn package(&self, file: &Path) -> Option<&'a Package> {
        let manifest = canonical(&manifest_of(file)?);
        self.members.get(&manifest).copied()
    }

    fn may_miss(&self, file: &Path, run: &Run) -> bool {
        let source = canonical(file);
        let is_disabled = |package: &Package| {
            let mut of_file = package
                .targets
                .iter()
                .filter(|target| target.src_path == source)
                .peekable();
            of_file.peek().is_some() && of_file.all(|target| !run.expected(package, target))
        };
        !self.missed(file).is_empty() || self.package(file).is_some_and(|own| !is_disabled(own))
    }
}

fn nearest<'a>(file: &Path, package: &'a Package) -> impl Iterator<Item = &'a Target> {
    let depth = |target: &Target| {
        let dir = target.src_path.parent()?;
        (!target.is(&["custom-build"]) && file.starts_with(dir)).then(|| dir.components().count())
    };
    let deepest = package.targets.iter().filter_map(depth).max();
    package
        .targets
        .iter()
        .filter(move |target| deepest.is_some() && depth(target) == deepest)
}

#[cfg(test)]
mod tests {
    use super::{Platform, lockfile_refused, relative_inside};

    #[test]
    fn a_platform_condition_is_read_as_cargo_reads_it() {
        let platform = Platform {
            triple: "x86_64-unknown-linux-gnu".to_owned(),
            settings: ["unix", "target_os=\"linux\"", "target_env=\"gnu\""]
                .map(str::to_owned)
                .into(),
        };
        for (target, expected) in [
            ("cfg(unix)", true),
            ("cfg(windows)", false),
            ("cfg(target_os = \"linux\")", true),
            ("cfg(target_env = \"musl\")", false),
            ("cfg(not(target_env = \"musl\"))", true),
            ("cfg(all(unix, not(target_os = \"macos\"),))", true),
            ("cfg(any(windows, all(unix, target_env = \"gnu\")))", true),
            ("cfg(any())", false),
            ("cfg(all())", true),
            ("x86_64-unknown-linux-gnu", true),
            ("x86_64-unknown-linux-musl", false),
        ] {
            assert_eq!(platform.meets(target), expected, "{target}");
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
