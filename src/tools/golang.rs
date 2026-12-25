use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::missing::Absent;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use module::{Module, Tidied, WithCgo, built_files, tidy, vet};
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
    if let Some(path) = std::env::var_os("RASP_GO") {
        return Some(PathBuf::from(path));
    }
    let name = if cfg!(windows) { "go.exe" } else { "go" };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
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
    let Some(_working) = rasp_crash::working(VET, dir) else {
        return Vec::new();
    };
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

fn failure(root: &Path, module: &Path, tool: &'static str, error: &anyhow::Error) -> FileFailure {
    FileFailure {
        tool,
        path: crate::engine::relative(root, &module.join("go.mod")),
        reason: format!("{error:#}"),
    }
}

fn syntax_error(root: &Path, file: &Path) -> Option<Found> {
    let _working = rasp_crash::working(VET, file)?;
    let bytes = std::fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let Err(rasp_go::FormatError::Syntax(error)) =
        rasp_go::format(&text, rasp_go::Options::default())
    else {
        return None;
    };
    Some(Found {
        rule: COMPILE.to_owned(),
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

fn module_of(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|dir| dir.join("go.mod").is_file())
        .map(Path::to_path_buf)
}

const VET: &str = "go vet";
const COMPILE: &str = "govet/compile";
const SYNTAX: &str = "syntax error: ";

fn place(item: &Found) -> (String, usize, usize) {
    (item.path.clone(), item.line, item.column)
}

const TEMPLATE: &str = "in the template of a module";

fn is_template(path: &Path) -> bool {
    path.to_string_lossy().contains("{{")
}

fn has_template(manifest: &Path) -> bool {
    std::fs::read_to_string(manifest).is_ok_and(|text| {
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
    vet_without_types(root, &outside, &mut linted);
    let go = go_binary();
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
            let module = Module {
                go,
                dir: &dir,
                online,
                outside_workspace: AtomicBool::new(false),
            };
            lint_module(&module, root, &sources, manifest, &mut linted);
        } else {
            vet_without_types(root, &sources, &mut linted);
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

fn left_out(root: &Path, path: &Path) -> Option<FileFailure> {
    let reason = rasp_crash::left_out(VET, path)?;
    rasp_crash::tell(VET, path);
    Some(FileFailure {
        tool: VET,
        path: Some(crate::engine::relative(root, path))
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| ".".to_owned()),
        reason,
    })
}

fn vet_without_types(root: &Path, sources: &[&PathBuf], linted: &mut Linted) {
    let dirs: BTreeSet<&Path> = sources.iter().filter_map(|file| file.parent()).collect();
    let files = sources.iter().map(|file| file.as_path());
    let places = files.chain(dirs.iter().copied());
    linted
        .failed
        .extend(places.filter_map(|path| left_out(root, path)));
    let is_lost = |dir: &Path| rasp_crash::left_out(VET, dir).is_some();
    let lost = sources
        .iter()
        .filter(|file| file.parent().is_some_and(is_lost));
    linted
        .unlinted
        .extend(lost.map(|file| crate::engine::relative(root, file)));
    linted.found.par_extend(
        sources
            .par_iter()
            .filter_map(|file| syntax_error(root, file)),
    );
    linted.found.par_extend(
        dirs.into_par_iter()
            .flat_map_iter(|dir| vet_package(root, dir)),
    );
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

fn lint_module(
    module: &Module<'_>,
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
            vet_without_types(root, sources, linted);
            linted
                .unlinted
                .extend(sources.iter().map(|file| skip(root, file, "").path));
            return;
        }
    };
    if vetted.has_no_packages && sources.is_empty() {
        return;
    }
    if module.online {
        for missing in [Missing::Module, Missing::Toolchain] {
            vetted.problems.extend(vetted.missing.remove(&missing));
        }
    }
    if !vetted.missing.is_empty() {
        crate::skipped::tell_that_it_waits();
    }
    if !vetted.problems.is_empty() && vetted.found.is_empty() && vetted.left.is_empty() {
        linted
            .unlinted
            .extend(sources.iter().map(|file| skip(root, file, "").path));
    }
    let with_error: HashSet<String> = vetted.found.iter().map(|item| item.path.clone()).collect();
    linted.found.extend(vetted.found);
    let with_cgo = built
        .as_ref()
        .map(|built| WithCgo::of(module, sources, built));
    linted.skipped.extend(sources.iter().filter_map(|file| {
        let why = vetted
            .all_left
            .or_else(|| {
                let folder = dunce::simplified(file.parent()?);
                vetted.left.get(folder).copied()
            })
            .or_else(|| {
                let is_built = built.as_ref()?.contains(dunce::simplified(file));
                (!is_built).then(|| Some(with_cgo.as_ref()?.why_not(file)))?
            })?;
        let skipped = skip(root, file, why);
        (!with_error.contains(&skipped.path)).then_some(skipped)
    }));
    let is_unloaded = |file: &Path| {
        let path = crate::engine::relative(root, file);
        let mut skipped = linted.skipped.iter();
        skipped.any(|found| found.reason == Missing::Module.reason() && found.path == path)
    };
    let unloaded: Vec<&PathBuf> = if vetted.missing.contains_key(&Missing::Module) {
        let sources = sources.iter().copied();
        sources.filter(|file| is_unloaded(file)).collect()
    } else {
        Vec::new()
    };
    vet_without_types(root, &unloaded, linted);
    let is_loaded = vetted.problems.is_empty()
        && !vetted.missing.contains_key(&Missing::Module)
        && !vetted.missing.contains_key(&Missing::Toolchain);
    let is_left = vetted.all_left.is_some() && vetted.missing.is_empty();
    if let Some(line) = vetted.missing.remove(&Missing::Toolchain) {
        let mut unvetted: Vec<PathBuf> = linted
            .skipped
            .extract_if(.., |file| file.reason == Missing::Toolchain.reason())
            .map(|file| root.join(file.path))
            .chain(selected)
            .collect();
        if unvetted.is_empty() {
            unvetted.extend(sources.iter().map(|file| (*file).clone()));
        }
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
