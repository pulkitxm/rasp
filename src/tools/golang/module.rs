use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result, bail};

use super::super::Found;
use super::packages::{Left, NOT_LOADED, Packages};
use super::vet_output::{self, Missing, Placed, place};
use crate::diagnostic::Severity;

pub(super) struct Module<'a> {
    go: &'a Path,
    pub(super) dir: &'a Path,
    pub(super) online: bool,
    pub(super) outside_workspace: AtomicBool,
    has_newer_go: OnceLock<bool>,
}

pub(super) fn stay_offline(command: &mut Command) {
    _ = command
        .env("GOPROXY", "off")
        .env("GONOPROXY", "none")
        .env("GONOSUMDB", "*");
}

pub(super) fn stay_with_this_go(command: &mut Command) {
    _ = command.env("GOTOOLCHAIN", "local");
}

impl<'a> Module<'a> {
    pub(super) const fn new(go: &'a Path, dir: &'a Path, online: bool) -> Self {
        Self {
            go,
            dir,
            online,
            outside_workspace: AtomicBool::new(false),
            has_newer_go: OnceLock::new(),
        }
    }

    pub(super) fn run(&self, args: &[&str]) -> Result<Output> {
        self.run_with(&[], args)
    }

    fn run_with(&self, settings: &[(&str, &str)], args: &[&str]) -> Result<Output> {
        let run = || {
            crate::child::whole_project(self.command(args).envs(settings.iter().copied()))
                .with_context(|| self.lost())
        };
        let mut output = run()?;
        if vet_output::is_outside_workspace(&String::from_utf8_lossy(&output.stderr)) {
            self.outside_workspace.store(true, Ordering::Relaxed);
            output = run()?;
        }
        if !self.online
            && let Some(version) = vet_output::too_old_go(&String::from_utf8_lossy(&output.stderr))
            && *self
                .has_newer_go
                .get_or_init(|| self.has_downloaded(version))
        {
            return run();
        }
        Ok(output)
    }

    pub(super) fn list(
        &self,
        settings: &[(&str, &str)],
        flags: &[&str],
        fields: &str,
    ) -> Result<Output> {
        let list = |json: &str| {
            let args = [&["list", "-e"], flags, &[json, "./..."]].concat();
            self.run_with(settings, &args)
        };
        let output = list(&format!("-json={fields}"))?;
        if vet_output::knows_no_fields(&String::from_utf8_lossy(&output.stderr)) {
            return list("-json");
        }
        Ok(output)
    }

    fn has_downloaded(&self, running: &str) -> bool {
        let mut command = self.any_go(&["version"]);
        crate::child::whole_project(&mut command).is_ok_and(|output| {
            let said = String::from_utf8_lossy(&output.stdout);
            let version = said.split_whitespace().nth(2);
            output.status.success()
                && version.is_some_and(|version| version != format!("go{running}"))
        })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.any_go(args);
        if !self.online && self.has_newer_go.get() != Some(&true) {
            stay_with_this_go(&mut command);
        }
        command
    }

    fn any_go(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.go);
        _ = command
            .args(args)
            .current_dir(self.dir)
            .env("PWD", dunce::simplified(self.dir))
            .env("LC_ALL", "C");
        super::super::cache_home::give(&mut command);
        if self.outside_workspace.load(Ordering::Relaxed) {
            _ = command.env("GOWORK", "off");
        }
        if !self.online {
            stay_offline(&mut command);
        }
        command
    }

    fn lost(&self) -> String {
        format!("cannot run {}", self.go.display())
    }
}

fn located(root: &Path, module: &Path, file: &str) -> String {
    let file = Path::new(file);
    let mut place = PathBuf::new();
    for part in module.join(file).components() {
        match part {
            Component::ParentDir => _ = place.pop(),
            Component::CurDir => {}
            other => place.push(other),
        }
    }
    crate::engine::relative(root, &place)
}

