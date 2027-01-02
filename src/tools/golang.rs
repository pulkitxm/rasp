use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::sync::atomic::Ordering;

use anyhow::{Context as _, Result, anyhow};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::missing::Absent;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use crate::text::Text;
use module::{Module, Tidied, WithCgo, built_files, stay_offline, stay_with_this_go, tidy, vet};
use vet_output::Missing;

mod module;
mod packages;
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
    let from_here = |path: PathBuf| std::path::absolute(&path).unwrap_or(path);
    if let Some(path) = crate::variables::path("RASP_GO") {
        let is_name = path.components().count() < 2;
        return Some(if is_name { path } else { from_here(path) });
    }
    let name = if cfg!(windows) { "go.exe" } else { "go" };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .map(from_here)
}

fn untidy(root: &Path, module: &Path) -> Found {
    Found {
        rule: "gomod/tidy".into(),
        severity: Severity::Error,
        path: crate::engine::relative(root, &module.join("go.mod")).into(),
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message: "go.mod or go.sum is not tidy; run `go mod tidy`".into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

fn is_vetted(module: &Path, dir: &Path) -> bool {
    dir.strip_prefix(module).map_or(true, |dir| {
        dir.components().all(|part| {
            let name = part.as_os_str().to_string_lossy();
            !name.starts_with(['.', '_']) && name != "testdata" && name != "vendor"
        })
    })
}

struct GoSource {
    name: String,
    text: String,
    illegal: Option<(usize, usize)>,
}

fn illegal_place(bytes: &[u8]) -> Option<(usize, usize)> {
    let end = std::str::from_utf8(bytes).err()?.valid_up_to();
    let mut lines = bytes.get(..end)?.split(|byte| *byte == b'\n').rev();
    let column = lines.next()?.len() + 1;
    Some((lines.count() + 1, column))
}

fn go_sources(dir: &Path) -> Result<Vec<GoSource>> {
    let mut sources = Vec::new();
    let entries = match rasp_write::list(dir) {
        Err(error) if crate::skipped::was_removed(dir, &error) => return Ok(sources),
        entries => entries.context("the folder cannot be listed")?,
    };
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_go(&name) && entry.path().is_file() {
            let bytes = match rasp_write::read(&entry.path()) {
                Err(error) if crate::skipped::was_removed(&entry.path(), &error) => continue,
                bytes => bytes.with_context(|| format!("{name} cannot be read"))?,
            };
            sources.push(GoSource {
                name,
                text: String::from_utf8_lossy(&bytes).into_owned(),
                illegal: illegal_place(&bytes),
            });
        }
    }
    sources.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(sources)
}

fn ignored(module: &Path) -> Vec<String> {
    let text = rasp_write::own_text(&module.join("go.mod")).unwrap_or_default();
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

fn is_disabled(file: &Path) -> bool {
    file.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(['_', '.']))
}

type Platform<'a> = LazyLock<rasp_go::Platform, Box<dyn FnOnce() -> rasp_go::Platform + Send + 'a>>;

fn platform(go: Option<&Path>, root: &Path) -> rasp_go::Platform {
    const NAMES: [&str; 4] = ["GOOS", "GOARCH", "CGO_ENABLED", "GOFLAGS"];
    let written = go
        .and_then(|go| {
            let mut command = Command::new(go);
            stay_offline(&mut command);
            stay_with_this_go(&mut command);
            _ = command.arg("env").args(NAMES).current_dir(root);
            crate::child::unlimited(&mut command).ok()
        })
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    rasp_go::Platform::named(|name| match &written {
        Some(written) => {
            let index = NAMES.iter().position(|known| *known == name)?;
            written.lines().nth(index).map(str::to_owned)
        }
        None => std::env::var(name).ok(),
    })
}

fn add_illegal(findings: &mut Vec<rasp_go::Finding>, file: &str, (line, column): (usize, usize)) {
    let is_error =
        |finding: &rasp_go::Finding| finding.file == file && finding.analyzer == "compile";
    let is_earlier = |finding: &rasp_go::Finding| (finding.line, finding.column) < (line, column);
    if findings
        .iter()
        .any(|finding| is_error(finding) && is_earlier(finding))
    {
        return;
    }
    findings.retain(|finding| !is_error(finding));
    findings.push(rasp_go::Finding {
        file: file.to_owned(),
        line,
        column,
        analyzer: "compile",
        message: "illegal UTF-8 encoding".to_owned(),
    });
}

fn vet_package(
    platform: &rasp_go::Platform,
    root: &Path,
    dir: &Path,
    files: &[&PathBuf],
) -> Result<Vec<Found>> {
    let Some(_working) = rasp_crash::working(VET, dir) else {
        return Ok(Vec::new());
    };
    let texts = go_sources(dir)?;
    let asked: HashSet<_> = files.iter().filter_map(|file| file.file_name()).collect();
    let sources: Vec<_> = texts
        .iter()
        .map(|GoSource { name, text, .. }| rasp_go::Source { name, text })
        .collect();
    let mut findings = rasp_go::vet(platform, &sources)
        .ok_or_else(|| anyhow!("the thread that checks them could not be started"))?;
    for (file, source) in texts.iter().zip(&sources) {
        if let Some(place) = file.illegal
            && !rasp_go::is_never_built(source)
        {
            add_illegal(&mut findings, &file.name, place);
        }
    }
    Ok(findings
        .into_iter()
        .filter(|finding| asked.contains(std::ffi::OsStr::new(&finding.file)))
        .map(|finding| Found {
            rule: format!("govet/{}", finding.analyzer).into(),
            severity: Severity::Error,
            path: crate::engine::relative(root, &dir.join(&finding.file)).into(),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.column,
            message: finding.message.into(),
            has_fix: false,
            fixes: Vec::new(),
        })
        .collect())
}

fn failure(root: &Path, module: &Path, tool: &'static str, error: &anyhow::Error) -> FileFailure {
    FileFailure {
        tool,
        path: crate::engine::relative(root, &module.join("go.mod")),
        reason: format!("{error:#}"),
    }
}

fn module_of(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|dir| rasp_write::is_there(&dir.join("go.mod")))
        .map(Path::to_path_buf)
}

