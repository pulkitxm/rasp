use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};

use super::lint_cache::Linted;
use super::missing::Absent;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use module::{Module, NO_MODULE_LINE, Tidied, Vetted, WithCgo, built_files, tidy, vet};
use packages::NOT_LOADED;
use vet_output::Missing;

mod loose;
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
        .find(|dir| dir.join("go.mod").is_file())
        .map(Path::to_path_buf)
}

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
        if is_source && loose::is_left_out(root, module.as_deref(), folder) {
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
    if !outside.is_empty() {
        let checked = loose::vet(loose::platform(), root, loose::folders(outside));
        add_untyped(&mut linted, checked);
    }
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
                platform: OnceLock::new(),
            };
            lint_module(&module, root, &sources, manifest, &mut linted);
        } else {
            let platform = loose::platform();
            let folders = loose::folders(sources.iter().copied());
            let left_out = loose::vet_left_out(platform, root, &dir, folders.clone());
            add_untyped(&mut linted, loose::vet_package(platform, root, folders));
            add_untyped(&mut linted, left_out);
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

fn is_about_comments(found: &Found) -> bool {
    matches!(&*found.rule, "govet/buildtag" | "govet/directive")
}

fn add_untyped(linted: &mut Linted, untyped: Linted) {
    let with_error: HashSet<&str> = linted
        .found
        .iter()
        .filter(|item| item.rule == COMPILE)
        .map(|item| &*item.path)
        .collect();
    let known: HashSet<_> = linted
        .found
        .iter()
        .map(|item| (item.rule.clone(), place(item)))
        .collect();
    let new: Vec<Found> = untyped
        .found
        .into_iter()
        .filter(|item| item.rule != COMPILE || !with_error.contains(&*item.path))
        .filter(|item| !known.contains(&(item.rule.clone(), place(item))))
        .collect();
    linted.found.extend(new);
    linted.failed.extend(untyped.failed);
    linted.skipped.extend(untyped.skipped);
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

fn without_hidden_comments(module: &Module<'_>, root: &Path, mut found: Vec<Found>) -> Vec<Found> {
    if found.iter().any(is_about_comments) {
        found.retain(|item| {
            !is_about_comments(item) || loose::is_built(module.platform(), root, &item.path)
        });
    }
    found
}

fn leave_refused(
    vetted: &mut Vetted,
    module: &Module<'_>,
    sources: &[&PathBuf],
    built: Option<&HashSet<PathBuf>>,
) {
    let refused = built.map(|built| loose::refused(module, sources, built));
    for dir in refused.into_iter().flatten() {
        _ = vetted.left.entry(dir).or_insert(NOT_LOADED);
    }
}

fn without_types<'a>(
    vetted: &Vetted,
    built: Option<&HashSet<PathBuf>>,
    sources: &[&'a PathBuf],
    is_unread: bool,
) -> (loose::Folders<'a>, loose::Folders<'a>) {
    let is_left = |file: &Path| {
        is_unread
            || vetted.all_left.is_some_and(|why| why != NO_MODULE_LINE)
            || file
                .parent()
                .is_some_and(|dir| vetted.left.contains_key(dunce::simplified(dir)))
    };
    let is_unbuilt = |file: &Path| {
        vetted.all_left != Some(NO_MODULE_LINE)
            && built.is_none_or(|built| !built.contains(dunce::simplified(file)))
    };
    (
        loose::folders(sources.iter().copied().filter(|file| is_left(file))),
        loose::folders(sources.iter().copied().filter(|file| is_unbuilt(file))),
    )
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
            let folders = loose::folders(sources.iter().copied());
            add_untyped(linted, loose::vet_package(module.platform(), root, folders));
            linted
                .failed
                .push(failure(root, module.dir, "go vet", &error));
            linted
                .unlinted
                .extend(sources.iter().map(|file| skip(root, file, "").path));
            return;
        }
    };
    vetted.take_what_reaches(sources);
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
    let is_unread =
        !vetted.problems.is_empty() && vetted.found.is_empty() && vetted.left.is_empty();
    if is_unread {
        linted
            .unlinted
            .extend(sources.iter().map(|file| skip(root, file, "").path));
    }
    let mut told: HashSet<String> = vetted.found.iter().map(|item| item.path.clone()).collect();
    leave_refused(&mut vetted, module, sources, built.as_ref());
    let found = std::mem::take(&mut vetted.found);
    linted
        .found
        .extend(without_hidden_comments(module, root, found));
    let (left, unbuilt) = without_types(&vetted, built.as_ref(), sources, is_unread);
    if !left.is_empty() {
        add_untyped(linted, loose::vet_package(module.platform(), root, left));
    }
    if !unbuilt.is_empty() {
        let checked = loose::vet_left_out(module.platform(), root, module.dir, unbuilt);
        add_untyped(linted, checked);
    }
    told.extend(linted.skipped.iter().map(|file| file.path.clone()));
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
        (!told.contains(&skipped.path)).then_some(skipped)
    }));
    let is_loaded = vetted.problems.is_empty()
        && !vetted.missing.contains_key(&Missing::Module)
        && !vetted.missing.contains_key(&Missing::Toolchain);
    let is_all_left = vetted.all_left.is_some() && vetted.missing.is_empty();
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
    if !is_loaded || is_all_left {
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
