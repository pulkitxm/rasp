use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;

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

fn go_command(go: &Path, module: &Path, online: bool) -> Command {
    let mut command = Command::new(go);
    _ = command.current_dir(module);
    if !online {
        _ = command.env("GOPROXY", "off").env("GOTOOLCHAIN", "local");
    }
    command
}

fn vet_json(stdout: &str, stderr: &str) -> (String, Vec<String>) {
    let mut json = String::new();
    let mut other = Vec::new();
    let mut inside = false;
    for line in stdout.lines().chain(stderr.lines()) {
        if !inside && line.starts_with('{') {
            inside = true;
        }
        if inside {
            json.push_str(line);
            json.push('\n');
            if line.starts_with('}') {
                inside = false;
            }
        } else if !line.starts_with('#')
            && !line.starts_with("go: downloading ")
            && !line.trim().is_empty()
        {
            other.push(line.to_owned());
        }
    }
    (json, other)
}

fn position_of(line: &str) -> Option<(&str, &str)> {
    let mut colons = line.match_indices(": ");
    colons.find_map(|(at, _)| {
        let (posn, message) = line.split_at(at);
        let mut parts = posn.rsplitn(3, ':');
        let numbered =
            parts.next()?.parse::<usize>().is_ok() && parts.next()?.parse::<usize>().is_ok();
        (numbered && is_go(parts.next()?)).then(|| (posn, message.trim_start_matches(": ")))
    })
}

const NOT_DOWNLOADED: [&str; 8] = [
    "GOPROXY=off",
    "GOTOOLCHAIN=local",
    "could not import",
    "cannot find module",
    "cannot find package",
    "missing go.sum entry",
    "no required module",
    "module lookup disabled",
];

fn is_not_downloaded(message: &str) -> bool {
    NOT_DOWNLOADED.iter().any(|sign| message.contains(sign))
}

enum Vetted {
    Done,
    NotDownloaded(String),
}

fn compile_error(root: &Path, module: &Path, line: &str) -> Option<Found> {
    if is_not_downloaded(line) {
        return None;
    }
    let (posn, message) = position_of(line.strip_prefix("vet: ")?)?;
    let (path, line, column) = position(root, module, posn)?;
    Some(Found {
        rule: "govet/compile".to_owned(),
        severity: Severity::Error,
        path,
        line,
        column,
        end_line: line,
        end_column: column,
        message: message.to_owned(),
        fixes: Vec::new(),
    })
}

