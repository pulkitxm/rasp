use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use vet_output::{Nothing, Placed};

mod vet_output;

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GoFormat {
    #[serde(default)]
    simplify: bool,
}

pub(crate) fn is_go(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "go")
}

pub(crate) fn is_go_mod(name: &str) -> bool {
    name == "go.mod"
}

pub(crate) fn format(path: &Path, text: &str, options: &GoFormat) -> Result<String> {
    let options = rasp_go::Options {
        simplify: options.simplify,
    };
    rasp_go::format(text, options).map_err(|error| match error {
        rasp_go::FormatError::Syntax(error) => anyhow!("{}:{error}", path.display()),
        error => anyhow!(error),
    })
}

pub(crate) fn available() -> bool {
    go_binary().is_some()
}

fn go_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_GO") {
        return Some(PathBuf::from(path));
    }
    let name = if cfg!(windows) { "go.exe" } else { "go" };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn module_roots(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter_map(|file| {
            file.ancestors()
                .skip(1)
                .find(|dir| dir.join("go.mod").is_file())
                .map(Path::to_path_buf)
        })
        .collect()
}

fn position(root: &Path, module: &Path, posn: &str) -> Option<(String, usize, usize)> {
    let mut parts = posn.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let file = Path::new(parts.next()?);
    let file = module.join(file.strip_prefix(".").unwrap_or(file));
    Some((crate::engine::relative(root, &file), line, column))
}

struct Module<'a> {
    go: &'a Path,
    dir: &'a Path,
    online: bool,
    outside_workspace: AtomicBool,
}

