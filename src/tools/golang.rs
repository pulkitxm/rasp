use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found, Linter};
use crate::diagnostic::Severity;

mod loose;
mod partial;

pub(crate) use loose::unvetted;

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
    let file = PathBuf::from(parts.next()?);
    let file = if file.is_absolute() {
        file
    } else {
        let mut path = module.to_path_buf();
        for part in file.components() {
            match part {
                Component::ParentDir => _ = path.pop(),
                Component::CurDir => {}
                part => path.push(part),
            }
        }
        path
    };
    Some((crate::engine::relative(root, &file), line, column))
}

#[derive(Clone)]
struct Module<'a> {
    go: &'a Path,
    root: &'a Path,
    dir: &'a Path,
    online: bool,
    outside_work: bool,
    platform: OnceLock<rasp_go::Platform>,
}

impl Module<'_> {
    fn command(&self) -> Command {
        let mut command = Command::new(self.go);
        _ = command.current_dir(self.dir).env_remove("PWD");
        super::cache_home::give(&mut command);
        if !self.online {
            _ = command.env("GOPROXY", "off").env("GONOPROXY", "none");
        }
        if self.outside_work {
            _ = command.env("GOWORK", "off");
        }
        command
    }

    fn platform(&self) -> &rasp_go::Platform {
        self.platform
            .get_or_init(|| context(&mut self.command()).unwrap_or_else(|| platform().clone()))
    }

    fn output(&self, args: &[&str]) -> Result<Output> {
        self.command()
            .args(args)
            .output()
            .with_context(|| format!("cannot run {}", self.go.display()))
    }
}

const COMPILE: &str = "govet/compile";
const NOTHING_BUILT: &str = "matched no packages";
pub(super) const TIDY: &str = "go mod tidy";
const PROGRESS: [&str; 3] = ["go: downloading ", "go: finding ", "go: found "];

#[derive(Default)]
struct VetOutput {
    json: String,
    compile: Vec<String>,
    other: Vec<String>,
}

fn vet_output(stdout: &str, stderr: &str) -> VetOutput {
    let mut output = VetOutput::default();
    let mut inside = false;
    let mut package = false;
    for line in stdout
        .lines()
        .chain(stderr.lines())
        .filter(|line| *line != "{}")
    {
        if !inside && line.starts_with('{') {
            inside = true;
            package = false;
        }
        if inside {
            output.json.push_str(line);
            output.json.push('\n');
            if line.starts_with('}') {
                inside = false;
            }
        } else if line.starts_with('#') {
            package = true;
            output.compile.push(line.to_owned());
        } else if line.starts_with("go: downloading ") || line.trim().is_empty() {
        } else if package {
            output.compile.push(line.to_owned());
        } else {
            output.other.push(line.to_owned());
        }
    }
    output
}

fn is_inside(rel: &str) -> bool {
    Path::new(rel)
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
}