fn is_noise(line: &str) -> bool {
    line == "no packages to vet"
        || line.starts_with("exit status ")
        || line.starts_with("go: warning: ")
        || line.starts_with("go: finding ")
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

fn vet(go: &Path, root: &Path, module: &Path, online: bool, linted: &mut Linted) -> Result<Vetted> {
    let output = go_command(go, module, online)
        .args(["vet", "-json", "./..."])
        .output()
        .with_context(|| format!("cannot run {}", go.display()))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let (json, other) = vet_json(&stdout, &stderr);
    linted.found.extend(findings(root, module, &json)?);
    if output.status.success() {
        if json.is_empty() && !stderr.contains("no packages to vet") {
            bail!("it printed no report");
        }
        return Ok(Vetted::Done);
    }
    let mut unknown = Vec::new();
    let mut explained = !json.is_empty();
    for line in &other {
        explained |= line == "no packages to vet";
        if is_noise(line) {
            continue;
        }
        if let Some(error) = compile_error(root, module, line) {
            linted.found.push(error);
            explained = true;
        } else {
            unknown.push(line.trim_start_matches("vet: "));
        }
    }
    if !online && let Some(line) = unknown.iter().find(|line| is_not_downloaded(line)) {
        let line = line
            .trim_end_matches("to add:")
            .trim_end_matches([' ', ';']);
        return Ok(Vetted::NotDownloaded(line.to_owned()));
    }
    match unknown.first() {
        Some(line) => bail!("{line}"),
        None if explained => Ok(Vetted::Done),
        None => bail!("{}", super::reason(&output)),
    }
}

fn tidy(go: &Path, root: &Path, module: &Path, online: bool) -> Result<Option<Found>> {
    let output = go_command(go, module, online)
        .args(["mod", "tidy", "-diff"])
        .output()
        .with_context(|| format!("cannot run {}", go.display()))?;
    if output.status.success() {
        return Ok(None);
    }
    if output.stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !online && is_not_downloaded(&stderr) {
            return Ok(None);
        }
        bail!("{}", super::reason(&output));
    }
    Ok(Some(Found {
        rule: "gomod/tidy".to_owned(),
        severity: Severity::Error,
        path: crate::engine::relative(root, &module.join("go.mod")),
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message: "go.mod or go.sum is not tidy; run `go mod tidy`".to_owned(),
        fixes: Vec::new(),
    }))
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
            sources.push((name, std::fs::read_to_string(entry.path())?));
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
    let text = std::fs::read_to_string(file).ok()?;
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
#[serde(rename_all = "PascalCase")]
struct Package {
    dir: PathBuf,
    #[serde(default)]
    ignored_go_files: Vec<String>,
}

fn left_out_by_constraints(go: &Path, module: &Path, online: bool) -> HashSet<PathBuf> {
    let Ok(output) = go_command(go, module, online)
        .args(["list", "-e", "-json=Dir,IgnoredGoFiles", "./..."])
        .output()
    else {
        return HashSet::new();
    };
    serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter::<Package>()
        .map_while(Result::ok)
        .flat_map(|package| {
            let dir = package.dir;
            package
                .ignored_go_files
                .into_iter()
                .map(move |name| dir.join(name))
        })
        .collect()
}

fn module_of(file: &Path) -> Option<&Path> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("go.mod").is_file())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let sources = || {
        files
            .iter()
            .filter(|file| file.extension().is_some_and(|extension| extension == "go"))
    };
    let mut linted = Linted::default();
    let outside: Vec<PathBuf> = sources()
        .filter(|file| module_of(file).is_none())
        .cloned()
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
    for file in sources() {
        let unvetted = module_of(file)
            .zip(file.parent())
            .is_some_and(|(module, dir)| !is_vetted(module, dir));
        if unvetted {
            linted.skipped.push(Skipped::new(
                &crate::engine::relative(root, file),
                "in a folder that go vet leaves out",
            ));
        }
    }
    let Some(go) = go_binary() else {
        linted.found.extend(vet_without_go(root, files));
        return linted;
    };
    for module in module_roots(files) {
        let (left_out, (vetted, state)) = rayon::join(
            || left_out_by_constraints(&go, &module, online),
            || {
                let mut linted = Linted::default();
                let state = vet(&go, root, &module, online, &mut linted);
                (linted, state)
            },
        );
        linted.found.extend(vetted.found);
        let leave_out = |file: &PathBuf, reason: &str| {
            Skipped::new(&crate::engine::relative(root, file), reason)
        };
        match state {
            Ok(Vetted::Done) => linted.skipped.extend(
                sources()
                    .filter(|file| left_out.contains(*file))
                    .map(|file| leave_out(file, "left out by its Go build constraints")),
            ),
            Ok(Vetted::NotDownloaded(line)) => {
                super::note(format!(
                    "go vet could not load the modules that {} needs, so its Go files were not fully linted: {line}; rasp lint runs Go offline, so run `go mod download` first or pass --online",
                    crate::engine::relative(root, &module.join("go.mod")),
                ));
                linted.skipped.extend(
                    sources()
                        .filter(|file| module_of(file) == Some(module.as_path()))
                        .map(|file| leave_out(file, "waiting for `go mod download`")),
                );
            }
            Err(error) => linted.failed.push(failure(root, &module, "go vet", &error)),
        }
        match tidy(&go, root, &module, online) {
            Ok(found) => linted.found.extend(found),
            Err(error) => linted
                .failed
                .push(failure(root, &module, "go mod tidy", &error)),
        }
    }
    linted
}