impl Module<'_> {
    fn run(&self, args: &[&str]) -> Result<Output> {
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
            .env("PWD", dunce::simplified(self.dir));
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

enum Vetted {
    Done,
    NoPackages,
    NoModule,
    NotLoaded,
    MissingEmbed(String),
    NotDownloaded(String),
}

fn compile_error(root: &Path, module: &Path, error: Placed) -> Option<Found> {
    let (path, line, column) = position(root, module, &error.position)?;
    Some(Found {
        rule: "govet/compile".to_owned(),
        severity: Severity::Error,
        path,
        line,
        column,
        end_line: line,
        end_column: column,
        message: error.message,
        fixes: Vec::new(),
    })
}

fn findings(root: &Path, module: &Path, json: &str) -> Result<Vec<Found>> {
    let mut found = Vec::new();
    let stream = serde_json::Deserializer::from_str(json).into_iter::<serde_json::Value>();
    for value in stream {
        let value = value.context("go vet printed output rasp cannot read")?;
        let Some(packages) = value.as_object() else {
            continue;
        };
        for analyzers in packages.values().filter_map(serde_json::Value::as_object) {
            for (analyzer, items) in analyzers {
                if let Some(error) = items.get("error").and_then(serde_json::Value::as_str) {
                    bail!("{analyzer}: {error}");
                }
                for item in items.as_array().into_iter().flatten() {
                    let (path, line, column) = item["posn"]
                        .as_str()
                        .and_then(|posn| position(root, module, posn))
                        .with_context(|| format!("go vet named no place for {item}"))?;
                    found.push(Found {
                        rule: format!("govet/{analyzer}"),
                        severity: Severity::Error,
                        path,
                        line,
                        column,
                        end_line: line,
                        end_column: column,
                        message: item["message"].as_str().unwrap_or_default().to_owned(),
                        fixes: Vec::new(),
                    });
                }
            }
        }
    }
    Ok(found)
}

fn vet(module: &Module<'_>, root: &Path, linted: &mut Linted) -> Result<Vetted> {
    let output = module.run(&["vet", "-json", "./..."])?;
    let said = vet_output::read(
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    );
    linted.found.extend(findings(root, module.dir, &said.json)?);
    let placed = !said.errors.is_empty();
    for error in said.errors {
        let text = format!("{}: {}", error.position, error.message);
        match compile_error(root, module.dir, error) {
            Some(found) => linted.found.push(found),
            None => bail!("{text}"),
        }
    }
    match said.nothing {
        Some(Nothing::NoModule) => return Ok(Vetted::NoModule),
        Some(Nothing::MissingEmbed(line)) => return Ok(Vetted::MissingEmbed(line)),
        Some(Nothing::NoPackages) if !placed && said.unplaced.is_empty() => {
            return Ok(Vetted::NoPackages);
        }
        Some(Nothing::NoPackages) | None => {}
    }
    if let Some(problem) = said.unplaced.first() {
        bail!("{problem}");
    }
    if let Some(line) = said.not_downloaded {
        if module.online {
            bail!("{line}");
        }
        return Ok(Vetted::NotDownloaded(line));
    }
    if placed && !said.reached_packages {
        return Ok(Vetted::NotLoaded);
    }
    if said.json.is_empty() && !placed {
        bail!(
            "{}",
            if output.status.success() {
                "it printed no report".to_owned()
            } else {
                super::reason(&output)
            }
        );
    }
    Ok(Vetted::Done)
}

enum Tidied {
    Yes,
    No,
    Unknown(&'static str),
}

fn tidy(module: &Module<'_>) -> Result<Tidied> {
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
    if !module.online && vet_output::is_not_downloaded(&stderr) {
        return Ok(Tidied::Unknown(
            "`go mod tidy` needs modules that are not downloaded; run `go mod tidy`, or pass --online",
        ));
    }
    bail!("{}", super::reason(&output))
}

fn untidy(root: &Path, module: &Path) -> Found {
    Found {
        rule: "gomod/tidy".to_owned(),
        severity: Severity::Error,
        path: crate::engine::relative(root, &module.join("go.mod")),
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message: "go.mod or go.sum is not tidy; run `go mod tidy`".to_owned(),
        fixes: Vec::new(),
    }
}

fn is_vetted(module: &Path, dir: &Path) -> bool {
    dir.strip_prefix(module).is_ok_and(|dir| {
        dir.components().all(|part| {
            let name = part.as_os_str().to_string_lossy();
            !name.starts_with(['.', '_']) && name != "testdata" && name != "vendor"
        })
    })
}

fn package_dirs(files: &[PathBuf]) -> BTreeSet<&Path> {
    files
        .iter()
        .filter(|file| file.extension().is_some_and(|extension| extension == "go"))
        .filter_map(|file| {
            let dir = file.parent()?;
            let module = dir.ancestors().find(|dir| dir.join("go.mod").is_file())?;
            is_vetted(module, dir).then_some(dir)
        })
        .collect()
}

fn go_sources(dir: &Path) -> std::io::Result<Vec<(String, String)>> {
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_go(&name) && entry.path().is_file() {
            let bytes = std::fs::read(entry.path())?;
            sources.push((name, String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
    sources.sort();
    Ok(sources)
}

fn vet_package(root: &Path, dir: &Path) -> Vec<Found> {
    let Ok(texts) = go_sources(dir) else {
        return Vec::new();
    };
    let sources: Vec<_> = texts
        .iter()
        .map(|(name, text)| rasp_go::Source { name, text })
        .collect();
    rasp_go::vet(&sources)
        .into_iter()
        .map(|finding| Found {
            rule: format!("govet/{}", finding.analyzer),
            severity: Severity::Error,
            path: crate::engine::relative(root, &dir.join(&finding.file)),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.column,
            message: finding.message,
            fixes: Vec::new(),
        })
        .collect()
}

fn vet_without_go(root: &Path, files: &[PathBuf]) -> Vec<Found> {
    package_dirs(files)
        .into_par_iter()
        .flat_map_iter(|dir| vet_package(root, dir))
        .collect()
}

fn failure(root: &Path, module: &Path, tool: &'static str, error: &anyhow::Error) -> FileFailure {
    FileFailure {
        tool,
        path: crate::engine::relative(root, &module.join("go.mod")),
        reason: format!("{error:#}"),
    }
}

fn syntax_error(root: &Path, file: &Path) -> Option<Found> {
    let bytes = std::fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let Err(rasp_go::FormatError::Syntax(error)) =
        rasp_go::format(&text, rasp_go::Options::default())
    else {
        return None;
    };
    Some(Found {
        rule: "govet/compile".to_owned(),
        severity: Severity::Error,
        path: crate::engine::relative(root, file),
        line: error.line,
        column: error.column,
        end_line: error.line,
        end_column: error.column,
        message: error.message,
        fixes: Vec::new(),
    })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
struct Package {
    dir: PathBuf,
    go_files: Vec<String>,
    cgo_files: Vec<String>,
    test_go_files: Vec<String>,
    x_test_go_files: Vec<String>,
}

fn built_files(module: &Module<'_>) -> Option<HashSet<PathBuf>> {
    let output = module
        .run(&[
            "list",
            "-e",
            "-json=Dir,GoFiles,CgoFiles,TestGoFiles,XTestGoFiles",
            "./...",
        ])
        .ok()?;
    let mut built = HashSet::new();
    for package in serde_json::Deserializer::from_slice(&output.stdout).into_iter::<Package>() {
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

fn module_of(file: &Path) -> Option<&Path> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("go.mod").is_file())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let sources: Vec<&PathBuf> = files
        .iter()
        .filter(|file| file.extension().is_some_and(|extension| extension == "go"))
        .collect();
    let mut linted = Linted::default();
    lint_outside_modules(root, &sources, &mut linted);
    linted.skipped.extend(
        sources
            .iter()
            .filter(|file| {
                module_of(file)
                    .zip(file.parent())
                    .is_some_and(|(module, dir)| !is_vetted(module, dir))
            })
            .map(|file| skip(root, file, "in a folder that go vet leaves out")),
    );
    let Some(go) = go_binary() else {
        linted.found.extend(vet_without_go(root, files));
        return linted;
    };
    for dir in module_roots(files) {
        let module = Module {
            go: &go,
            dir: &dir,
            online,
            outside_workspace: AtomicBool::new(false),
        };
        let sources: Vec<&PathBuf> = sources
            .iter()
            .filter(|file| {
                module_of(file) == Some(&dir)
                    && file.parent().is_some_and(|folder| is_vetted(&dir, folder))
            })
            .copied()
            .collect();
        lint_module(&module, root, &sources, &mut linted);
    }
    linted
}

fn skip(root: &Path, file: &Path, reason: &str) -> Skipped {
    Skipped::new(&crate::engine::relative(root, file), reason)
}

fn lint_outside_modules(root: &Path, sources: &[&PathBuf], linted: &mut Linted) {
    let outside: Vec<&PathBuf> = sources
        .iter()
        .filter(|file| module_of(file).is_none())
        .copied()
        .collect();
    let dirs: BTreeSet<&Path> = outside.iter().filter_map(|file| file.parent()).collect();
    linted.found.par_extend(
        outside
            .par_iter()
            .filter_map(|file| syntax_error(root, file)),
    );
    linted.found.par_extend(
        dirs.into_par_iter()
            .flat_map_iter(|dir| vet_package(root, dir)),
    );
}

fn lint_module(module: &Module<'_>, root: &Path, sources: &[&PathBuf], linted: &mut Linted) {
    let manifest = crate::engine::relative(root, &module.dir.join("go.mod"));
    let (built, (vetted, state)) = rayon::join(
        || built_files(module),
        || {
            let mut linted = Linted::default();
            let state = vet(module, root, &mut linted);
            (linted, state)
        },
    );
    let built = if module.outside_workspace.load(Ordering::Relaxed) {
        built_files(module)
    } else {
        built
    };
    let with_error: HashSet<String> = vetted.found.iter().map(|item| item.path.clone()).collect();
    linted.found.extend(vetted.found);
    let mut skip_all = |reason: &str| {
        linted.skipped.extend(
            sources
                .iter()
                .map(|file| skip(root, file, reason))
                .filter(|file| !with_error.contains(&file.path)),
        );
    };
    match state {
        Ok(Vetted::NoModule) => return skip_all("below a go.mod without a module line"),
        Ok(Vetted::NoPackages) if sources.is_empty() => return,
        Ok(Vetted::NotLoaded) => skip_all("in a module that go vet could not load"),
        Ok(Vetted::MissingEmbed(line)) => {
            super::note(format!(
                "go vet could not load {manifest}, so its Go files were not linted: {line}; build the embedded files first"
            ));
            skip_all("waiting for the files that go:embed names");
        }
        Ok(Vetted::NotDownloaded(line)) => {
            super::note(format!(
                "go vet could not load the modules that {manifest} needs, so its Go files were not fully linted: {line}; rasp lint runs Go offline, so run `go mod download` first or pass --online"
            ));
            return skip_all("waiting for `go mod download`");
        }
        Ok(Vetted::Done | Vetted::NoPackages) => match built {
            Some(built) => linted.skipped.extend(
                sources
                    .iter()
                    .filter(|file| !built.contains(**file))
                    .map(|file| skip(root, file, "left out by its Go build constraints")),
            ),
            None => super::note(format!(
                "`go list` did not say which Go files of {manifest} belong to the build, so files left out by build constraints are not counted"
            )),
        },
        Err(error) => {
            linted
                .failed
                .push(failure(root, module.dir, "go vet", &error));
            return;
        }
    }
    match tidy(module) {
        Ok(Tidied::Yes) => {}
        Ok(Tidied::No) => linted.found.push(untidy(root, module.dir)),
        Ok(Tidied::Unknown(why)) => super::note(format!(
            "rasp could not check whether {manifest} is tidy: {why}"
        )),
        Err(error) => linted
            .failed
            .push(failure(root, module.dir, "go mod tidy", &error)),
    }
}