fn compile_error(root: &Path, module: &Path, error: Placed) -> Found {
    Found {
        rule: "govet/compile".into(),
        severity: Severity::Error,
        path: located(root, module, &error.file).into(),
        line: error.line,
        column: error.column,
        end_line: error.line,
        end_column: error.column,
        message: error.message.into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

fn finding(root: &Path, module: &Path, analyzer: &str, item: &serde_json::Value) -> Option<Found> {
    let (file, line, column) = place(item["posn"].as_str()?)?;
    Some(Found {
        rule: format!("govet/{analyzer}").into(),
        severity: Severity::Error,
        path: located(root, module, file).into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: item["message"].as_str().unwrap_or_default().into(),
        has_fix: false,
        fixes: Vec::new(),
    })
}

#[derive(Default)]
pub(super) struct Vetted {
    pub(super) found: Vec<Found>,
    pub(super) problems: Vec<String>,
    beyond: Vec<String>,
    pub(super) missing: BTreeMap<Missing, String>,
    pub(super) left: Left,
    pub(super) all_left: Option<&'static str>,
    pub(super) has_no_packages: bool,
}

impl Vetted {
    fn read_json(&mut self, root: &Path, module: &Path, json: &str) {
        let stream = serde_json::Deserializer::from_str(json).into_iter::<serde_json::Value>();
        for value in stream {
            let value = match value {
                Ok(value) => value,
                Err(error) => {
                    self.problems
                        .push(format!("go vet printed output rasp cannot read: {error}"));
                    return;
                }
            };
            let packages = value.as_object().into_iter().flat_map(|all| all.values());
            for (analyzer, items) in packages.filter_map(serde_json::Value::as_object).flatten() {
                if let Some(error) = items.get("error").and_then(serde_json::Value::as_str) {
                    self.problems.push(format!("{analyzer}: {error}"));
                }
                for item in items.as_array().into_iter().flatten() {
                    match finding(root, module, analyzer, item) {
                        Some(found) => self.found.push(found),
                        None => self
                            .problems
                            .push(format!("go vet named no place for {item}")),
                    }
                }
            }
        }
    }

    fn add(&mut self, root: &Path, module: &Path, said: vet_output::Output) {
        self.read_json(root, module, &said.json);
        for error in said.errors {
            let found = compile_error(root, module, error);
            if Path::new(&found.path).is_absolute() {
                self.beyond.push(format!(
                    "{}:{}:{}: {}",
                    found.path, found.line, found.column, found.message
                ));
            } else {
                self.found.push(found);
            }
        }
        for problem in said.problems {
            if !self.problems.contains(&problem) {
                self.problems.push(problem);
            }
        }
        for (missing, line) in said.missing {
            _ = self.missing.entry(missing).or_insert(line);
        }
    }

    fn is_silent(&self) -> bool {
        self.found.is_empty()
            && self.problems.is_empty()
            && self.beyond.is_empty()
            && self.missing.is_empty()
    }

    pub(super) fn why_left(&self, file: &Path) -> Option<&'static str> {
        let file = dunce::simplified(file);
        let left = |path| self.left.get(path).copied();
        self.all_left
            .or_else(|| left(file).or_else(|| left(file.parent()?)))
    }

    pub(super) fn take_errors_above_the_root(&mut self, is_needed: bool) {
        let beyond = std::mem::take(&mut self.beyond);
        if is_needed {
            self.problems.extend(beyond);
        }
    }
}

const PACKAGES_PER_RUN: usize = 200;

fn read(output: &Output) -> vet_output::Output {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut said = vet_output::read(&String::from_utf8_lossy(&output.stdout), &stderr);
    if output.status.success() {
        said.errors.clear();
        said.problems.clear();
        said.missing.clear();
        said.broken.clear();
    }
    said
}

pub(super) fn vet(module: &Module<'_>, root: &Path) -> Result<Vetted> {
    let mut vetted = Vetted::default();
    let output = module.run(&["vet", "-json", "./..."])?;
    let mut said = read(&output);
    if said.no_module {
        vetted.all_left = Some("below a go.mod without a module line");
        return Ok(vetted);
    }
    let mut broken = std::mem::take(&mut said.broken);
    let (reached, no_packages) = (said.reached_packages, said.no_packages);
    vetted.add(root, module.dir, said);
    if output.status.success() {
        if !reached {
            bail!("it printed no report");
        }
        return Ok(vetted);
    }
    if vetted.is_silent() {
        vetted.has_no_packages = no_packages;
        if !no_packages {
            vetted.problems.push(super::super::reason(&output));
        }
        return Ok(vetted);
    }
    let packages = Packages::of(module);
    vetted.left = packages.unloadable();
    if !reached {
        if packages.is_empty() {
            vetted.all_left = Some(
                vetted
                    .missing
                    .keys()
                    .next()
                    .map_or(NOT_LOADED, |missing| missing.reason()),
            );
            return Ok(vetted);
        }
        for names in packages.loadable().chunks(PACKAGES_PER_RUN) {
            let output = module.run(&[&["vet", "-json"], names].concat())?;
            let mut said = read(&output);
            broken.append(&mut said.broken);
            if !said.reached_packages {
                let why = said
                    .missing
                    .keys()
                    .next()
                    .map_or(NOT_LOADED, |missing| missing.reason());
                vetted.left.extend(packages.named(names, why));
                if output.status.success() || said == vet_output::Output::default() {
                    vetted.problems.push(super::super::reason(&output));
                }
            }
            vetted.add(root, module.dir, said);
        }
    }
    let without = packages.with_unloadable_tests();
    let mut checked = HashSet::new();
    if !without.names.is_empty() {
        let hidden = without.tests.keys().map(|test| (test, "")).collect();
        let replaced: BTreeMap<&str, BTreeMap<&PathBuf, &str>> =
            BTreeMap::from([("Replace", hidden)]);
        let overlay = tempfile::NamedTempFile::new()?;
        serde_json::to_writer(&overlay, &replaced)?;
        let overlay = overlay.path().to_string_lossy();
        for names in without.names.chunks(PACKAGES_PER_RUN) {
            let output = module.run(&[&["vet", "-json", "-overlay", &*overlay], names].concat())?;
            let mut said = read(&output);
            broken.append(&mut said.broken);
            if output.status.success() || said.reached_packages {
                checked.extend(names.iter().filter_map(|name| packages.folder(name)));
            }
            vetted.add(root, module.dir, said);
        }
    }
    vetted.left.retain(|folder, _| !checked.contains(&**folder));
    vetted.left.extend(without.tests);
    vetted.left.extend(packages.behind(&broken));
    if packages.is_empty() {
        vetted.problems.append(&mut vetted.beyond);
    }
    Ok(vetted)
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Built {
    dir: PathBuf,
    go_files: Vec<String>,
    cgo_files: Vec<String>,
    test_go_files: Vec<String>,
    x_test_go_files: Vec<String>,
}

pub(super) const NOT_BUILT: &str = "left out of the Go build here";

fn mentions_cgo(file: &Path) -> bool {
    rasp_write::own_text(file).is_some_and(|text| text.contains("\"C\"") || text.contains("cgo"))
}

pub(super) struct WithCgo {
    files: HashSet<PathBuf>,
    why: &'static str,
}

impl WithCgo {
    pub(super) fn of(module: &Module<'_>, sources: &[&PathBuf], built: &HashSet<PathBuf>) -> Self {
        let none = Self {
            files: HashSet::new(),
            why: NOT_BUILT,
        };
        let is_needed = sources
            .iter()
            .any(|file| !built.contains(dunce::simplified(file)) && mentions_cgo(file));
        if !is_needed {
            return none;
        }
        let Ok(output) = module.run(&["env", "CGO_ENABLED", "GOENV"]) else {
            return none;
        };
        let said = String::from_utf8_lossy(&output.stdout);
        let mut lines = said.lines().map(str::trim);
        if lines.next() != Some("0") {
            return none;
        }
        let is_set = std::env::var_os("CGO_ENABLED").is_some_and(|set| set == "0")
            || lines
                .next()
                .and_then(|file| rasp_write::own_text(Path::new(file)))
                .is_some_and(|text| text.lines().any(|line| line.trim() == "CGO_ENABLED=0"));
        Self {
            files: listed_files(module, &[("CGO_ENABLED", "1")]).unwrap_or_default(),
            why: if is_set {
                "left out, because it needs cgo and CGO_ENABLED is 0"
            } else {
                "waiting for a C compiler, which its cgo code needs"
            },
        }
    }

    pub(super) fn why_not(&self, file: &Path) -> &'static str {
        if self.files.contains(dunce::simplified(file)) {
            self.why
        } else {
            NOT_BUILT
        }
    }
}

pub(super) fn built_files(module: &Module<'_>) -> Option<HashSet<PathBuf>> {
    listed_files(module, &[])
}

fn listed_files(module: &Module<'_>, settings: &[(&str, &str)]) -> Option<HashSet<PathBuf>> {
    let output = module
        .list(
            settings,
            &[],
            "Dir,GoFiles,CgoFiles,TestGoFiles,XTestGoFiles",
        )
        .ok()?;
    let mut built = HashSet::new();
    for package in serde_json::Deserializer::from_slice(&output.stdout).into_iter::<Built>() {
        let package = package.ok()?;
        for name in [
            package.go_files,
            package.cgo_files,
            package.test_go_files,
            package.x_test_go_files,
        ]
        .into_iter()
        .flatten()
        {
            _ = built.insert(package.dir.join(name));
        }
    }
    output.status.success().then_some(built)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    require: Option<Vec<Named>>,
    replace: Option<Vec<Replaced>>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Named {
    path: String,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Replaced {
    old: Named,
}

fn takes_from_workspace(module: &Module<'_>, said: &str) -> bool {
    let (Ok(listed), Ok(manifest)) = (
        module.run(&["list", "-m"]),
        module.run(&["mod", "edit", "-json"]),
    ) else {
        return false;
    };
    let Ok(manifest) = serde_json::from_slice::<Manifest>(&manifest.stdout) else {
        return false;
    };
    let listed = String::from_utf8_lossy(&listed.stdout);
    let siblings: HashSet<&str> = listed.lines().map(str::trim).collect();
    let replaced: HashSet<String> = manifest
        .replace
        .into_iter()
        .flatten()
        .map(|replaced| replaced.old.path)
        .collect();
    manifest
        .require
        .into_iter()
        .flatten()
        .map(|required| required.path)
        .any(|name| siblings.contains(&*name) && !replaced.contains(&name) && said.contains(&*name))
}

pub(super) enum Tidied {
    Yes,
    No,
    Unknown(&'static str),
}

pub(super) fn tidy(module: &Module<'_>) -> Result<Tidied> {
    let output = module.run(&["mod", "tidy", "-diff"])?;
    if output.status.success() {
        return Ok(Tidied::Yes);
    }
    if !output.stdout.is_empty() {
        return Ok(Tidied::No);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("flag provided but not defined: -diff") {
        crate::skipped::tell_that_it_waits();
        return Ok(Tidied::Unknown(
            "`go mod tidy -diff` needs Go 1.23 or newer",
        ));
    }
    if takes_from_workspace(module, &stderr) {
        return Ok(Tidied::Unknown(
            "it requires a module that only go.work provides",
        ));
    }
    if !module.online && vet_output::is_not_downloaded(&stderr) {
        crate::skipped::tell_that_it_waits();
        return Ok(Tidied::Unknown(
            "`go mod tidy` needs modules that are not downloaded; run `go mod tidy`, or pass --online",
        ));
    }
    bail!("{}", super::super::reason(&output))
}
