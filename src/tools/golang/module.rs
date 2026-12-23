use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result, bail};

use super::super::Found;
use super::packages::{Left, NOT_LOADED, Packages};
use super::vet_output::{self, Missing, Placed, place};
use crate::diagnostic::Severity;

pub(super) struct Module<'a> {
    pub(super) go: &'a Path,
    pub(super) dir: &'a Path,
    pub(super) online: bool,
    pub(super) outside_workspace: AtomicBool,
}

impl Module<'_> {
    pub(super) fn run(&self, args: &[&str]) -> Result<Output> {
        let output = self.command(args).output().with_context(|| self.lost())?;
        if vet_output::is_outside_workspace(&String::from_utf8_lossy(&output.stderr)) {
            self.outside_workspace.store(true, Ordering::Relaxed);
            return self.command(args).output().with_context(|| self.lost());
        }
        Ok(output)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.go);
        _ = command
            .args(args)
            .current_dir(self.dir)
            .env("PWD", dunce::simplified(self.dir))
            .env("LC_ALL", "C");
        if self.outside_workspace.load(Ordering::Relaxed) {
            _ = command.env("GOWORK", "off");
        }
        if !self.online {
            _ = command.env("GOPROXY", "off").env("GOTOOLCHAIN", "local");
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
        rule: "govet/compile".to_owned(),
        severity: Severity::Error,
        path: located(root, module, &error.file),
        line: error.line,
        column: error.column,
        end_line: error.line,
        end_column: error.column,
        message: error.message,
        fixes: Vec::new(),
    }
}

fn finding(root: &Path, module: &Path, analyzer: &str, item: &serde_json::Value) -> Option<Found> {
    let (file, line, column) = place(item["posn"].as_str()?)?;
    Some(Found {
        rule: format!("govet/{analyzer}"),
        severity: Severity::Error,
        path: located(root, module, file),
        line,
        column,
        end_line: line,
        end_column: column,
        message: item["message"].as_str().unwrap_or_default().to_owned(),
        fixes: Vec::new(),
    })
}

#[derive(Default)]
pub(super) struct Vetted {
    pub(super) found: Vec<Found>,
    pub(super) problems: Vec<String>,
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
        self.found.extend(
            said.errors
                .into_iter()
                .map(|error| compile_error(root, module, error)),
        );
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
        self.found.is_empty() && self.problems.is_empty() && self.missing.is_empty()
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
    vetted.left.extend(packages.behind(&broken));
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

pub(super) fn uses_cgo(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|text| {
        text.lines()
            .map(|line| line.trim().trim_start_matches("import").trim_start())
            .any(|line| line.starts_with("\"C\""))
    })
}

pub(super) fn why_without_cgo(module: &Module<'_>) -> &'static str {
    let is_off = module
        .run(&["env", "CGO_ENABLED"])
        .is_ok_and(|output| output.stdout.trim_ascii() == b"0");
    if !is_off {
        NOT_BUILT
    } else if std::env::var_os("CGO_ENABLED").is_some_and(|set| set == "0") {
        "left out, because it uses cgo and CGO_ENABLED is 0"
    } else {
        "waiting for a C compiler, which its cgo code needs"
    }
}

pub(super) fn built_files(module: &Module<'_>) -> Option<HashSet<PathBuf>> {
    let output = module
        .run(&[
            "list",
            "-e",
            "-json=Dir,GoFiles,CgoFiles,TestGoFiles,XTestGoFiles",
            "./...",
        ])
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

fn takes_from_workspace(module: &Module<'_>) -> bool {
    let Ok(listed) = module.run(&["list", "-m", "-f={{if not .Replace}}{{.Path}}{{end}}"]) else {
        return false;
    };
    let Ok(manifest) = std::fs::read_to_string(module.dir.join("go.mod")) else {
        return false;
    };
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let siblings: HashSet<&str> = listed.lines().map(str::trim).collect();
    manifest
        .lines()
        .map(|line| line.trim().trim_start_matches("require ").trim_start())
        .filter_map(|line| line.split_once(' '))
        .any(|(name, version)| version.starts_with('v') && siblings.contains(name))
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
        return Ok(Tidied::Unknown(
            "`go mod tidy -diff` needs Go 1.23 or newer",
        ));
    }
    if takes_from_workspace(module) {
        return Ok(Tidied::Yes);
    }
    if !module.online && vet_output::is_not_downloaded(&stderr) {
        return Ok(Tidied::Unknown(
            "`go mod tidy` needs modules that are not downloaded; run `go mod tidy`, or pass --online",
        ));
    }
    bail!("{}", super::super::reason(&output))
}