const VET: &str = "go vet";
pub(super) const COMPILE: &str = "govet/compile";
const COMMENTS: [&str; 2] = ["govet/buildtag", "govet/directive"];

pub(super) fn waits_for_the_build(reason: &str) -> bool {
    let broken = [
        vet_output::NOT_COMPILED,
        packages::NOT_REACHED,
        packages::NOT_LOADED,
    ];
    let missing = [
        Missing::Module,
        Missing::Toolchain,
        Missing::Embedded,
        Missing::System,
        Missing::CLibrary,
    ];
    broken.contains(&reason) || missing.iter().any(|missing| missing.reason() == reason)
}

const SYNTAX: &str = "syntax error: ";

fn place(item: &Found) -> (Text, usize, usize) {
    (item.path.clone(), item.line, item.column)
}

fn is_left_out(root: &Path, item: &Found) -> bool {
    let path = Path::new(&item.path);
    let is_inside = path
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    item.rule != COMPILE
        && is_inside
        && crate::engine::is_in_pruned_dir(root, &root.join(path), false)
}

const OUTSIDE: &str = "outside a Go module, so checked without types";
const TEMPLATE: &str = "in the template of a module";

fn is_template(path: &Path) -> bool {
    path.to_string_lossy().contains("{{")
}

fn has_template(manifest: &Path) -> bool {
    rasp_write::own_text(manifest).is_some_and(|text| {
        text.lines()
            .filter_map(|line| line.split("//").next())
            .any(|line| line.contains("{{"))
    })
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], online: bool) -> Linted {
    let mut linted = Linted::default();
    let mut modules: BTreeMap<PathBuf, Vec<&PathBuf>> = BTreeMap::new();
    let mut outside = Vec::new();
    let mut known: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    for file in files {
        let Some(folder) = file.parent() else {
            continue;
        };
        let module = known.entry(folder).or_insert_with(|| module_of(folder));
        let is_source = file.extension().is_some_and(|extension| extension == "go");
        let top = module.as_deref().unwrap_or(root);
        if is_source && !is_vetted(top, folder) {
            linted
                .skipped
                .push(skip(root, file, "in a folder that go vet leaves out"));
        } else if is_source && is_template(Path::new(&crate::engine::relative(root, file))) {
            linted.skipped.push(skip(root, file, TEMPLATE));
        } else if let Some(module) = module {
            let sources = modules.entry(module.clone()).or_default();
            if is_source {
                sources.push(file);
            }
        } else if is_source {
            outside.push(file);
        }
    }
    let go = go_binary();
    let platform: Platform<'_> = LazyLock::new(Box::new(|| platform(go.as_deref(), root)));
    vet_without_types(&platform, root, &outside, &mut linted);
    let unlinted: HashSet<&String> = linted.unlinted.iter().collect();
    linted.skipped.extend(
        outside
            .iter()
            .map(|file| skip(root, file, OUTSIDE))
            .filter(|file| !unlinted.contains(&file.path)),
    );
    let mut without_go = Vec::new();
    for (dir, sources) in modules {
        let manifest = dir.join("go.mod");
        let is_template =
            is_template(Path::new(&crate::engine::relative(root, &dir))) || has_template(&manifest);
        let manifest = files.contains(&manifest).then_some(manifest);
        if is_template {
            linted
                .skipped
                .extend(sources.iter().map(|file| skip(root, file, TEMPLATE)));
        } else if let Some(go) = &go {
            let module = Module::new(go, &dir, online);
            lint_module(&module, &platform, root, &sources, manifest, &mut linted);
        } else {
            vet_without_types(&platform, root, &sources, &mut linted);
            without_go.extend(sources.iter().map(|file| (*file).clone()));
            without_go.extend(manifest);
        }
    }
    if !without_go.is_empty() {
        linted.absent.push(Absent::go(without_go));
    }
    let explained: HashSet<_> = linted
        .found
        .iter()
        .filter(|item| item.rule == COMPILE && !item.message.starts_with(SYNTAX))
        .map(place)
        .collect();
    let mut seen = HashSet::new();
    linted.found.retain(|item| {
        let is_asked_for = root
            .join(&item.path)
            .parent()
            .is_some_and(|folder| known.contains_key(folder));
        if !is_asked_for && is_left_out(root, item) {
            return false;
        }
        let place = place(item);
        let is_said_already =
            item.rule == COMPILE && item.message.starts_with(SYNTAX) && explained.contains(&place);
        !is_said_already && seen.insert((place, item.rule.clone(), item.message.clone()))
    });
    linted
}

