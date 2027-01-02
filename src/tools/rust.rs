use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use twox_hash::{XxHash3_64, XxHash3_128};

use super::lint_cache::Linted;
use super::missing::Absent;
use super::{Behind, FileFailure, Fixed, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;
use crate::engine::Unsaved;
use crate::skipped::Skipped;
use crate::text::Text;
use compiled::{
    AS_TEXT, Compiled, NO_FEATURES, NO_HARNESS, NO_TARGET, NO_TESTS, NOT_COMPILED, NOT_REACHED,
    NOT_STARTED, Stop, is_foreign,
};
use harness::Lacking;
use trouble::Trouble;
use unconfirmed::Journal;

mod as_text;
mod compiled;
mod conditional;
mod harness;
mod manifest_lints;
mod reach;
mod settings;
mod trouble;
mod unconfirmed;

pub(crate) fn is_rust(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "rs")
}

fn program(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = crate::variables::path(env) {
        return Some(path);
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
        .find(|manifest| rasp_write::is_there(manifest))
}

fn keep_going(cargo: &Path, command: &Command, checkout: Option<&str>) -> Result<Output> {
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
        if let Some(checkout) = checkout {
            _ = again.args(["--", "--cfg", checkout]);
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
    #[serde(default)]
    version: String,
    manifest_path: PathBuf,
    #[serde(default)]
    edition: String,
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
    path: Option<PathBuf>,
    source: Option<String>,
    #[serde(default)]
    req: String,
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
    #[serde(skip)]
    written: PathBuf,
    #[serde(default)]
    test: bool,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Dependency {
    fn known_as(&self) -> &str {
        self.rename.as_ref().unwrap_or(&self.name)
    }

    fn is_used(&self, platform: Option<&Platform>, builds: bool) -> bool {
        let for_the_build = self.kind.as_deref() == Some("build");
        let platform = platform.map(|platform| match &platform.host {
            Some(host) if for_the_build => host,
            _ => platform,
        });
        let here = match (&self.target, platform) {
            (Some(target), Some(platform)) => platform.meets(target),
            _ => true,
        };
        here && (builds || !for_the_build)
    }

    fn is_for_tests(&self) -> bool {
        self.kind.as_deref() == Some("dev")
    }

    fn is(&self, package: &Package) -> bool {
        self.name == package.name
            && self.path.as_deref().map_or_else(
                || self.source.is_none(),
                |folder| canonical(&folder.join("Cargo.toml")) == canonical(&package.manifest_path),
            )
    }

    fn accepts(&self, version: &str) -> bool {
        let wanted = semver::VersionReq::parse(&self.req);
        let version = semver::Version::parse(version);
        wanted.is_ok_and(|wanted| version.is_ok_and(|version| wanted.matches(&version)))
    }

    fn key(&self, packages: &[Package]) -> String {
        packages
            .iter()
            .find(|package| self.is(package))
            .map_or_else(|| self.name.clone(), |package| package.id.clone())
    }
}

fn from_toolchain(program: &Path, online: bool) -> Command {
    let mut command = Command::new(program);
    _ = command
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "never")
        .env("CARGO_TERM_VERBOSE", "false");
    if !online {
        _ = command.env("RUSTUP_AUTO_INSTALL", "0");
    }
    command
}

struct Platform {
    triple: String,
    settings: BTreeSet<String>,
    host: Option<Box<Self>>,
}

impl Platform {
    fn here(root: &Path, online: bool) -> Option<Self> {
        let mut here = Self::told(root, online, None, &[])?;
        let configs = settings::configs(root);
        let target = settings::target(&configs);
        if let Some(target) = &target {
            here = Self {
                host: Some(Box::new(here)),
                ..Self::told(root, online, Some(target), &[])?
            };
        }
        let flags = settings::rust_flags(&configs, |name| here.meets(name));
        if !flags.is_empty() {
            here.settings = Self::told(root, online, target.as_deref(), &flags)?.settings;
        }
        Some(here)
    }

    fn told(root: &Path, online: bool, target: Option<&str>, flags: &[String]) -> Option<Self> {
        let rustc = program("RUSTC", "rustc")?;
        let run = |args: &[&str]| {
            let mut command = from_toolchain(&rustc, online);
            _ = command.args(args).current_dir(root);
            let output = crate::child::unlimited(&mut command);
            let output = output.ok().filter(|output| output.status.success())?;
            String::from_utf8(output.stdout).ok()
        };
        let triple = match target {
            Some(target) => Path::new(target).file_stem()?.to_str()?.to_owned(),
            None => run(&["-vV"])?
                .lines()
                .find_map(|line| line.strip_prefix("host: "))?
                .trim()
                .to_owned(),
        };
        let mut asked = vec!["--print", "cfg"];
        asked.extend(target.into_iter().flat_map(|target| ["--target", target]));
        asked.extend(flags.iter().map(String::as_str));
        Some(Self {
            triple,
            settings: run(&asked)?.lines().map(str::to_owned).collect(),
            host: None,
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
    fn may_hold(&self, target: &Target) -> BTreeSet<PathBuf> {
        let folder = self.manifest_path.parent().unwrap_or(&self.manifest_path);
        super::rust_modules::may_hold(&target.written, folder)
    }

    fn library(&self) -> Option<&str> {
        let library = self.targets.iter().find(|target| target.is_library());
        library.map(|target| &*target.name)
    }

    fn has_a_build_script(&self) -> bool {
        self.targets
            .iter()
            .any(|target| target.is(&["custom-build"]))
    }

    fn unit(&self, target: &Target) -> Unit {
        (self.id.clone(), target.src_path.clone())
    }

    fn builds(&self, target: &Target) -> bool {
        let tested = target.test || !target.is(&["test", "bench"]);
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

    fn is_built_first(&self) -> bool {
        self.is_library() || self.is(&["custom-build"])
    }

    fn told_as(&self, test: bool) -> String {
        if self.is(&["custom-build"]) {
            return "build script".to_owned();
        }
        let named = ["bin", "example", "test", "bench"]
            .into_iter()
            .find(|kind| self.is(&[*kind]))
            .map_or_else(
                || "lib".to_owned(),
                |kind| format!("{kind} \"{}\"", self.name),
            );
        if test { format!("{named} test") } else { named }
    }
}

#[derive(Debug)]
struct Refused {
    said: String,
    reason: String,
    manifest: PathBuf,
    told: Option<String>,
}

impl Refused {
    fn new(output: &Output, asked: &Path) -> Self {
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        let dir = asked.parent().unwrap_or(asked);
        let manifest = |path: &str| {
            Some(crate::engine::without_parents(&dir.join(path)))
                .filter(|path| path.ends_with("Cargo.toml") && path.is_file())
        };
        let placed = said
            .lines()
            .filter_map(|line| line.trim().strip_prefix("--> ")?.rsplitn(3, ':').nth(2))
            .find_map(|told| Some((manifest(told)?, Some(told.to_owned()))));
        let own = canonical(asked);
        let quoted = || {
            said.lines()
                .flat_map(|line| line.split('`').skip(1).step_by(2))
                .filter_map(manifest)
                .find(|path| canonical(path) != own)
        };
        let (manifest, told) = placed
            .or_else(|| Some((quoted()?, None)))
            .unwrap_or_else(|| (asked.to_path_buf(), None));
        Self {
            manifest,
            told,
            reason: super::reason(output),
            said,
        }
    }

    fn shown(&self, root: &Path) -> String {
        let Some(told) = &self.told else {
            return self.reason.clone();
        };
        let shown = crate::engine::relative(root, &self.manifest);
        self.reason
            .replace(&format!(" at {told}:"), &format!(" at {shown}:"))
    }

    fn workspace(&self) -> Option<PathBuf> {
        let mut lines = self.said.lines();
        lines
            .find_map(|line| line.trim().strip_prefix("workspace: "))
            .map(PathBuf::from)
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for Refused {}

fn metadata(cargo: &Path, manifest: &Path, online: bool) -> Result<Workspace> {
    let manifest = std::path::absolute(manifest)?;
    let mut found = metadata_from(cargo, &manifest, online)?;
    let root = canonical(&found.root);
    let configured = |dir: &Path| {
        ["config.toml", "config"]
            .iter()
            .any(|name| rasp_write::is_there(&dir.join(".cargo").join(name)))
    };
    let below_root = canonical(&manifest)
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(&root) && *dir != root)
        .any(configured);
    let is_relative = [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_BUILD_BUILD_DIR",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .any(|folder| Path::new(&folder).is_relative());
    if below_root || is_relative {
        let from_root = metadata_from(cargo, &root.join("Cargo.toml"), online)?;
        found.target = from_root.target;
        found.build_directory = from_root.build_directory;
    }
    Ok(found)
}

fn told_by_cargo(cargo: &Path, manifest: &Path, online: bool) -> Result<Workspace> {
    let mut command = from_toolchain(cargo, online);
    _ = command
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(manifest)
        .current_dir(manifest.parent().unwrap_or(manifest));
    let output = crate::child::output(&mut command, None, Limits::per_file(1))
        .map_err(|error| crate::child::blame(error, "cargo", cargo))?;
    if !output.status.success() {
        return Err(anyhow::Error::new(Refused::new(&output, manifest)));
    }
    serde_json::from_slice(&output.stdout).context("cargo metadata printed invalid JSON")
}

fn behind_a_link(
    cargo: &Path,
    manifest: &Path,
    online: bool,
    error: &anyhow::Error,
) -> Option<Workspace> {
    let root = error.downcast_ref::<Refused>()?.workspace()?;
    let found = told_by_cargo(cargo, &root, online).ok()?;
    let manifest = canonical(manifest);
    found
        .packages
        .iter()
        .any(|package| canonical(&package.manifest_path) == manifest)
        .then_some(found)
}

fn metadata_from(cargo: &Path, manifest: &Path, online: bool) -> Result<Workspace> {
    let mut found = told_by_cargo(cargo, manifest, online)
        .or_else(|error| behind_a_link(cargo, manifest, online, &error).ok_or(error))?;
    for target in found.packages.iter_mut().flat_map(|p| &mut p.targets) {
        let resolved = canonical(&target.src_path);
        target.written = std::mem::replace(&mut target.src_path, resolved);
    }
    harness::add_benches(&mut found.packages);
    take_patches(&mut found);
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
        .then(|| Platform::here(&found.root, online))
        .flatten();
    let joins = gated && joins_build_features(&found.root);
    let enabled = asked_features(&found.packages, platform.as_ref(), |_| joins);
    enable_features(&mut found.packages, &enabled, platform.as_ref());
    Ok(found)
}

fn take_patches(found: &mut Workspace) {
    let patched = settings::patched(&found.root);
    let versions: Vec<(String, String)> = found
        .packages
        .iter()
        .filter(|package| patched.contains(&package.name))
        .map(|package| (package.name.clone(), package.version.clone()))
        .collect();
    if versions.is_empty() {
        return;
    }
    for dep in found.packages.iter_mut().flat_map(|p| &mut p.dependencies) {
        let mut members = versions.iter().filter(|(name, _)| *name == dep.name);
        if members.any(|(_, version)| dep.accepts(version)) {
            dep.source = None;
        }
    }
}

fn joins_build_features(root: &Path) -> bool {
    let manifest: toml::Table = rasp_write::own_text(&root.join("Cargo.toml"))
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default();
    let package = manifest.get("package");
    let workspace = manifest.get("workspace");
    let resolver = [workspace, package]
        .into_iter()
        .find_map(|table| table?.get("resolver")?.as_str());
    let edition = package
        .and_then(|package| package.get("edition"))
        .and_then(|edition| match edition.as_str() {
            Some(edition) => Some(edition),
            None => workspace?.get("package")?.get("edition")?.as_str(),
        });
    resolver.map_or_else(
        || matches!(edition, None | Some("2015" | "2018")),
        |resolver| resolver == "1",
    )
}

type Features = BTreeSet<(String, String)>;

fn asked_features(
    packages: &[Package],
    platform: Option<&Platform>,
    builds: impl Fn(&Package) -> bool,
) -> Features {
    let mut enabled = BTreeSet::new();
    let wanted = |dep: &Dependency| {
        let key = dep.key(packages);
        let features = dep.features.iter();
        features
            .map(|feature| (key.clone(), feature.clone()))
            .collect::<Vec<_>>()
    };
    let mut open: Vec<(String, String)> = Vec::new();
    let mut weak: Vec<(String, String, (String, String))> = Vec::new();
    for package in packages {
        open.push((package.id.clone(), "default".to_owned()));
        open.extend(
            package
                .dependencies
                .iter()
                .filter(|dep| dep.is_used(platform, builds(package)) && !dep.optional)
                .flat_map(wanted),
        );
    }
    loop {
        let Some((id, feature)) = open.pop() else {
            let is_on = |(id, dep, _): &mut (String, String, _)| is_activated(&enabled, id, dep);
            open.extend(weak.extract_if(.., is_on).map(|(.., feature)| feature));
            if open.is_empty() {
                break;
            }
            continue;
        };
        if !enabled.insert((id.clone(), feature.clone())) {
            continue;
        }
        let Some(package) = packages.iter().find(|package| package.id == id) else {
            continue;
        };
        for value in package.features.get(&feature).into_iter().flatten() {
            let (dep, feature) = value
                .split_once('/')
                .map_or((value.as_str(), None), |(dep, feature)| {
                    (dep, Some(feature))
                });
            let known = dep.trim_start_matches("dep:").trim_end_matches('?');
            let named = package.dependencies.iter();
            let declared: Vec<&Dependency> = named
                .filter(|dep| dep.known_as() == known && dep.is_used(platform, builds(package)))
                .collect();
            let is_weak = feature.is_some() && dep.ends_with('?');
            if !is_weak {
                open.push((id.clone(), dep.to_owned()));
                if feature.is_some() || dep.starts_with("dep:") {
                    open.extend(declared.iter().copied().flat_map(wanted));
                }
            }
            for used in declared.iter().filter(|_| feature.is_some()) {
                let asked = (used.key(packages), feature.unwrap_or_default().to_owned());
                if is_weak && declared.iter().all(|dep| dep.optional) {
                    weak.push((id.clone(), known.to_owned(), asked));
                } else {
                    open.push(asked);
                }
            }
        }
    }
    enabled
}

fn is_activated(enabled: &Features, id: &str, dep: &str) -> bool {
    [dep.to_owned(), format!("dep:{dep}")]
        .into_iter()
        .any(|feature| enabled.contains(&(id.to_owned(), feature)))
}

fn enable_features(packages: &mut [Package], enabled: &Features, platform: Option<&Platform>) {
    let of = |key: &str| {
        let own = enabled.iter().filter(move |(id, _)| *id == key);
        own.map(|(_, feature)| feature.clone()).collect::<Vec<_>>()
    };
    let asked: Vec<BTreeSet<String>> = packages
        .iter()
        .map(|package| {
            let is_on = |dep: &&Dependency| {
                dep.is_used(platform, true)
                    && (!dep.optional || is_activated(enabled, &package.id, dep.known_as()))
            };
            let below = package.dependencies.iter().filter(is_on).flat_map(|dep| {
                let features = of(&dep.key(packages)).into_iter();
                features.map(|feature| format!("{}/{feature}", dep.known_as()))
            });
            of(&package.id).into_iter().chain(below).collect()
        })
        .collect();
    for (package, asked) in packages.iter_mut().zip(asked) {
        package.enabled = asked;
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

fn workspaces(cargo: &Path, files: &[PathBuf], online: bool) -> (Vec<Workspace>, Broken) {
    let manifests: BTreeSet<PathBuf> = files.iter().filter_map(|file| manifest_of(file)).collect();
    let mut known = BTreeSet::new();
    let mut workspaces = Vec::new();
    let mut broken = Vec::new();
    for manifest in manifests {
        if known.contains(&canonical(&manifest)) {
            continue;
        }
        match metadata(cargo, &manifest, online) {
            Ok(found) => {
                known.extend(found.packages.iter().map(|p| canonical(&p.manifest_path)));
                _ = known.insert(canonical(&found.root.join("Cargo.toml")));
                if !found.packages.is_empty() {
                    workspaces.push(found);
                }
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
    features: BTreeSet<String>,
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

type Unit = (String, PathBuf);

struct CrateError {
    unit: Unit,
    manifest: PathBuf,
    path: String,
    place: Option<(usize, usize)>,
    rule: String,
    text: String,
    beside: Vec<String>,
    notes: Vec<String>,
    stops: bool,
}

impl CrateError {
    fn order(&self) -> impl Ord + '_ {
        (
            &self.manifest,
            &self.unit,
            &self.path,
            self.place,
            &self.text,
        )
    }

    fn is_outside(&self, wanted: &BTreeSet<String>) -> bool {
        self.stops && self.place.is_some() && !wanted.contains(&self.path)
    }

    fn stopped_at(&self) -> Option<super::Place> {
        let (line, column) = self.place.filter(|_| self.stops)?;
        Some((
            self.rule.as_str().into(),
            self.path.as_str().into(),
            line,
            column,
        ))
    }

    fn reason(&self) -> String {
        let (path, text) = (&self.path, &self.text);
        self.place.map_or_else(
            || format!("{path} has an error that stops it: {text}"),
            |(line, column)| format!("{path}:{line}:{column} has an error that stops it: {text}"),
        )
    }
}

fn without_places(text: &str) -> String {
    text.split_inclusive(char::is_whitespace)
        .filter(|word| {
            let mut numbers = word
                .trim()
                .trim_end_matches(['}', ':', '`', ','])
                .rsplit(':');
            let mut is_number = || {
                numbers
                    .next()
                    .is_some_and(|part| part.parse::<usize>().is_ok())
            };
            !(is_number() && is_number())
        })
        .collect()
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Breakage {
    package: String,
    path: String,
    text: String,
}

struct Offer {
    package: String,
    suggestion: rustfix::Suggestion,
    tests_may_need: Option<PathBuf>,
    imports: Vec<conditional::Import>,
    of: usize,
}

impl Offer {
    fn paths(&self, root: &Path, workspace: &Workspace) -> BTreeSet<String> {
        let solutions = self.suggestion.solutions.iter();
        solutions
            .flat_map(|solution| &solution.replacements)
            .map(|replacement| told_path(root, &workspace.root, &replacement.snippet.file_name))
            .collect()
    }
}

#[derive(Default)]
struct Run {
    found: Vec<Found>,
    included: BTreeMap<String, BTreeSet<PathBuf>>,
    offered: Vec<Offer>,
    broken: BTreeSet<Breakage>,
    errors: Vec<CrateError>,
    built: BTreeSet<(Unit, bool)>,
    features: BTreeMap<Unit, BTreeSet<BTreeSet<String>>>,
    asked: Features,
    platform: Option<Platform>,
    refused: Vec<(String, Option<String>)>,
    artifacts: Vec<(Unit, PathBuf)>,
    compiled: Compiled,
    trouble: Option<Trouble>,
    failure: Option<Output>,
}

impl Run {
    fn errors_in(
        &self,
        package: &Package,
        targets: &[&Target],
    ) -> impl Iterator<Item = &CrateError> {
        self.errors.iter().filter(|error| {
            let (id, source) = &error.unit;
            *id == package.id && targets.iter().any(|target| target.src_path == *source)
        })
    }

    fn finished(&self, package: &Package, target: &Target) -> bool {
        !self.errors_in(package, &[target]).any(|error| error.stops)
            && self.is_done(target, |test| {
                self.has_built(package, target, test) || self.refusals(package, target, test) > 0
            })
            && !self.waits_with_other_features(package, target)
    }

    fn is_done(&self, target: &Target, has: impl Fn(bool) -> bool) -> bool {
        let is_excused = self.compiled.is_excused(&target.src_path);
        if target.is(&["test", "bench", "example"]) {
            has(true) || has(false) || (is_excused && !target.is(&["example"]))
        } else {
            has(false) && (!target.test || has(true) || is_excused)
        }
    }

    fn has_built(&self, package: &Package, target: &Target, test: bool) -> bool {
        self.built.contains(&(package.unit(target), test))
    }

    fn refusals(&self, package: &Package, target: &Target, test: bool) -> usize {
        if self.errors_in(package, &[target]).next().is_none() {
            return 0;
        }
        let told_as = target.told_as(test);
        self.refused
            .iter()
            .filter(|(name, unit)| {
                *name == package.name && unit.as_ref().is_none_or(|unit| *unit == told_as)
            })
            .count()
    }

    fn waits_with_other_features(&self, package: &Package, target: &Target) -> bool {
        if self.failure.is_none() || !target.is_built_first() {
            return false;
        }
        let built = self.features.get(&package.unit(target));
        let builds = built.map_or(0, BTreeSet::len) + self.refusals(package, target, false);
        let is_built = |feature: &String| {
            let mut built = built.into_iter().flatten();
            built.any(|features| features.contains(feature))
        };
        let mut asked = self
            .asked
            .iter()
            .filter(|(id, feature)| *id == package.id && package.features.contains_key(feature));
        builds < 2 && asked.any(|(_, feature)| !is_built(feature))
    }

    fn expected(&self, package: &Package, target: &Target) -> bool {
        package.builds(target) || self.errors_in(package, &[target]).next().is_some()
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
            .filter(|target| !self.finished(package, target) && self.expected(package, target))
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

    fn uses<'a>(&'a self, user: &'a Package) -> impl Iterator<Item = &'a Dependency> {
        let builds = user.has_a_build_script();
        user.dependencies.iter().filter(move |dep| {
            dep.is_used(self.platform.as_ref(), builds)
                && (!dep.optional || is_activated(&self.asked, &user.id, dep.known_as()))
        })
    }

    fn needed<'a>(&'a self, workspace: &'a Workspace, package: Option<&'a Package>) -> Needed<'a> {
        let mut needed = Needed::default();
        needed.names.extend(package.map(|package| &*package.name));
        needed.packages.extend(package);
        let mut at = 0;
        while let Some(user) = needed.packages.get(at).copied() {
            at += 1;
            for dep in self.uses(user) {
                if !needed.names.contains(&&*dep.name) {
                    needed.names.push(&dep.name);
                }
                let used = workspace.packages.iter().find(|used| dep.is(used));
                let is_new =
                    |used: &&Package| !needed.packages.iter().any(|known| known.id == used.id);
                let used = used.filter(is_new);
                needed.packages.extend(used);
            }
        }
        needed
    }

    fn reaches(&self, workspace: &Workspace, from: &Package, asked: &BTreeSet<&str>) -> bool {
        let mut seen = BTreeSet::new();
        let mut open = vec![from];
        while let Some(package) = open.pop() {
            if asked.contains(&*package.id) {
                return true;
            }
            if seen.insert(&package.id) {
                let uses = self.uses(package).filter(|dep| !dep.is_for_tests());
                open.extend(uses.filter_map(|dep| {
                    let mut packages = workspace.packages.iter();
                    packages.find(|used| dep.is(used))
                }));
            }
        }
        false
    }

    fn ways_to(&self, workspace: &Workspace, from: &Package, asked: &BTreeSet<&str>) -> Ways {
        let mut ways = Ways::default();
        for dep in self.uses(from) {
            let mut packages = workspace.packages.iter();
            let used = packages.find(|used| dep.is(used));
            let Some(used) = used.filter(|used| self.reaches(workspace, used, asked)) else {
                continue;
            };
            _ = ways.names.insert(in_code(dep.known_as()));
            if dep.rename.is_none() {
                ways.names.extend(used.library().map(in_code));
            }
            if !dep.is_for_tests() {
                ways.library = from.library().map(in_code);
            }
        }
        ways
    }

    fn doubt_an_empty_answer(&mut self, output: &Output, packages: &[Package]) {
        let is_empty = self.artifacts.is_empty() && self.found.is_empty();
        if !is_empty || self.trouble.is_some() || !output.status.success() {
            return;
        }
        let builds_any = |package: &Package| {
            let mut targets = package.targets.iter();
            targets.any(|target| package.builds(target))
        };
        if packages.iter().any(builds_any) {
            self.trouble = Some(Trouble::Failed("it compiled nothing".to_owned()));
        } else {
            self.compiled.had_nothing_to_do();
        }
    }

    fn has_started(&self) -> bool {
        !self.built.is_empty() || !self.errors.is_empty()
    }

    fn read(
        &mut self,
        root: &Path,
        workspace: &Workspace,
        output: &Output,
        lacking: Option<&Lacking>,
    ) {
        let packages = workspace.packages.iter();
        let members: BTreeSet<&str> = packages.map(|package| &*package.id).collect();
        let mut seen = BTreeSet::new();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Ok(event) = serde_json::from_str::<Event>(line) else {
                continue;
            };
            if event.reason == "compiler-artifact" {
                self.read_artifact(&workspace.root, line, event, &members);
            } else if event.reason == "compiler-message"
                && !lacking.is_some_and(|lacking| lacking.supersedes(&event))
                && let Some(message) = event.message
                && matches!(message.level.as_str(), "error" | "warning")
                && trouble::missing_target(&message).is_none()
            {
                let from = From {
                    line,
                    package: event.package_id,
                    manifest: event.manifest_path,
                    target: event.target.map(|target| canonical(&target.src_path)),
                };
                self.hear(root, &workspace.root, from, message, &mut seen);
            }
        }
    }

    fn read_artifact(
        &mut self,
        workspace: &Path,
        line: &str,
        event: Event,
        members: &BTreeSet<&str>,
    ) {
        if is_foreign(&event.package_id) {
            return;
        }
        let is_member = members.contains(&*event.package_id);
        if is_member {
            self.compiled.add(workspace, line);
        }
        let (Some(target), Some(profile)) = (event.target, event.profile) else {
            return;
        };
        let unit = (event.package_id, canonical(&target.src_path));
        let artifact = event.filenames.into_iter().next();
        self.artifacts
            .extend(artifact.map(|artifact| (unit.clone(), artifact)));
        if !is_member {
            return;
        }
        if !profile.test {
            let built = self.features.entry(unit.clone()).or_default();
            _ = built.insert(event.features);
        }
        _ = self.built.insert((unit, profile.test));
    }

    fn hear(
        &mut self,
        root: &Path,
        workspace: &Path,
        from: From<'_>,
        mut message: Message,
        seen: &mut BTreeSet<(String, usize, usize, String)>,
    ) {
        message.point_where_it_is_shown();
        let path = message.primary().map_or_else(
            || crate::engine::relative(root, &from.manifest),
            |span| told_path(root, workspace, &span.file_name),
        );
        if message.level == "error" && !message.is_a_summary() {
            self.record_error((root, workspace), &from, &path, &message);
        }
        if Path::new(&path).extension() != Some("rs".as_ref())
            && let Some(target) = &from.target
        {
            let by = self.included.entry(path.clone()).or_default();
            _ = by.insert(target.clone());
        }
        let told = message.rendered.as_deref().unwrap_or(from.line);
        let told = message.primary().map_or_else(
            || told.to_owned(),
            |span| told.replace(&span.file_name, &path),
        );
        let (line, column) = message
            .primary()
            .map_or((0, 0), |span| (span.line_start, span.column_start));
        if seen.insert((path.clone(), line, column, told)) {
            self.record(root, from, path, &message);
        }
    }

    fn record_error(
        &mut self,
        (root, workspace): (&Path, &Path),
        from: &From<'_>,
        path: &str,
        message: &Message,
    ) {
        let (primary, stops) = (message.primary(), message.stops_the_crate());
        self.compiled
            .stop_at(from.line, if stops { Stop::Error } else { Stop::Lint });
        if primary.is_none() && !stops {
            return;
        }
        if stops {
            _ = self.broken.insert(Breakage {
                package: from.package.clone(),
                path: path.to_owned(),
                text: without_places(&message.text),
            });
        }
        if let Some(target) = &from.target {
            self.errors.push(CrateError {
                unit: (from.package.clone(), target.clone()),
                manifest: from.manifest.clone(),
                path: path.to_owned(),
                place: primary.map(|span| (span.line_start, span.column_start)),
                rule: message.rule(),
                text: message.text.clone(),
                beside: message
                    .children
                    .iter()
                    .flat_map(|note| &note.spans)
                    .chain(&message.spans)
                    .map(|span| told_path(root, workspace, &span.file_name))
                    .collect(),
                notes: message
                    .children
                    .iter()
                    .map(|note| note.message.clone())
                    .collect(),
                stops,
            });
        }
    }

    fn has_error(&self) -> bool {
        let mut found = self.found.iter();
        !self.errors.is_empty() || found.any(|item| item.severity == Severity::Error)
    }

    fn record(&mut self, root: &Path, from: From<'_>, path: String, message: &Message) {
        if message.is_a_summary() || (message.primary().is_none() && message.stops_the_crate()) {
            return;
        }
        let (start, end) = message.primary().map_or(((1, 1), (1, 1)), |span| {
            (
                (span.line_start, span.column_start),
                (span.line_end, span.column_end),
            )
        });
        let mut has_fix = false;
        if let Ok(Suggested { message: told }) = serde_json::from_str(from.line)
            && let Some(suggestion) = rustfix::collect_suggestions(
                &told,
                &HashSet::<String>::new(),
                rustfix::Filter::MachineApplicableOnly,
            )
            && !(message.code().starts_with("unused")
                && rasp_write::read_disk_to_string(root.join(&path)).is_ok_and(|text| {
                    conditional::may_need(&text, message.code(), &message.text, &suggestion)
                }))
        {
            has_fix = true;
            let imports = (message.code() == "unused_imports")
                .then(|| conditional::imported(&message.text).collect());
            self.offered.push(Offer {
                package: from.package,
                suggestion,
                tests_may_need: from.target.filter(|_| message.code().starts_with("unused")),
                imports: imports.unwrap_or_default(),
                of: self.found.len(),
            });
        }
        self.found.push(Found {
            rule: message.rule().into(),
            severity: if message.level == "error" {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: path.into(),
            line: start.0,
            column: start.1,
            end_line: end.0,
            end_column: end.1,
            message: Text::from(&message.text),
            fixes: Vec::new(),
            has_fix,
        });
    }

    fn keep_imports_of_other_systems(&mut self, packages: &[Package]) {
        let mut unread: HashMap<String, Vec<String>> = HashMap::new();
        let compiled = &self.compiled;
        let found = &mut self.found;
        self.offered.retain(|offer| {
            if offer.imports.is_empty() {
                return true;
            }
            let texts = unread.entry(offer.package.clone()).or_insert_with(|| {
                let own = packages
                    .iter()
                    .filter(|package| package.id == offer.package);
                own.flat_map(|package| {
                    let targets = package.targets.iter();
                    targets.flat_map(|target| package.may_hold(target))
                })
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter(|file| !compiled.has(file))
                .filter_map(|file| rasp_write::read_disk_to_string(file).ok())
                .collect()
            });
            let is_needed = texts
                .iter()
                .any(|text| conditional::may_reach(text, &offer.imports));
            if is_needed && let Some(item) = found.get_mut(offer.of) {
                item.has_fix = false;
            }
            !is_needed
        });
    }

    fn read_manifest_lints(&mut self, root: &Path, workspace: &Workspace, stderr: &str) {
        for told in manifest_lints::told(stderr) {
            let manifest = canonical(&workspace.root.join(told.path));
            let path = told_path(root, &workspace.root, told.path);
            let packages = workspace.packages.iter();
            let targets = packages
                .filter(|package| canonical(&package.manifest_path) == manifest)
                .flat_map(|package| &package.targets)
                .map(|target| target.src_path.clone());
            self.included
                .entry(path.clone())
                .or_default()
                .extend(targets);
            self.found.push(Found {
                rule: told.rule.into(),
                severity: if told.is_error {
                    Severity::Error
                } else {
                    Severity::Warn
                },
                path: path.into(),
                line: told.line,
                column: told.column,
                end_line: told.line,
                end_column: told.column,
                message: told.message.into(),
                fixes: Vec::new(),
                has_fix: false,
            });
        }
    }
}

#[derive(Default)]
struct Needed<'a> {
    names: Vec<&'a str>,
    packages: Vec<&'a Package>,
}

fn refused(stderr: &str) -> Vec<(String, Option<String>)> {
    let mut found = Vec::new();
    let mut last = None;
    for line in stderr.lines() {
        if let Some((package, unit)) = refused_unit(line) {
            let is_told = unit.is_none() || line.contains(" due to ");
            found.extend(std::mem::replace(
                &mut last,
                is_told.then_some((package, unit)),
            ));
        } else if line.contains("process didn't exit successfully")
            && !line.ends_with("(exit status: 1)")
            && !line.ends_with("(exit code: 1)")
        {
            last = None;
        } else if line.contains("error") {
            found.extend(last.take());
        }
    }
    found.extend(last);
    found
}

fn refused_unit(line: &str) -> Option<(String, Option<String>)> {
    let (_, unit) = line.split_once("could not compile `")?;
    let (package, unit) = unit.split_once('`')?;
    let unit = unit
        .strip_prefix(" (")
        .and_then(|unit| unit.split_once(')'))
        .map(|(unit, _)| unit.to_owned());
    Some((package.to_owned(), unit))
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
    #[serde(default)]
    spans: Vec<Span>,
}

impl Message {
    fn is_a_summary(&self) -> bool {
        self.text.starts_with("aborting due to ")
            || self.text.ends_with(" warning emitted")
            || self.text.ends_with(" warnings emitted")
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
        self.level == "error"
            && (self.code() == "rustc" || (compile_error(self.code()) && !self.is_a_lint()))
    }

    fn is_a_lint(&self) -> bool {
        let names_a_lint = |note: &Note| {
            let text = note.message.as_str();
            text == "the lint level is defined here"
                || text.starts_with("requested on the command line with `-")
                || (text.starts_with("`-") && text.contains("` implied by `-"))
                || (text.starts_with("`#[") && text.ends_with(" on by default"))
                || text.contains("/rust-2024/unsafe-op-in-unsafe-fn.html")
        };
        self.code() == "E0170" || self.children.iter().any(names_a_lint)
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
    let mut command = Command::new("git");
    _ = command
        .args(["check-ignore", "-q"])
        .arg(path)
        .current_dir(root);
    crate::child::unlimited(&mut command).is_ok_and(|output| output.status.success())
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

fn checkout_in_shared_target(workspace: &Workspace) -> Option<String> {
    std::iter::once(&workspace.target)
        .chain(&workspace.build_directory)
        .any(|folder| relative_inside(&workspace.root, folder).is_none())
        .then(|| {
            let root = canonical(&workspace.root);
            let mark = XxHash3_64::oneshot(root.as_os_str().as_encoded_bytes());
            format!("rasp_checkout=\"{mark:016x}\"")
        })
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
        rule: "cargo/lockfile".into(),
        severity: Severity::Error,
        path: crate::engine::relative(root, lock).into(),
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message: "Cargo.lock is out of date with Cargo.toml, so rasp did not lint this workspace; run `cargo update --workspace` here and commit the lockfile".into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

pub(super) fn stops_the_build(rule: &str) -> bool {
    rule.strip_prefix("rustc/")
        .is_some_and(|code| code == "rustc" || compile_error(code))
}

pub(super) fn waits_for_the_build(reason: &str) -> bool {
    [
        NOT_COMPILED,
        NOT_REACHED,
        NO_TESTS,
        NO_FEATURES,
        NOT_STARTED,
    ]
    .contains(&reason)
}

fn compile_error(code: &str) -> bool {
    code.strip_prefix('E')
        .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

const NO_LOCK: &str = "no Cargo.lock";

const READ_SETTINGS: &str = "rasp_reads_clippy_toml";

const EVERYTHING: [&str; 2] = ["--workspace", "--all-targets"];

fn may_write_lock(workspace: &Path) -> Result<()> {
    if crate::child::stops_whole_projects() {
        bail!(
            "{} has no Cargo.lock, and clippy would write one: run `cargo generate-lockfile` once",
            workspace.display()
        );
    }
    Ok(())
}

fn build_folders(workspace: &Workspace, target: Option<PathBuf>) -> Vec<PathBuf> {
    let folder = workspace.build_directory.as_ref();
    let folder = folder.unwrap_or(&workspace.target).clone();
    std::iter::once(folder).chain(target).collect()
}

fn with_settings(
    workspace: &Workspace,
    command: &Command,
    checkout: Option<&str>,
) -> Result<Output> {
    let cargo = Path::new(command.get_program());
    let output = keep_going(cargo, command, checkout)?;
    let said = String::from_utf8_lossy(&output.stdout);
    if !settings::missed_by_clippy(workspace, &said) && !settings::missed_by_cargo(workspace, &said)
    {
        return Ok(output);
    }
    let mark = checkout.map_or_else(
        || READ_SETTINGS.to_owned(),
        |checkout| checkout.replace("rasp_checkout", READ_SETTINGS),
    );
    keep_going(cargo, command, Some(&mark))
}

fn clippy(cargo: &Path, root: &Path, workspace: &Workspace, online: bool) -> Result<Run> {
    let lock = workspace.root.join("Cargo.lock");
    let had_lock = lock.is_file() && rasp_crash::kept(NO_LOCK, &lock).is_none();
    let is_kept = !ignored(root, &lock);
    let made_by_cargo = (!had_lock && is_kept)
        .then(|| {
            may_write_lock(&workspace.root)?;
            Ok::<_, anyhow::Error>(crate::child::Leftover::of_a_child(&lock))
        })
        .transpose()?;
    if !had_lock {
        rasp_crash::keep(NO_LOCK, &lock, String::new());
    }
    let locked = had_lock && is_kept;
    let target = private_target(root, &workspace.root, &workspace.target);
    let command = |selection: &[&str]| {
        let mut command = from_toolchain(cargo, online);
        _ = command
            .arg("clippy")
            .args(selection)
            .arg("--message-format=json")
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
    let checkout = checkout_in_shared_target(workspace);
    let checkout = checkout.as_deref();
    let output = with_settings(workspace, &command(&EVERYTHING), checkout)?;
    let has_failed = !output.status.success();
    let no_target = trouble::no_target(&output);
    let mut lacking = if has_failed && no_target.is_none() {
        Lacking::of(&String::from_utf8_lossy(&output.stdout), packages)
    } else {
        Lacking::default()
    };
    let untested = (!lacking.is_empty())
        .then(|| keep_going(cargo, &command(&harness::selection(packages)), checkout))
        .transpose()?;
    crate::cache::passing::take_away(&lock, || drop(made_by_cargo));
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
        workspace,
        &output,
        untested.as_ref().map(|_| &lacking),
    );
    if let Some(output) = &untested {
        run.read(root, workspace, output, None);
    }
    run.errors.sort_by(|a, b| a.order().cmp(&b.order()));
    run.read_manifest_lints(root, workspace, &said);
    let has_error = run.has_error();
    run.trouble = no_target
        .or_else(|| trouble::of(&output, has_error || untested.is_some(), online))
        .or_else(|| trouble::of(untested.as_ref()?, has_error, online));
    run.doubt_an_empty_answer(&output, packages);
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
            let folders = build_folders(workspace, target);
            run.compiled.prove(&workspace.root, &folders, started);
        }
    }
    let compiled = &run.compiled;
    run.offered.retain(|offer| {
        let target = offer.tests_may_need.as_ref();
        !target.is_some_and(|target| compiled.misses_the_tests_of(target))
    });
    run.keep_imports_of_other_systems(packages);
    run.compiled.set_text_apart(package_of, || {
        packages
            .iter()
            .flat_map(|package| &package.targets)
            .map(|target| target.src_path.clone())
            .collect()
    });
    if has_failed {
        run.refused = std::iter::once(&output)
            .chain(&untested)
            .flat_map(|output| refused(&String::from_utf8_lossy(&output.stderr)))
            .collect();
    }
    if has_failed && !is_clean_without_tests {
        run.platform = packages
            .iter()
            .flat_map(|package| &package.dependencies)
            .any(|dep| dep.target.is_some())
            .then(|| Platform::here(&workspace.root, online))
            .flatten();
        run.asked = asked_features(packages, run.platform.as_ref(), Package::has_a_build_script);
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

const BREAKS: &str = "the project no longer compiled with the fixes of clippy";

const NOT_CONFIRMED: &str = "cargo clippy stopped before it checked the fixes";

struct Edit {
    packages: BTreeSet<String>,
    names: Vec<String>,
    problems: usize,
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
    for workspace in workspaces(&cargo, files, online).0 {
        let own: Vec<PathBuf> = workspace
            .packages
            .iter()
            .map(|package| package.manifest_path.clone())
            .chain([workspace.root.join("Cargo.toml")])
            .filter_map(|manifest| by_manifest.remove(&canonical(&manifest)))
            .flatten()
            .collect();
        if !own.is_empty() {
            take_out_unconfirmed(root, &workspace, &mut result);
        }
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
    let mut fixed = BTreeMap::new();
    let mut left = Left::new();
    let mut notes: Vec<String> = left_to_several(root, &checked, &shared)
        .into_iter()
        .collect();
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
        let outcome = (&mut fixed, &mut left, &mut notes);
        if let Err(error) = fix_workspace(root, &workspace, offered, &check, wanted, outcome) {
            result.fail(error);
        }
    }
    fixed.retain(|path, _| !left.contains_key(path));
    let saves = fixed.into_iter().map(|(path, problems)| super::Save {
        path: root.join(path),
        before: 0,
        problems,
    });
    result.saves.extend(saves);
    for note in notes {
        result.note(note);
    }
    for (path, error) in left {
        result.fail(Unsaved::new(&root.join(path), error));
    }
    result
}

fn take_out_unconfirmed(root: &Path, workspace: &Workspace, result: &mut Fixed) {
    let restored = unconfirmed::restore(root, workspace);
    let shown = |path: &Path| crate::engine::relative(root, path);
    for path in &restored.files {
        result.note(format!(
            "rasp took its fix out of {}, because an earlier run was stopped before clippy confirmed it",
            shown(path)
        ));
    }
    for path in &restored.changed {
        result.note(format!(
            "{} changed after a run of rasp was stopped while clippy checked a fix in it, so it was left alone; check that it still compiles",
            shown(path)
        ));
    }
    for (path, error) in restored.failed {
        let error = std::io::Error::new(
            error.kind(),
            format!("clippy did not confirm its fix, and it could not be taken out: {error}"),
        );
        result.fail(Unsaved::new(&path, error));
    }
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
            let digest = XxHash3_128::oneshot(&rasp_write::own_file(file)?);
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
            .flat_map(|package| package.targets.iter().map(move |target| (package, target)))
            .flat_map(|(package, target)| package.may_hold(target))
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

fn left_to_several(
    root: &Path,
    checked: &[(Workspace, Vec<PathBuf>, Option<Checked>)],
    shared: &BTreeSet<PathBuf>,
) -> Option<String> {
    let mut left = BTreeSet::new();
    for (workspace, own, offered) in checked {
        let own: BTreeSet<String> = own
            .iter()
            .filter(|file| shared.contains(&canonical(file)))
            .map(|file| crate::engine::relative(root, file))
            .collect();
        let offers = offered.iter().flat_map(|(_, run)| &run.offered);
        let paths = offers.flat_map(|offer| offer.paths(root, workspace));
        left.extend(paths.filter(|path| own.contains(path)));
    }
    let first = left.first()?;
    Some(if left.len() == 1 {
        format!("{first} was not fixed, because more than one Cargo workspace compiles it")
    } else {
        let others = crate::style::plural(left.len() - 1, "other file");
        format!(
            "{first} and {others} were not fixed, because more than one Cargo workspace compiles them"
        )
    })
}

fn fix_workspace(
    root: &Path,
    workspace: &Workspace,
    (mut before, mut offered): Checked,
    check: &dyn Fn() -> Result<Checked>,
    mut wanted: BTreeSet<String>,
    (fixed, left, notes): (&mut BTreeMap<String, usize>, &mut Left, &mut Vec<String>),
) -> Result<()> {
    let mut known = (offered.broken.clone(), offered.unchecked(workspace));
    let twins = twins(root, before.keys());
    let mut journal = Journal::of(root, workspace);
    for _ in 0..FIX_PASSES {
        let sources = (workspace, &twins);
        let applied = apply(root, sources, &wanted, (&before, &offered), &mut journal);
        left.extend(applied.left);
        wanted.retain(|path| !left.contains_key(path));
        let mut edits = applied.done;
        if rasp_write::is_previewing() {
            count(edits, fixed);
            return Ok(());
        }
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
            let (guilty, why) = if new.0.is_empty() && new.1.is_empty() {
                (unverified(root, workspace, &run, &edits), NOT_CONFIRMED)
            } else {
                (culprits(&edits, &new), BREAKS)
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
                notes.push(format!("{name} was not fixed, because {why}"));
            }
            undo(root, taken_back.into_keys(), left);
        };
        known = (offered.broken.clone(), offered.unchecked(workspace));
        journal.close();
        for path in edits.keys() {
            crate::write::keep(&root.join(path));
        }
        for edit in edits.values() {
            if let Some(name) = edit.names.first() {
                let before = fixed.get(name).copied().unwrap_or_default();
                super::keep_saved(&root.join(name), before + edit.problems);
            }
        }
        count(edits, fixed);
    }
    Ok(())
}

fn count(edits: Edits, fixed: &mut BTreeMap<String, usize>) {
    for edit in edits.into_values() {
        if let Some(name) = edit.names.into_iter().next() {
            *fixed.entry(name).or_default() += edit.problems;
        }
    }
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

type Broke = (BTreeSet<Breakage>, BTreeSet<String>);

fn culprits(edits: &Edits, (broken, unchecked): &Broke) -> Vec<String> {
    let of = |guilty: &dyn Fn(&Edit) -> bool| -> Vec<String> {
        edits
            .iter()
            .filter(|(_, edit)| guilty(edit))
            .map(|(path, _)| path.clone())
            .collect()
    };
    let by_file = of(&|edit| broken.iter().any(|new| edit.names.contains(&new.path)));
    if !by_file.is_empty() {
        return by_file;
    }
    let by_package = of(&|edit| {
        broken
            .iter()
            .any(|new| edit.packages.contains(&new.package))
    });
    if !by_package.is_empty() {
        return by_package;
    }
    let by_unchecked = of(&|edit| !unchecked.is_disjoint(&edit.packages));
    if !by_unchecked.is_empty() {
        return by_unchecked;
    }
    of(&|_| true)
}

fn apply(
    root: &Path,
    (workspace, twins): (&Workspace, &Twins),
    wanted: &BTreeSet<String>,
    (read, fixes): (&Digests, &Run),
    journal: &mut Journal,
) -> Applied {
    let mut by_file: BTreeMap<String, (String, Vec<rustfix::Suggestion>)> = BTreeMap::new();
    let holders = (!fixes.broken.is_empty()).then(|| Holders::of(workspace, fixes));
    let is_read = |path: &str| {
        holders
            .as_ref()
            .is_none_or(|holders| holders.missed(&root.join(path)).is_empty())
    };
    for offer in &fixes.offered {
        let Offer {
            package,
            suggestion,
            ..
        } = offer;
        let is_broken = fixes.broken.iter().any(|known| known.package == *package);
        let paths = offer.paths(root, workspace);
        if paths.len() > 1 {
            continue;
        }
        for path in paths {
            if !wanted.contains(&path) || (is_broken && !is_read(&path)) {
                continue;
            }
            let (_, offered) = by_file
                .entry(path)
                .or_insert_with(|| (package.clone(), Vec::new()));
            if !offered.contains(suggestion) {
                offered.push(suggestion.clone());
            }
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
        let saved = rasp_write::read_to_string(&file).and_then(|before| {
            if XxHash3_128::oneshot(before.as_bytes()) != *digest {
                return Err(crate::write::changed());
            }
            let mut code = rustfix::CodeFix::new(&before);
            let applied = suggestions.iter().rev();
            let problems = applied
                .filter(|suggestion| code.apply(suggestion).is_ok())
                .count();
            let after = code.finish().map_err(std::io::Error::other)?;
            if after == before {
                return Ok(0);
            }
            let content = crate::keep::Change::Content;
            for name in &names {
                let name = root.join(name);
                if let Some(keep) = crate::keep::refused(&name, &before, &after, content) {
                    crate::keep::note_left(&name, keep);
                    return Ok(0);
                }
            }
            journal.note(&file, &before, &after)?;
            crate::write::try_out(&file, &before, &after)?;
            Ok(problems.max(1))
        });
        match saved {
            Ok(0) => {}
            Ok(problems) => {
                let twins = names.iter().filter(|name| **name != path);
                let packages = twins
                    .filter_map(|name| package_id(workspace, &root.join(name)))
                    .chain([package])
                    .collect();
                drop(applied.done.insert(
                    path,
                    Edit {
                        packages,
                        names,
                        problems,
                    },
                ));
            }
            Err(error) => drop(applied.left.insert(path, error)),
        }
    }
    applied
}

struct Asked<'a> {
    file: &'a Path,
    path: String,
    real: PathBuf,
    is_in_a_package: bool,
}

struct AllAsked<'a> {
    files: Vec<Asked<'a>>,
    paths: BTreeSet<String>,
}

impl<'a> AllAsked<'a> {
    fn of(root: &Path, files: &'a [PathBuf], manifests: &HashMap<&Path, Option<PathBuf>>) -> Self {
        let files: Vec<&'a PathBuf> = files.iter().collect();
        let files = crate::engine::spread(&files, |&file| Asked {
            file,
            path: crate::engine::relative(root, file),
            real: canonical(file),
            is_in_a_package: file
                .parent()
                .and_then(|folder| manifests.get(folder))
                .is_some_and(Option::is_some),
        });
        let paths = files.iter().map(|file| file.path.clone()).collect();
        Self { files, paths }
    }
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
    let (workspaces, broken) = workspaces(&cargo, files, online);
    let mut told: Vec<(String, PathBuf)> = Vec::new();
    let mut seen = HashSet::new();
    for (manifest, error) in broken {
        let sources = packages.remove(&canonical(&manifest)).unwrap_or_default();
        let path = crate::engine::relative(root, &manifest);
        let folder = manifest.parent().map_or_default(Path::to_path_buf);
        let refused = error.downcast_ref::<Refused>();
        let reason = refused.map_or_else(|| format!("{error:#}"), |refused| refused.shown(root));
        let said = refused.map_or(&reason, |refused| &refused.said);
        let blamed = refused.map_or_else(|| manifest.clone(), |refused| refused.manifest.clone());
        let trouble = trouble::of_manifest(said, &reason, manifest, online);
        if let Trouble::Failed(reason) = trouble {
            linted.unlinted.extend(paths(root, &sources));
            let is_told = told
                .iter()
                .any(|(said, above)| *said == reason && folder.starts_with(above));
            if !is_told && seen.insert(canonical(&blamed)) {
                told.push((reason.clone(), folder));
                let path = crate::engine::relative(root, &blamed);
                linted.failed.push(clippy_failure(path, reason));
            }
        } else {
            settle(root, trouble, &path, &sources, &mut linted);
        }
    }
    let mut read = BTreeSet::new();
    let asked = LazyCell::new(|| AllAsked::of(root, files, &known));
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
            let left = unconfirmed::left(root, &workspace).into_iter();
            linted.failed.extend(left.map(|path| {
                let path = crate::engine::relative(root, &path);
                clippy_failure(path, unconfirmed::LEFT.to_owned())
            }));
            lint_workspace(
                &cargo,
                root,
                &workspace,
                (&sources, &asked, &mut read),
                online,
                &mut linted,
            );
        }
    }
    for (manifest, files) in packages {
        if is_a_package(&manifest) {
            let paths = paths(root, &files);
            let skipped = paths.iter();
            linted
                .skipped
                .extend(skipped.map(|path| Skipped::new(path, trouble::UNLISTED)));
        } else {
            outside.extend(files);
        }
    }
    linted.skipped.extend(outside_a_package(root, &outside));
    linted.skipped.retain(|file| !read.contains(&file.path));
    linted.found = once(linted.found);
    Ok(linted)
}

fn paths(root: &Path, files: &[&PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect()
}

fn is_a_package(manifest: &Path) -> bool {
    let text = rasp_write::own_text(manifest).unwrap_or_default();
    toml::from_str::<toml::Table>(&text).map_or(true, |table| table.contains_key("package"))
}

pub(super) fn in_package(file: &Path) -> bool {
    manifest_of(file).is_some()
}

pub(super) fn in_template(file: &Path) -> bool {
    let is_template = |text: &str| text.contains("{{");
    manifest_of(file)
        .and_then(|manifest| rasp_write::own_text(&manifest))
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
            .push(Absent::part_of_rust(program, what, &install, files));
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

fn settle_paths(root: &Path, asked: &AllAsked<'_>, run: &mut Run) {
    let is_unknown = |path: &str| !asked.paths.contains(path);
    if !run.found.iter().any(|item| is_unknown(&item.path))
        && !run.errors.iter().any(|error| is_unknown(&error.path))
    {
        return;
    }
    let real_root = canonical(root);
    let links: HashMap<String, &String> = asked
        .files
        .iter()
        .map(|file| {
            let real = crate::engine::relative(&real_root, &file.real);
            (real, &file.path)
        })
        .collect();
    for item in &mut run.found {
        if is_unknown(&item.path)
            && let Some(link) = links.get(item.path.as_str())
        {
            item.path = (*link).into();
        }
    }
    for error in &mut run.errors {
        if is_unknown(&error.path)
            && let Some(link) = links.get(error.path.as_str())
        {
            (*link).clone_into(&mut error.path);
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
    (sources, asked, read): (&[&PathBuf], &AllAsked<'_>, &mut BTreeSet<String>),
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
    let wanted = &asked.paths;
    settle_paths(root, asked, &mut run);
    if settings::denies_warnings(&settings::configs(&workspace.root)) {
        for item in &mut run.found {
            item.severity = Severity::Error;
        }
    }
    linted
        .stopped
        .extend(run.errors.iter().filter_map(CrateError::stopped_at));
    let trouble = run.trouble.take().map(|trouble| {
        let manifests = sources.iter().filter_map(|file| manifest_of(file));
        trouble.of_every(manifests)
    });
    let holders = (!run.is_stale() && run.failure.is_some()).then(|| Holders::of(workspace, &run));
    let users = BrokenUsers::of(root, workspace, &run, sources, wanted);
    let mut left = if trouble
        .as_ref()
        .is_some_and(|trouble| trouble.waiting_for().is_some())
    {
        Vec::new()
    } else {
        not_reached(root, holders.as_ref(), sources, &run)
    };
    let mut failures = BTreeMap::new();
    match trouble {
        Some(Trouble::Crashed(reason)) => {
            let path = crashed_package(workspace, &run)
                .map(|package| crate::engine::relative(root, &package.manifest_path));
            drop(failures.insert(path.unwrap_or(manifest), reason));
            blame(
                root,
                holders.as_ref(),
                &run,
                (sources, wanted, &users, &left),
                &mut failures,
                linted,
            );
        }
        Some(trouble @ Trouble::NoTarget(_)) => {
            let is_waiting = |unread: &Unread<'_>| ![NO_TARGET, AS_TEXT].contains(&unread.why);
            let (waiting, others): (Vec<_>, Vec<_>) = left.into_iter().partition(is_waiting);
            let files: Vec<PathBuf> = if waiting.is_empty() {
                sources.iter().map(|file| (*file).clone()).collect()
            } else {
                waiting.iter().map(|unread| unread.source.into()).collect()
            };
            left = others;
            if !files.is_empty() {
                settle(
                    root,
                    trouble,
                    &manifest,
                    &files.iter().collect::<Vec<_>>(),
                    linted,
                );
            }
        }
        Some(trouble) => settle(root, trouble, &manifest, sources, linted),
        None => blame(
            root,
            holders.as_ref(),
            &run,
            (sources, wanted, &users, &left),
            &mut failures,
            linted,
        ),
    }
    let denied = denied_in_generated_code(root, workspace, &run, sources);
    for (path, reason) in users.failures.into_iter().chain(denied) {
        _ = failures.entry(path).or_insert(reason);
    }
    tell_the_rest(root, &run, sources, (wanted, &users.shown), &failures);
    linted.failed.extend(
        failures
            .into_iter()
            .map(|(path, reason)| clippy_failure(path, reason)),
    );
    linted
        .skipped
        .extend(left.into_iter().map(|left| left.file));
    let found: HashSet<&str> = run.found.iter().map(|item| &*item.path).collect();
    read.extend(asked.files.iter().filter_map(|file| {
        let is_compiled = run.compiled.has(&file.real);
        let is_whole = || {
            let why = run.compiled.why_not(file.file);
            holders
                .as_ref()
                .map_or(why, |holders| holders.why_not(file.file, why))
                .is_none()
        };
        let is_read = (is_compiled && is_whole())
            || (!file.is_in_a_package && (is_compiled || found.contains(&*file.path)));
        is_read.then(|| file.path.clone())
    }));
    let included = included_by(root, workspace, asked, run.included);
    linted.found.extend(run.found.into_iter().filter(|item| {
        item.rule == "cargo/lockfile"
            || wanted.contains(item.path.as_str())
            || included.contains(item.path.as_str())
            || users.shown.contains(&item.place())
    }));
}

const OLDEST_EDITION: &str = "2015";
const OF_THE_TOOLCHAIN: [&str; 2] = ["rustc/E0554", "rustc/E0635"];

#[derive(Default)]
struct Ways {
    names: BTreeSet<String>,
    library: Option<String>,
}

impl Ways {
    fn files(
        &self,
        package: &Package,
        target: &Target,
        broken: impl Iterator<Item = PathBuf>,
    ) -> BTreeSet<PathBuf> {
        let library = package
            .library()
            .filter(|_| !target.is_library())
            .map(in_code);
        let uses_the_library = library
            .as_ref()
            .filter(|name| self.library.as_ref() == Some(*name));
        let mut files: BTreeSet<PathBuf> = package
            .may_hold(target)
            .iter()
            .map(|file| canonical(file))
            .collect();
        files.extend(broken);
        let wanted = self.names.iter().chain(uses_the_library);
        let wanted = wanted.map(String::as_str).collect();
        let reached = |files: &BTreeSet<PathBuf>, target: &Target, library: Option<&str>| {
            reach::reached(files, &canonical(&target.src_path), library, &wanted)
        };
        let mut scripts = package
            .targets
            .iter()
            .filter(|other| other.is(&["custom-build"]) && !target.is(&["custom-build"]));
        let is_written_with_it = scripts.any(|script| {
            let files = package
                .may_hold(script)
                .iter()
                .map(|file| canonical(file))
                .collect();
            !reached(&files, script, None).is_empty()
        });
        if is_written_with_it || package.edition == OLDEST_EDITION {
            return files;
        }
        reached(&files, target, library.as_deref())
    }

    fn are_told_by(&self, error: &CrateError) -> bool {
        let is_before =
            |text: &str| text.ends_with(|sign: char| sign.is_alphanumeric() || sign == '_');
        let mut texts = error.notes.iter().chain([&error.text]);
        texts.any(|text| {
            self.names.iter().any(|name| {
                text.contains(&format!("`{name}`"))
                    || text
                        .match_indices(&format!("{name}::"))
                        .any(|(at, _)| !is_before(text.get(..at).unwrap_or_default()))
            })
        })
    }
}

fn in_code(name: &str) -> String {
    name.replace('-', "_")
}

#[derive(Default)]
struct BrokenUsers {
    shown: BTreeSet<super::Place>,
    failures: BTreeMap<String, String>,
}

impl BrokenUsers {
    fn of(
        root: &Path,
        workspace: &Workspace,
        run: &Run,
        sources: &[&PathBuf],
        wanted: &BTreeSet<String>,
    ) -> Self {
        let mut users = Self::default();
        let is_outside = |error: &&CrateError| {
            error.stops
                && !wanted.contains(&error.path)
                && !OF_THE_TOOLCHAIN.contains(&&*error.rule)
        };
        let mut errors = run.errors.iter().filter(is_outside).peekable();
        if run.failure.is_none() || errors.peek().is_none() {
            return users;
        }
        let asked = ids_of(workspace, sources);
        let real_root = canonical(root);
        let built = built_in(workspace);
        let mut ways: BTreeMap<&str, Ways> = BTreeMap::new();
        let mut files: BTreeMap<&Unit, BTreeSet<PathBuf>> = BTreeMap::new();
        for error in errors {
            let (id, source) = &error.unit;
            let mut packages = workspace.packages.iter();
            let Some(package) = packages.find(|package| package.id == *id) else {
                continue;
            };
            let mut targets = package.targets.iter();
            let Some(target) = targets.find(|target| target.src_path == *source) else {
                continue;
            };
            let ways = ways
                .entry(id)
                .or_insert_with(|| run.ways_to(workspace, package, &asked));
            if ways.names.is_empty() {
                continue;
            }
            let path = root.join(&error.path);
            let file = canonical(&path);
            let is_source =
                file.starts_with(&real_root) && !built.iter().any(|dir| file.starts_with(dir));
            let files = files.entry(&error.unit).or_insert_with(|| {
                let errors = run.errors.iter().filter(|other| other.unit == error.unit);
                let placed = errors.filter(|other| other.place.is_some());
                let broken = placed.map(|other| canonical(&root.join(&other.path)));
                ways.files(package, target, broken)
            });
            let is_user = if is_source && error.place.is_some() {
                files.contains(&file)
                    || ways.are_told_by(error)
                    || error.beside.iter().any(|file| wanted.contains(file))
            } else {
                !files.is_empty()
            };
            let manifest = &package.manifest_path;
            if !is_user
                || crate::skipped::is_excluded(manifest)
                || crate::skipped::is_excluded(&path)
            {
                continue;
            }
            if let Some(place) = error.stopped_at().filter(|_| is_source) {
                _ = users.shown.insert(place);
            } else if !asked.contains(&**id) {
                let reason = error
                    .place
                    .map_or_else(|| error.text.clone(), |_| error.reason());
                let path = crate::engine::relative(root, manifest);
                _ = users.failures.entry(path).or_insert(reason);
            }
        }
        users
    }

    fn shows(&self, error: &CrateError) -> bool {
        let place = error.stopped_at();
        place.is_some_and(|place| self.shown.contains(&place))
    }
}

fn ids_of<'a>(workspace: &'a Workspace, sources: &[&PathBuf]) -> BTreeSet<&'a str> {
    let manifests: BTreeSet<PathBuf> = sources
        .iter()
        .filter_map(|file| manifest_of(file))
        .map(|manifest| canonical(&manifest))
        .collect();
    workspace
        .packages
        .iter()
        .filter(|package| manifests.contains(&canonical(&package.manifest_path)))
        .map(|package| &*package.id)
        .collect()
}

fn denied_in_generated_code(
    root: &Path,
    workspace: &Workspace,
    run: &Run,
    sources: &[&PathBuf],
) -> BTreeMap<String, String> {
    let mut denied = run.errors.iter().filter(|error| !error.stops).peekable();
    if run.failure.is_none() || denied.peek().is_none() {
        return BTreeMap::new();
    }
    let asked = ids_of(workspace, sources);
    let real_root = canonical(root);
    let built = built_in(workspace);
    let is_ignored = |path: &str| {
        crate::hooks::git::ignored(root, &[path]).is_ok_and(|ignored| !ignored.is_empty())
    };
    let is_generated = |error: &&CrateError| {
        let file = canonical(&root.join(&error.path));
        !file.starts_with(&real_root)
            || built.iter().any(|dir| file.starts_with(dir))
            || is_ignored(&error.path)
    };
    denied
        .filter(|error| asked.contains(&*error.unit.0))
        .filter(is_generated)
        .map(|error| {
            let manifest = crate::engine::relative(root, &error.manifest);
            (manifest, error.reason())
        })
        .collect()
}

fn built_in(workspace: &Workspace) -> Vec<PathBuf> {
    std::iter::once(&workspace.target)
        .chain(&workspace.build_directory)
        .map(|dir| canonical(dir))
        .collect()
}

fn included_by(
    root: &Path,
    workspace: &Workspace,
    asked: &AllAsked<'_>,
    mut included: BTreeMap<String, BTreeSet<PathBuf>>,
) -> BTreeSet<String> {
    if included.is_empty() {
        return BTreeSet::new();
    }
    let real_root = canonical(root);
    let built = built_in(workspace);
    included.retain(|path, _| {
        let file = canonical(&root.join(path));
        file.starts_with(&real_root) && !built.iter().any(|built| file.starts_with(built))
    });
    let asked: BTreeSet<PathBuf> = asked.files.iter().map(|file| file.real.clone()).collect();
    included
        .into_iter()
        .filter(|(path, by)| !by.is_disjoint(&asked) && !ignored(root, Path::new(path)))
        .map(|(path, _)| path)
        .collect()
}

fn once(found: Vec<Found>) -> Vec<Found> {
    let mut places = HashMap::new();
    let mut kept: Vec<Found> = Vec::new();
    for item in found {
        let place = (item.path.clone(), item.line, item.column);
        let at = (place, item.rule.clone(), item.message.clone());
        let first = *places.entry(at).or_insert(kept.len());
        if let Some(first) = kept.get_mut(first) {
            if item.severity == Severity::Error {
                first.severity = Severity::Error;
            }
        } else {
            kept.push(item);
        }
    }
    kept
}

struct Unread<'a> {
    source: &'a Path,
    file: Skipped,
    why: &'static str,
}

fn not_reached<'a>(
    root: &Path,
    holders: Option<&Holders<'_>>,
    sources: &[&'a PathBuf],
    run: &Run,
) -> Vec<Unread<'a>> {
    let is_stale = run.is_stale();
    let mut left = Vec::new();
    for source in sources {
        let why = if is_stale {
            Some(NOT_REACHED)
        } else {
            let why = run.compiled.why_not(source);
            holders.map_or(why, |holders| holders.why_not(source, why))
        };
        let Some(why) = why else {
            continue;
        };
        let path = crate::engine::relative(root, source);
        let is_told = |item: &Found| {
            item.path == path
                && (item.severity == Severity::Error || ![NO_TESTS, NO_FEATURES].contains(&why))
        };
        if run.found.iter().any(is_told) {
            continue;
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
    holders: Option<&Holders<'_>>,
    run: &Run,
    (sources, wanted, users, left): (&[&PathBuf], &BTreeSet<String>, &BrokenUsers, &[Unread<'_>]),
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
    let Some(holders) = holders else {
        return;
    };
    let missed = |left: &&Unread<'_>| ![NO_TARGET, NO_HARNESS, AS_TEXT].contains(&left.why);
    let missed = left.iter().filter(missed).map(|left| left.source);
    let sections = run.failure.as_ref().map_or_else(Vec::new, |output| {
        trouble::sections(&String::from_utf8_lossy(&output.stderr))
    });
    let mut asked: Vec<(&Path, Vec<Held<'_>>)> = missed
        .map(|source| (source, holders.missed(source)))
        .collect();
    if run.errors.iter().any(|error| error.is_outside(wanted)) {
        asked.extend(sources.iter().filter_map(|source| {
            let why = run.compiled.why_not(source);
            if holders.why_not(source, why).is_some() {
                return None;
            }
            let mut targets = holders.missed(source);
            targets.retain(|(package, target)| {
                run.errors_in(package, &[target])
                    .any(|error| error.is_outside(wanted))
            });
            (!targets.is_empty()).then_some((source.as_path(), targets))
        }));
    }
    for (source, targets) in asked {
        let own = holders.package(source).filter(|own| {
            targets.is_empty() || targets.iter().any(|(package, _)| package.id == own.id)
        });
        let package = own.or_else(|| targets.first().map(|(package, _)| *package));
        let manifest = package.map_or_else(
            || holders.workspace.root.join("Cargo.toml"),
            |package| package.manifest_path.clone(),
        );
        let path = crate::engine::relative(root, &manifest);
        match cause(holders, run, &sections, package, &targets) {
            Cause::Said(reason) => _ = failures.entry(path).or_insert(reason),
            Cause::Errors(errors) => {
                let told: Vec<&CrateError> = errors
                    .iter()
                    .copied()
                    .filter(|error| {
                        wanted.contains(&error.path) || users.shows(error) || is_own(error)
                    })
                    .collect();
                if told.iter().any(|error| error.stopped_at().is_some()) {
                    continue;
                }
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

fn cause<'a>(
    holders: &Holders<'_>,
    run: &'a Run,
    sections: &[String],
    package: Option<&Package>,
    targets: &[Held<'_>],
) -> Cause<'a> {
    let workspace = holders.workspace;
    let needed = run.needed(workspace, package);
    let of = |packages: &[&Package], is_wanted: &dyn Fn(&Target) -> bool| -> Vec<&'a CrateError> {
        packages
            .iter()
            .flat_map(|package| {
                let targets: Vec<&Target> = package
                    .targets
                    .iter()
                    .filter(|target| is_wanted(target))
                    .collect();
                run.errors_in(package, &targets).collect::<Vec<_>>()
            })
            .collect()
    };
    let own = package.as_slice();
    let from_outside = || -> Vec<&'a CrateError> {
        let is_member =
            |error: &&CrateError| holders.members.contains_key(&canonical(&error.manifest));
        let errors = run.errors.iter();
        errors.filter(|error| !is_member(error)).collect()
    };
    let known: [&dyn Fn() -> Vec<&'a CrateError>; 3] = [
        &|| {
            let errors = |(package, target): &Held<'_>| run.errors_in(package, &[target]).collect();
            targets
                .iter()
                .flat_map(|held| -> Vec<_> { errors(held) })
                .collect()
        },
        &|| of(own, &Target::is_built_first),
        &|| of(&needed.packages, &Target::is_built_first),
    ];
    if let Some(errors) = known
        .iter()
        .map(|errors| errors())
        .find(|errors| !errors.is_empty())
    {
        return Cause::Errors(errors);
    }
    let about = trouble::first_about(sections, needed.names.iter().copied());
    if let Some(section) = about.filter(|section| trouble::is_no_lint(section)) {
        return Cause::Said(trouble::told(section));
    }
    let outside = from_outside();
    if !outside.is_empty() {
        return Cause::Errors(outside);
    }
    let of_package = of(own, &|_| true);
    if !of_package.is_empty() {
        return Cause::Errors(of_package);
    }
    if !run.errors.is_empty() {
        return Cause::Errors(run.errors.iter().collect());
    }
    let names = || workspace.packages.iter().map(|package| &*package.name);
    let elsewhere = || {
        sections
            .iter()
            .find(|section| trouble::first_about(std::slice::from_ref(*section), names()).is_none())
    };
    Cause::Said(
        about
            .or_else(elsewhere)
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
    let mut named = workspace.packages.iter().filter(|package| {
        trouble::first_about(&crashed, std::iter::once(package.name.as_str())).is_some()
    });
    named.next().filter(|_| named.next().is_none())
}

fn tell_the_rest(
    root: &Path,
    run: &Run,
    sources: &[&PathBuf],
    (wanted, shown): (&BTreeSet<String>, &BTreeSet<super::Place>),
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
        let is_shown = error
            .stopped_at()
            .is_some_and(|stopped| shown.contains(&stopped));
        (!is_shown).then_some((error, place))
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

type Held<'a> = (&'a Package, &'a Target);

struct Holders<'a> {
    workspace: &'a Workspace,
    members: BTreeMap<PathBuf, &'a Package>,
    missed: Vec<(Held<'a>, BTreeSet<PathBuf>)>,
    checked: BTreeSet<PathBuf>,
    own: BTreeSet<(Unit, PathBuf)>,
    waiting: BTreeSet<PathBuf>,
}

impl<'a> Holders<'a> {
    fn of(workspace: &'a Workspace, run: &Run) -> Self {
        let mut listed: BTreeMap<Unit, BTreeSet<PathBuf>> = BTreeMap::new();
        for (unit, artifact) in &run.artifacts {
            if let Some(files) = super::rust_modules::listed_by_rustc(artifact, &workspace.root) {
                listed.entry(unit.clone()).or_default().extend(files);
            }
        }
        let mut missed = Vec::new();
        let mut checked = BTreeSet::new();
        let mut own = BTreeSet::new();
        let mut waiting = BTreeSet::new();
        for package in &workspace.packages {
            for target in &package.targets {
                let files = || package.may_hold(target);
                if run.finished(package, target) {
                    let unit = package.unit(target);
                    let read = listed.remove(&unit).unwrap_or_else(files);
                    own.extend(read.iter().map(|file| (unit.clone(), file.clone())));
                    checked.extend(read);
                } else if run.expected(package, target) {
                    let files = files();
                    if run.waits_with_other_features(package, target) {
                        waiting.extend(files.iter().cloned());
                    }
                    missed.push(((package, target), files));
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
            own,
            waiting,
        }
    }

    fn missed(&self, file: &Path) -> Vec<Held<'a>> {
        let Some(manifest) = manifest_of(file).map(|manifest| canonical(&manifest)) else {
            return Vec::new();
        };
        let package = self.members.get(&manifest);
        if package.is_none() && manifest != canonical(&self.workspace.root.join("Cargo.toml")) {
            return Vec::new();
        }
        let file = canonical(file);
        let holders: Vec<Held<'a>> = self
            .missed
            .iter()
            .filter(|(_, files)| files.contains(&file))
            .map(|(held, _)| *held)
            .collect();
        let is_read = |package: &&Package| {
            nearest(&file, package)
                .any(|target| self.own.contains(&(package.unit(target), file.clone())))
        };
        if !holders.is_empty() || package.is_none_or(is_read) {
            return holders;
        }
        let is_missed = |held: &Held<'a>| {
            let unit = held.0.unit(held.1);
            self.missed
                .iter()
                .any(|((package, target), _)| package.unit(target) == unit)
        };
        package
            .into_iter()
            .flat_map(|package| nearest(&file, package).map(move |target| (*package, target)))
            .filter(is_missed)
            .collect()
    }

    fn unchecked(&self, file: &Path) -> Vec<Held<'a>> {
        if self.checked.contains(&canonical(file)) {
            return Vec::new();
        }
        self.missed(file)
    }

    fn why_not(&self, file: &Path, why: Option<&'static str>) -> Option<&'static str> {
        match why {
            None => self.waits_with_features(file).then_some(NO_FEATURES),
            Some(NOT_REACHED) if self.unchecked(file).is_empty() => Some(NO_TARGET),
            Some(NO_TARGET) if !self.unchecked(file).is_empty() => Some(NOT_REACHED),
            why => why,
        }
    }

    fn package(&self, file: &Path) -> Option<&'a Package> {
        let manifest = canonical(&manifest_of(file)?);
        self.members.get(&manifest).copied()
    }

    fn waits_with_features(&self, file: &Path) -> bool {
        self.waiting.contains(&canonical(file))
            && rasp_write::own_text(file).is_some_and(|text| text.contains("feature"))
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
            host: None,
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