fn package_dir(target: &Module<'_>, heading: &str) -> Option<PathBuf> {
    let package = heading.split_whitespace().nth(1)?;
    let output = target
        .output(&["list", "-e", "-find", "-f", "{{.Dir}}", package])
        .ok()?;
    let dir = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

fn is_ours(target: &Module<'_>, path: &str) -> bool {
    let within = target.root.join(path);
    let within = within.strip_prefix(target.dir);
    is_inside(path)
        && !within.is_ok_and(|path| {
            path.components()
                .any(|part| part.as_os_str().to_string_lossy().contains('@'))
        })
}

fn compile_error(
    root: &Path,
    module: &Path,
    line: &str,
    package: impl FnOnce() -> Option<Option<PathBuf>>,
) -> Option<Found> {
    let error = ["vet: ", "vet.exe: "]
        .iter()
        .find_map(|program| line.strip_prefix(program))
        .unwrap_or(line);
    let (posn, message) = error.split_once(": ")?;
    let file = Path::new(posn.rsplitn(3, ':').nth(2)?);
    let is_go = file.extension().is_some_and(|extension| extension == "go");
    let is_plain = file.is_absolute() || is_go && file.components().count() > 1;
    let (mut path, line, column) = position(root, module, posn)?;
    if !is_plain && let Some(dir) = package() {
        let dir = dir?;
        let is_in = |path: &str| Path::new(path).starts_with(crate::engine::relative(root, &dir));
        if !is_in(&path) || !root.join(&path).is_file() {
            (path, ..) = position(root, &dir, posn)?;
            if !root.join(&path).is_file() {
                return None;
            }
        }
    }
    Some(Found {
        rule: COMPILE.to_owned(),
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

fn is_excerpt(line: &str) -> bool {
    line.trim_start_matches(|c: char| c.is_whitespace() || c.is_ascii_digit())
        .starts_with('|')
        || line.trim_start().starts_with("from ")
}

fn is_remark(line: &str) -> bool {
    line.split_once(": ").is_some_and(|(_, message)| {
        message.starts_with("warning: ") || message.starts_with("note: ")
    })
}

fn compile_errors(target: &Module<'_>, lines: &[String]) -> (Vec<Found>, Option<String>) {
    let mut folders: HashMap<&str, Option<PathBuf>> = HashMap::new();
    let mut found: Vec<Found> = Vec::new();
    let mut unread = None;
    let mut heading = None;
    let mut remark = false;
    let mut package = "";
    for line in lines {
        if line.starts_with('#') {
            package = line;
        }
        if line.starts_with(char::is_whitespace) && remark {
            continue;
        }
        remark = is_remark(line);
        if remark {
            heading = None;
        } else if line.starts_with('#') {
            unread = unread.or_else(|| heading.take());
        } else if let Some(error) = compile_error(target.root, target.dir, line, || {
            let folder = || package_dir(target, package);
            (!package.is_empty()).then(|| folders.entry(package).or_insert_with(folder).clone())
        }) {
            heading = None;
            found.push(error);
        } else if line.starts_with(char::is_whitespace) {
            if let Some(last) = found.last_mut()
                && !is_excerpt(line)
            {
                last.message.push_str("; ");
                last.message.push_str(line.trim());
            }
        } else if line.starts_with("In file included from ") || line.ends_with(':') {
            heading = heading.or_else(|| Some(line.clone()));
        } else if line != "too many errors"
            && line != "compilation terminated."
            && !line.ends_with(" generated.")
        {
            unread = unread.or_else(|| Some(line.clone()));
        }
    }
    (found, unread.or(heading))
}

#[derive(Default)]
struct Vetted {
    found: Vec<Found>,
    broken: Option<anyhow::Error>,
}

impl Vetted {
    fn is_whole(&self) -> bool {
        self.broken.is_none() && self.found.iter().all(|found| found.rule != COMPILE)
    }
}

fn vet_with(target: &Module<'_>, args: &[&str]) -> Result<Vetted> {
    let Module {
        root,
        dir: module,
        online,
        ..
    } = *target;
    let output = target.output(&[&["vet", "-json"], args].concat())?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let VetOutput {
        json,
        compile,
        other,
    } = vet_output(&stdout, &stderr);
    let (mut found, unread) = compile_errors(target, &compile);
    let failed = |message: String| {
        anyhow!(
            "go vet failed in {}: {message}{}",
            module.display(),
            offline_hint(online, &stderr)
        )
    };
    let nothing_read = json.is_empty() && found.is_empty();
    if !output.status.success() && nothing_read {
        let message = if other.is_empty() {
            unread.unwrap_or_else(|| super::reason(&output))
        } else {
            super::message::message(&other.join("\n"))
        };
        return Err(failed(message));
    }
    let mut unread = unread;
    if !output.status.success() {
        let (stray, left) = compile_errors(target, &other);
        found.extend(stray);
        unread = unread.or(left);
    }
    let broken = unread.filter(|_| !output.status.success()).map(failed);
    let stream = serde_json::Deserializer::from_str(&json).into_iter::<serde_json::Value>();
    for value in stream {
        let Ok(value) = value else {
            bail!(
                "go vet printed output rasp cannot read in {}: {}",
                module.display(),
                other.first().map_or("no message", String::as_str)
            );
        };
        let Some(packages) = value.as_object() else {
            continue;
        };
        for analyzers in packages.values().filter_map(serde_json::Value::as_object) {
            for (analyzer, items) in analyzers {
                for item in items.as_array().into_iter().flatten() {
                    let Some((path, line, column)) = item["posn"]
                        .as_str()
                        .and_then(|posn| position(root, module, posn))
                    else {
                        continue;
                    };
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
    Ok(Vetted { found, broken })
}

fn tidy(target: &Module<'_>) -> Result<Option<Found>> {
    let Module {
        root, dir: module, ..
    } = *target;
    let output = target.output(&["mod", "tidy", "-diff"])?;
    if output.status.success() {
        return Ok(None);
    }
    if output.stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not defined: -diff") {
            bail!("checking that it is tidy needs Go 1.23 or newer");
        }
        let hint = if !target.online && stderr.contains("GOPROXY=off") {
            "; rasp lint runs Go offline, so run `go mod tidy -diff` once to download what it needs, or pass --online"
        } else {
            ""
        };
        let told = |line: &&str| !PROGRESS.iter().any(|start| line.starts_with(start));
        let explains = |line: &&str| line.trim_start_matches("go: ").contains(": ");
        let reason = stderr
            .lines()
            .find(|line| line.contains("GOPROXY=off"))
            .or_else(|| stderr.lines().filter(told).find(explains))
            .or_else(|| stderr.lines().find(told))
            .map_or_else(|| super::reason(&output), |line| line.trim().to_owned());
        bail!("{reason}{hint}");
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

fn offline_hint(online: bool, message: &str) -> &'static str {
    if message.contains("GOTOOLCHAIN=local") {
        "; install that Go version or set GOTOOLCHAIN=auto"
    } else if !online
        && (message.contains("GOPROXY=off") || message.contains("toolchain not available"))
    {
        "; rasp lint runs Go offline, so run `go mod download` first or pass --online"
    } else {
        ""
    }
}

fn is_outside_work(error: &anyhow::Error) -> bool {
    let error = error.to_string();
    error.contains("does not contain modules listed in go.work")
        || error.contains("not one of the workspace modules")
}

fn is_vetted(module: &Path, dir: &Path) -> bool {
    dir.strip_prefix(module).is_ok_and(|dir| {
        dir.components().all(|part| {
            let name = part.as_os_str().to_string_lossy();
            !name.starts_with(['.', '_']) && name != "testdata" && name != "vendor"
        })
    })
}

fn ignored(module: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(module.join("go.mod")).unwrap_or_default();
    let mut paths = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default();
        let line = line.replace('(', " ( ");
        let words: Vec<&str> = line.split_whitespace().collect();
        let path = match *words {
            [")", ..] => {
                in_block = false;
                continue;
            }
            ["ignore", "(", ..] => {
                in_block = true;
                continue;
            }
            ["ignore", path, ..] if !in_block => path,
            [path, ..] if in_block => path,
            _ => continue,
        };
        paths.push(path.trim_matches(['"', '`']).to_owned());
    }
    paths
}

fn is_ignored(module: &Path, dir: &Path, ignored: &[String]) -> bool {
    let dir = format!("/{}/", crate::engine::relative(module, dir));
    ignored.iter().any(|path| {
        let path = path.trim_end_matches('/');
        let folder = format!(
            "/{}/",
            path.trim_start_matches("./").trim_start_matches('/')
        );
        if path.starts_with("./") {
            dir.starts_with(&folder)
        } else {
            dir.contains(&folder)
        }
    })
}

fn package_dirs(files: &[PathBuf]) -> BTreeSet<(&Path, &Path)> {
    let mut modules = HashMap::new();
    let mut dirs = every_package_dir(files);
    dirs.retain(|&(module, dir)| {
        let ignored = modules.entry(module).or_insert_with(|| ignored(module));
        !is_ignored(module, dir, ignored)
    });
    dirs
}

fn every_package_dir(files: &[PathBuf]) -> BTreeSet<(&Path, &Path)> {
    files
        .iter()
        .filter(|file| file.extension().is_some_and(|extension| extension == "go"))
        .filter_map(|file| {
            let dir = file.parent()?;
            let module = dir.ancestors().find(|dir| dir.join("go.mod").is_file())?;
            is_vetted(module, dir).then_some((module, dir))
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

fn vet_package(platform: &rasp_go::Platform, root: &Path, dir: &Path) -> Option<Vec<Found>> {
    let texts = go_sources(dir).ok()?;
    let sources: Vec<_> = texts
        .iter()
        .map(|(name, text)| rasp_go::Source { name, text })
        .collect();
    Some(reported(root, dir, rasp_go::vet(platform, &sources)?))
}

fn reported(root: &Path, dir: &Path, findings: Vec<rasp_go::Finding>) -> Vec<Found> {
    findings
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

#[derive(Default)]
struct Untyped {
    found: Vec<Found>,
    unread: Vec<PathBuf>,
}

const CONTEXT: &str = "{{with context}}{{.GOOS}} {{.GOARCH}} {{.CgoEnabled}}{{range .BuildTags}} {{.}}{{end}}{{range .ToolTags}} {{.}}{{end}}{{range .ReleaseTags}} {{.}}{{end}}{{end}}";

fn context(command: &mut Command) -> Option<rasp_go::Platform> {
    let output = command
        .args(["list", "-find", "-f", CONTEXT, "unsafe"])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let context = String::from_utf8_lossy(&output.stdout);
    let mut words = context.split_whitespace();
    let (os, arch, cgo) = (words.next()?, words.next()?, words.next()?);
    let tags = words.map(str::to_owned).collect();
    Some(rasp_go::Platform::exact(os, arch, cgo == "true", tags))
}

fn platform() -> &'static rasp_go::Platform {
    static PLATFORM: OnceLock<rasp_go::Platform> = OnceLock::new();
    PLATFORM.get_or_init(|| {
        let outside_modules = go_binary().and_then(|go| {
            let mut command = Command::new(go);
            _ = command
                .current_dir(std::env::temp_dir())
                .env_remove("PWD")
                .env("GOTOOLCHAIN", "local")
                .env("GOWORK", "off");
            context(&mut command)
        });
        outside_modules.unwrap_or_else(|| rasp_go::Platform::named(|name| std::env::var(name).ok()))
    })
}

fn vet_without_go<'a>(
    platform: &rasp_go::Platform,
    root: &Path,
    dirs: impl Iterator<Item = &'a Path>,
) -> Untyped {
    let dirs: Vec<&Path> = dirs.collect();
    if dirs.is_empty() {
        return Untyped::default();
    }
    let vetted: Vec<_> = dirs
        .par_iter()
        .map(|dir| vet_package(platform, root, dir))
        .collect();
    let mut untyped = Untyped::default();
    for (dir, found) in dirs.into_iter().zip(vetted) {
        match found {
            Some(found) => untyped.found.extend(found),
            None => untyped.unread.push(dir.to_path_buf()),
        }
    }
    untyped
}

fn is_test(name: &str) -> bool {
    name.ends_with("_test.go")
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let mut linted = lint_modules(root, files, online);
    let (found, failed) = loose::vet(root, files);
    linted.found.extend(found);
    linted.failed.extend(failed);
    linted
}

fn is_about_comments(found: &Found) -> bool {
    matches!(&*found.rule, "govet/buildtag" | "govet/directive")
}

fn add_left_out(
    platform: &rasp_go::Platform,
    root: &Path,
    found: &mut Vec<Found>,
    left_out: Vec<Found>,
) {
    found.retain(|found| {
        !is_about_comments(found) || !loose::is_told_elsewhere(platform, root, &found.path)
    });
    let place = |found: &Found| (found.path.clone(), found.rule.clone(), found.line);
    let known: HashSet<_> = found.iter().map(place).collect();
    let left_out = left_out.into_iter();
    found.extend(left_out.filter(|found| !known.contains(&place(found))));
}

fn vet_writes(module: &Module<'_>) -> bool {
    static FLAGS: OnceLock<bool> = OnceLock::new();
    *FLAGS.get_or_init(|| {
        let flags = module.output(&["env", "GOFLAGS"]);
        flags.is_ok_and(|flags| String::from_utf8_lossy(&flags.stdout).contains("-mod=mod"))
    })
}

fn vet_module<'a>(
    mut module: Module<'a>,
    files: &[PathBuf],
    folders: &loose::Folders<'_>,
    unreadable: &mut Vec<FileFailure>,
) -> (Vetted, Module<'a>) {
    let mut vetted = vet_with(&module, &["./..."]);
    if vetted.as_ref().is_err_and(is_outside_work) {
        module.outside_work = true;
        vetted = vet_with(&module, &["./..."]);
    }
    let vetted = match vetted {
        Ok(vetted) if vetted.is_whole() => vetted,
        Ok(vetted) => partial::vet_importers(&module, files, vetted),
        Err(error) if error.to_string().contains(NOTHING_BUILT) => {
            let platform = module.platform();
            let (found, failed) = loose::vet_folders(platform, module.root, folders.clone());
            unreadable.extend(failed);
            Vetted {
                found,
                broken: None,
            }
        }
        Err(error) => partial::vet(&module, files, &error),
    };
    (vetted, module)
}

fn lint_modules(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let Some(go) = go_binary() else {
        let dirs = package_dirs(files);
        let mut untyped = vet_without_go(platform(), root, dirs.into_iter().map(|(_, dir)| dir));
        let folders = loose::packages(files).into_values().flatten().collect();
        let (left_out, failed) = loose::vet_left_out(platform(), root, folders);
        add_left_out(platform(), root, &mut untyped.found, left_out);
        let mut linted = Linted::from(untyped.found);
        linted.failed = untyped
            .unread
            .into_iter()
            .map(|dir| FileFailure {
                tool: Linter::Govet.tool(),
                path: partial::shown(root, &dir),
                reason: "its Go files cannot be read as one package".to_owned(),
                stopped: false,
            })
            .chain(failed)
            .collect();
        return linted;
    };
    let mut found = Vec::new();
    let mut failures = Vec::new();
    let mut unread = Vec::new();
    let mut unreadable = Vec::new();
    let mut packages = loose::packages(files);
    for dir in module_roots(files) {
        let folders = packages.remove(&*dir).unwrap_or_default();
        let module = Module {
            go: &go,
            root,
            dir: &dir,
            online,
            outside_work: false,
            platform: OnceLock::new(),
        };
        let mut vet = || vet_module(module.clone(), files, &folders, &mut unreadable);
        let ask = || rayon::join(|| tidy(&module), || module.platform());
        let ((mut vetted, used), (tidied, _)) = if vet_writes(&module) {
            (vet(), ask())
        } else {
            rayon::join(vet, ask)
        };
        let module = if used.outside_work { used } else { module };
        let (left_out, failed) = loose::vet_left_out(module.platform(), root, folders);
        add_left_out(module.platform(), root, &mut vetted.found, left_out);
        let told: HashSet<String> = unreadable
            .iter()
            .map(|failure: &FileFailure| failure.path.clone())
            .collect();
        let failed = failed.into_iter();
        unreadable.extend(failed.filter(|failure| !told.contains(&failure.path)));
        found.extend(
            vetted
                .found
                .into_iter()
                .filter(|found| found.rule != COMPILE || is_ours(&module, &found.path)),
        );
        match (tidied, vetted.broken) {
            (Ok(untidy), broken) => {
                found.extend(untidy);
                failures.extend(broken.map(|error| (dir, error)));
            }
            (Err(_), Some(error)) => {
                failures.push((dir, anyhow!("{error:#}; not checked that go.mod is tidy")));
            }
            (Err(error), None) => unread.push((dir, error)),
        }
    }
    let mut seen = HashSet::new();
    found.retain(|found| {
        found.rule != COMPILE
            || seen.insert((
                found.path.clone(),
                found.line,
                found.column,
                found.message.clone(),
            ))
    });
    let mut linted = Linted::from(found);
    let failure = |tool| {
        move |(module, error): (PathBuf, anyhow::Error)| FileFailure {
            tool,
            path: crate::engine::relative(root, &module.join("go.mod")),
            stopped: false,
            reason: format!("{error:#}"),
        }
    };
    let vet = failures.into_iter().map(failure(Linter::Govet.tool()));
    let tidy = unread.into_iter().map(failure(TIDY));
    linted.failed = vet.chain(unreadable).chain(tidy).collect();
    linted
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{COMPILE, compile_error};

    #[test]
    fn a_compile_error_is_read_whatever_vet_calls_itself() {
        let root = Path::new("/repo");
        for program in ["", "vet: ", "vet.exe: "] {
            let line = format!("{program}t/a.go:7:9: undefined: gone");
            let found = compile_error(root, root, &line, || None).unwrap();
            assert_eq!(
                (&*found.rule, &*found.path, found.line, found.column),
                (COMPILE, "t/a.go", 7, 9)
            );
            assert_eq!(found.message, "undefined: gone");
        }
    }
}