fn skip(root: &Path, file: &Path, reason: &str) -> Skipped {
    Skipped::new(&crate::engine::relative(root, file), reason)
}

fn left_out(root: &Path, dir: &Path) -> Option<FileFailure> {
    let reason = rasp_crash::left_out(VET, dir)?;
    rasp_crash::tell(VET, dir);
    Some(FileFailure {
        tool: VET,
        path: folder_name(root, dir),
        reason,
    })
}

fn folder_name(root: &Path, dir: &Path) -> String {
    Some(crate::engine::relative(root, dir))
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| ".".to_owned())
}

fn vet_without_types(
    platform: &Platform<'_>,
    root: &Path,
    sources: &[&PathBuf],
    linted: &mut Linted,
) {
    if sources.is_empty() {
        return;
    }
    let platform = &**platform;
    let mut dirs: BTreeMap<&Path, Vec<&PathBuf>> = BTreeMap::new();
    for file in sources {
        if let Some(dir) = file.parent() {
            dirs.entry(dir).or_default().push(file);
        }
    }
    for (dir, files) in &dirs {
        if let Some(failure) = left_out(root, dir) {
            linted.failed.push(failure);
            let files = files.iter();
            linted
                .unlinted
                .extend(files.map(|file| crate::engine::relative(root, file)));
        }
    }
    let broken: HashSet<(Text, usize)> = linted
        .found
        .iter()
        .filter(|item| item.rule == COMPILE)
        .map(|item| (item.path.clone(), item.line))
        .collect();
    let results: Vec<Result<Vec<Found>>> = dirs
        .par_iter()
        .map(|(dir, files)| vet_package(platform, root, dir, files))
        .collect();
    for ((dir, files), result) in dirs.iter().zip(results) {
        match result {
            Ok(found) => linted.found.extend(found.into_iter().filter(|item| {
                item.rule != COMPILE || !broken.contains(&(item.path.clone(), item.line))
            })),
            Err(error) => {
                linted.failed.push(FileFailure {
                    tool: VET,
                    path: folder_name(root, dir),
                    reason: format!("its Go files were not checked: {error:#}"),
                });
                let files = files.iter();
                linted
                    .unlinted
                    .extend(files.map(|file| crate::engine::relative(root, file)));
            }
        }
    }
}

fn note_missing(manifest: &str, missing: Missing, line: &str) {
    super::note(match missing {
        Missing::Module => format!(
            "go vet could not load the modules that {manifest} needs, so its Go files were not fully linted: {line}; rasp lint runs Go offline, so run `go mod download` first or pass --online"
        ),
        Missing::Toolchain => return,
        Missing::Embedded => format!(
            "go vet could not load every package of {manifest}: {line}; build the embedded files first"
        ),
        Missing::System => format!(
            "go vet could not load every package of {manifest}: {line}; set GOOS to lint the Go files of another system, or CGO_ENABLED=1 with a C compiler to lint those that use cgo"
        ),
        Missing::CLibrary => format!(
            "go vet could not build every package of {manifest}: {line}; install what is missing"
        ),
    });
}

fn waiting_for_go(
    root: &Path,
    sources: &[&PathBuf],
    selected: Option<PathBuf>,
    linted: &mut Linted,
) -> Vec<PathBuf> {
    let mut waiting: Vec<PathBuf> = linted
        .skipped
        .extract_if(.., |file| file.reason == Missing::Toolchain.reason())
        .map(|file| root.join(file.path))
        .chain(selected)
        .collect();
    if waiting.is_empty() {
        waiting.extend(sources.iter().map(|file| (*file).clone()));
    }
    waiting
}

fn is_current(
    root: &Path,
    sources: &[&PathBuf],
    built: Option<&HashSet<PathBuf>>,
) -> impl Fn(&Found) -> bool {
    let left_out: HashSet<String> = built
        .iter()
        .flat_map(|built| {
            let is_built = |file: &PathBuf| built.contains(dunce::simplified(file));
            sources.iter().filter(move |file| !is_built(file))
        })
        .map(|file| skip(root, file, "").path)
        .collect();
    move |item| {
        !COMMENTS.contains(&&*item.rule)
            || !left_out.contains(item.path.as_str()) && root.join(&item.path).exists()
    }
}

fn lint_module(
    module: &Module<'_>,
    platform: &Platform<'_>,
    root: &Path,
    sources: &[&PathBuf],
    selected: Option<PathBuf>,
    linted: &mut Linted,
) {
    let manifest = crate::engine::relative(root, &module.dir.join("go.mod"));
    let (built, vetted) = rayon::join(|| built_files(module), || vet(module, root));
    let built = if module.outside_workspace.load(Ordering::Relaxed) {
        built_files(module)
    } else {
        built
    };
    let mut vetted = match vetted {
        Ok(vetted) => vetted,
        Err(error) => {
            linted.failed.push(failure(root, module.dir, VET, &error));
            linted
                .unlinted
                .extend(sources.iter().map(|file| skip(root, file, "").path));
            vet_without_types(platform, root, sources, linted);
            return;
        }
    };
    if vetted.has_no_packages && sources.is_empty() {
        if needs_modules(module.dir) {
            check_tidy(module, root, manifest, linted);
        }
        return;
    }
    let is_left = sources.iter().any(|file| vetted.why_left(file).is_some());
    vetted.take_errors_above_the_root(is_left || selected.is_some());
    if module.online {
        for missing in [Missing::Module, Missing::Toolchain] {
            vetted.problems.extend(vetted.missing.remove(&missing));
        }
    }
    if !vetted.missing.is_empty() {
        crate::skipped::tell_that_it_waits();
    }
    let mut unchecked: Vec<&PathBuf> = Vec::new();
    if !vetted.problems.is_empty() && vetted.found.is_empty() && vetted.left.is_empty() {
        linted
            .unlinted
            .extend(sources.iter().map(|file| skip(root, file, "").path));
        unchecked.extend(sources);
    }
    let with_error: HashSet<String> = vetted
        .found
        .iter()
        .filter(|item| item.rule == COMPILE)
        .map(|item| item.path.to_string())
        .collect();
    let is_current = is_current(root, sources, built.as_ref());
    linted.found.extend(
        std::mem::take(&mut vetted.found)
            .into_iter()
            .filter(is_current),
    );
    let with_cgo = built
        .as_ref()
        .map(|built| WithCgo::of(module, sources, built));
    for file in sources {
        let why = vetted.why_left(file).or_else(|| {
            let is_built = built.as_ref()?.contains(dunce::simplified(file));
            (!is_built).then(|| Some(with_cgo.as_ref()?.why_not(file)))?
        });
        let Some(why) = why else {
            continue;
        };
        unchecked.push(file);
        let skipped = skip(root, file, why);
        if !with_error.contains(&skipped.path) {
            linted.skipped.push(skipped);
        }
    }
    let ignored = ignored(module.dir);
    unchecked.retain(|file| {
        let folder = file.parent().unwrap_or(module.dir);
        !is_disabled(file) && !is_ignored(module.dir, folder, &ignored)
    });
    vet_without_types(platform, root, &unchecked, linted);
    let is_loaded = vetted.problems.is_empty()
        && !vetted.missing.contains_key(&Missing::Module)
        && !vetted.missing.contains_key(&Missing::Toolchain);
    let is_left = vetted.all_left.is_some() && vetted.missing.is_empty();
    if let Some(line) = vetted.missing.remove(&Missing::Toolchain) {
        let unvetted = waiting_for_go(root, sources, selected, linted);
        linted
            .absent
            .push(Absent::newer_go(&manifest, &line, unvetted));
    }
    for (missing, line) in &vetted.missing {
        note_missing(&manifest, *missing, line);
    }
    linted.failed.extend(
        vetted
            .problems
            .into_iter()
            .map(|problem| failure(root, module.dir, "go vet", &anyhow!(problem))),
    );
    if !is_loaded || is_left {
        return;
    }
    if built.is_none() {
        super::note(format!(
            "`go list` did not say which Go files of {manifest} belong to the build, so files left out of it are not counted"
        ));
    }
    check_tidy(module, root, manifest, linted);
}

fn needs_modules(module: &Path) -> bool {
    module.join("go.sum").exists()
        || rasp_write::own_text(&module.join("go.mod"))
            .is_some_and(|text| text.lines().any(|line| line.starts_with("require")))
}

fn check_tidy(
    module: &Module<'_>,
    root: &Path,
    manifest: impl std::fmt::Display,
    linted: &mut Linted,
) {
    match tidy(module) {
        Ok(Tidied::Yes) => {}
        Ok(Tidied::No) => linted.found.push(untidy(root, module.dir)),
        Ok(Tidied::Unknown(why)) => {
            super::note(format!(
                "rasp could not check whether {manifest} is tidy: {why}"
            ));
        }
        Err(error) => linted
            .failed
            .push(failure(root, module.dir, "go mod tidy", &error)),
    }
}
