mod discover;
mod elsewhere;
pub(crate) mod glob;
#[cfg(feature = "js")]
pub(crate) mod js;
#[cfg(feature = "python")]
mod python;
pub(crate) mod report;
mod rust;
pub(crate) mod settings;
mod units;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use clap::{Args, ValueEnum};

#[cfg(feature = "js")]
pub(crate) use self::js::{chain_too_long, is_too_deep, with_room};
use self::report::{Report, Reporter};
pub(crate) use self::units::{Unit, units};
use crate::style::plural;
use crate::write::Fix;

const ENGINE: &str = "deadcode";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub(crate) enum Lang {
    Js,
    Python,
    Rust,
}

#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
pub(crate) struct DeadcodeArgs {
    #[arg(
        help = "Directories or files to analyze (Python files given here also act as whitelists); defaults to the project root"
    )]
    paths: Vec<PathBuf>,
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        help = "Languages to analyze, defaults to every language found"
    )]
    lang: Vec<Lang>,
    #[arg(long, value_enum, default_value = "symbols", help = "Output format")]
    reporter: Reporter,
    #[arg(long, help = "Remove unused exports and dependencies in place")]
    fix: bool,
    #[arg(
        long = "fix-type",
        value_delimiter = ',',
        value_name = "TYPE",
        help = "Only fix these issue types: exports, types, dependencies, devDependencies, files"
    )]
    fix_type: Vec<String>,
    #[arg(long, help = "Let --fix delete unused files")]
    allow_remove_files: bool,
    #[arg(
        long,
        help = "JS: analyze only production code (production entries, no tests, no devDependencies)"
    )]
    production: bool,
    #[arg(
        long,
        help = "JS: only count dependencies listed in each workspace itself"
    )]
    strict: bool,
    #[arg(long, help = "JS: report unused exports of entry files too")]
    include_entry_exports: bool,
    #[arg(
        long,
        short = 'W',
        value_name = "NAME",
        help = "JS: only report issues for this workspace (name or directory)"
    )]
    workspace: Option<String>,
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "TYPE",
        help = "JS: report only these issue types"
    )]
    include: Vec<String>,
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "TYPE",
        help = "JS: skip these issue types"
    )]
    exclude: Vec<String>,
    #[arg(long, help = "JS: report only dependency issues")]
    dependencies: bool,
    #[arg(long, help = "JS: report only export issues")]
    exports: bool,
    #[arg(long, help = "JS: report only unused files")]
    files: bool,
    #[arg(
        long,
        short = 'c',
        value_name = "FILE",
        help = "JS: path to a knip config (knip.json, knip.jsonc, knip.ts)"
    )]
    config: Option<PathBuf>,
    #[arg(long, help = "Exit 0 even when issues are found")]
    pub(crate) no_exit_code: bool,
    #[arg(
        long,
        value_name = "N",
        help = "Exit 0 when the number of issues is at most N"
    )]
    max_issues: Option<usize>,
    #[arg(
        long,
        default_value_t = 0,
        value_name = "N",
        value_parser = clap::value_parser!(u8).range(0..=100),
        help = "Python: minimum confidence (0-100) for reported code"
    )]
    min_confidence: u8,
    #[arg(long, help = "Python: sort unused code by size")]
    sort_by_size: bool,
    #[arg(long, help = "Python: print a whitelist for the reported code")]
    make_whitelist: bool,
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "PATTERN",
        help = "Python: names to ignore (fnmatch patterns)"
    )]
    ignore_names: Vec<String>,
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "PATTERN",
        help = "Python: decorators whose functions and classes are ignored"
    )]
    ignore_decorators: Vec<String>,
    #[arg(
        long = "exclude-path",
        value_delimiter = ',',
        value_name = "PATTERN",
        help = "Python: paths to skip (fnmatch patterns)"
    )]
    exclude_paths: Vec<String>,
    #[arg(long, help = "Python: skip the dependency checks")]
    no_deps: bool,
    #[arg(long, help = "Print timing and counts to stderr")]
    stats: bool,
}

static TOO_DEEP: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn too_deep(path: &Path, reason: &str) {
    let file = crate::skipped::shown(path);
    _ = TOO_DEEP
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!("{file} is {reason}"));
}

fn refuse_too_deep() -> Result<()> {
    let files = std::mem::take(&mut *TOO_DEEP.lock().unwrap_or_else(PoisonError::into_inner));
    if let Some(file) = files.first() {
        anyhow::bail!("{file}, too deep to analyze");
    }
    Ok(())
}

struct Target {
    lang: Lang,
    root: PathBuf,
    discovered: bool,
    python_paths: Option<Vec<PathBuf>>,
    elsewhere: Vec<PathBuf>,
}

impl Target {
    const fn at(lang: Lang, root: PathBuf, discovered: bool) -> Self {
        Self {
            lang,
            root,
            discovered,
            python_paths: None,
            elsewhere: Vec::new(),
        }
    }
}

pub(crate) fn read_text(path: impl AsRef<Path>) -> std::io::Result<String> {
    let path = path.as_ref();
    crate::skipped::named(path, crate::engine::read_text(path))
}

fn read_everything(err: &mut dyn std::io::Write, label: &str) -> Result<bool> {
    let all = crate::skipped::unread_so_far().is_empty();
    if !all {
        writeln!(
            err,
            "rasp deadcode: removed nothing from {label}, because code that rasp cannot read may use it"
        )?;
    }
    Ok(all)
}

#[cfg(feature = "js")]
fn say_named(
    err: &mut dyn std::io::Write,
    args: &DeadcodeArgs,
    named: &[PathBuf],
    cwd: &Path,
) -> Result<()> {
    let is_asked = args.fix_type.is_empty() || args.fix_type.iter().any(|kind| kind == "files");
    if named.is_empty() || !args.allow_remove_files || !is_asked {
        return Ok(());
    }
    let paths: Vec<String> = named
        .iter()
        .map(|path| crate::engine::relative(cwd, path))
        .collect();
    writeln!(
        err,
        "rasp deadcode: kept {} that other files name: {}",
        plural(named.len(), "unused file"),
        paths.join(", ")
    )?;
    Ok(())
}

fn python_across(folders: &[&Path]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut roots = Vec::new();
    let mut files = BTreeSet::new();
    for folder in folders {
        let mut nested = discover::nested(folder, &[Lang::Python]);
        files.extend(nested.python_files);
        if discover::has_manifest(folder, Lang::Python) {
            roots.push(folder.to_path_buf());
        } else {
            roots.append(nested.roots.entry(Lang::Python).or_default());
        }
    }
    (discover::shallowest(roots), files.into_iter().collect())
}

fn python_targets(base: &Path, roots: Vec<PathBuf>, files: Vec<PathBuf>) -> Vec<Target> {
    let loose = discover::has_loose(&files, &roots).then(|| Target {
        python_paths: Some(files),
        elsewhere: roots.clone(),
        ..Target::at(Lang::Python, base.to_path_buf(), true)
    });
    let projects = roots
        .into_iter()
        .map(|root| Target::at(Lang::Python, root, true));
    projects.chain(loose).collect()
}

fn projects_of(
    folder: &Path,
    requested: &[Lang],
    named: &[Lang],
    looks_deeper: bool,
) -> Vec<Target> {
    let others = |langs: &[Lang]| -> Vec<Lang> {
        langs
            .iter()
            .copied()
            .filter(|&lang| lang != Lang::Python)
            .collect()
    };
    let here = |lang: Lang| Target::at(lang, folder.to_path_buf(), false);
    let own: Vec<Lang> = requested
        .iter()
        .copied()
        .filter(|&lang| discover::has_manifest(folder, lang))
        .collect();
    if !own.is_empty() {
        return others(&own).into_iter().map(here).collect();
    }
    if !looks_deeper {
        return Vec::new();
    }
    let mut roots = discover::nested(folder, &others(requested)).roots;
    let mut found = Vec::new();
    for lang in others(requested) {
        match roots.remove(&lang) {
            Some(roots) => found.extend(roots.into_iter().map(|root| Target::at(lang, root, true))),
            None if named.contains(&lang) => found.push(here(lang)),
            None => {}
        }
    }
    found
}

fn project_root(args: &DeadcodeArgs, target: &Target) -> Option<PathBuf> {
    #[cfg(not(feature = "js"))]
    let _ = args;
    match target.lang {
        #[cfg(feature = "js")]
        Lang::Js if !target.discovered => js::root_of(&target.root, args.config.as_deref()).ok(),
        Lang::Rust => rust::manifest_root(&target.root),
        _ => Some(target.root.clone()),
    }
}

fn is_part_of_another(target: &Target, root: &Path) -> bool {
    #[cfg(not(feature = "js"))]
    let _ = root;
    match target.lang {
        #[cfg(feature = "js")]
        Lang::Js => target.discovered || !js::is_own_project(&root.join("package.json")),
        _ => false,
    }
}

fn once_each(args: &DeadcodeArgs, found: Vec<Target>) -> Vec<Target> {
    let (python, others): (Vec<Target>, Vec<Target>) = found
        .into_iter()
        .partition(|target| target.lang == Lang::Python);
    let (mut projects, nowhere): (Vec<_>, Vec<_>) = others
        .into_iter()
        .map(|target| (project_root(args, &target), target))
        .partition(|(root, _)| root.is_some());
    let mut kept: Vec<(Option<PathBuf>, Target)> = Vec::new();
    projects.sort_by_key(|(root, _)| root.as_ref().map(|root| root.components().count()));
    for (root, target) in projects.into_iter().chain(nowhere) {
        let is_known = kept.iter().any(|(known, other)| {
            other.lang == target.lang
                && match (&root, known) {
                    (Some(root), Some(known)) if is_part_of_another(&target, root) => {
                        root.starts_with(known)
                    }
                    (Some(root), Some(known)) => root == known,
                    (None, _) => true,
                    (Some(_), None) => false,
                }
        });
        if !is_known {
            kept.push((root, target));
        }
    }
    let mut all: Vec<Target> = kept.into_iter().map(|(_, target)| target).collect();
    all.extend(python);
    all.sort_by_key(|target| target.lang);
    all
}

fn targets(args: &DeadcodeArgs, base: &Path, paths: &[PathBuf]) -> Vec<Target> {
    let explicit_python = paths
        .iter()
        .any(|p| p.is_file() && p.extension().is_some_and(|e| e == "py"));
    let folders: Vec<&Path> = paths
        .iter()
        .map(PathBuf::as_path)
        .filter(|path| path.is_dir())
        .collect();
    let mut found = targets_at(args, base, &folders, explicit_python);
    let [_, further @ ..] = folders.as_slice() else {
        return found;
    };
    if further.is_empty() {
        return found;
    }
    let requested = requested(args);
    let looks_deeper = !(explicit_python && requested.contains(&Lang::Python));
    found.extend(
        further
            .iter()
            .flat_map(|folder| projects_of(folder, &requested, &args.lang, looks_deeper)),
    );
    once_each(args, found)
}

fn requested(args: &DeadcodeArgs) -> Vec<Lang> {
    let mut requested = if args.lang.is_empty() {
        vec![Lang::Js, Lang::Python, Lang::Rust]
    } else {
        args.lang.clone()
    };
    requested.sort();
    requested.dedup();
    requested
}

fn targets_at(
    args: &DeadcodeArgs,
    base: &Path,
    folders: &[&Path],
    explicit_python: bool,
) -> Vec<Target> {
    let has_more_folders = folders.len() > 1;
    let requested = requested(args);
    let wants_python = requested.contains(&Lang::Python);
    let at_base: Vec<Lang> = requested
        .iter()
        .copied()
        .filter(|&lang| discover::has_manifest(base, lang))
        .collect();
    let here = |lang: Lang| Target::at(lang, base.to_path_buf(), false);
    if !at_base.is_empty() {
        let leaves_python = wants_python && !at_base.contains(&Lang::Python);
        let mut found: Vec<Target> = at_base.into_iter().map(here).collect();
        if leaves_python && explicit_python {
            found.push(here(Lang::Python));
        } else if leaves_python && has_more_folders {
            let (roots, files) = python_across(folders);
            found.extend(python_targets(base, roots, files));
        }
        return found;
    }
    if explicit_python && wants_python {
        return vec![here(Lang::Python)];
    }
    let mut nested = discover::nested(base, &requested);
    if wants_python && has_more_folders {
        let (roots, files) = python_across(folders);
        nested.roots.extend([(Lang::Python, roots)]);
        nested.python_files = files;
    }
    let mut found = Vec::new();
    for &lang in &requested {
        match nested.roots.remove(&lang) {
            Some(roots) if !roots.is_empty() => {
                if lang == Lang::Python {
                    let files = std::mem::take(&mut nested.python_files);
                    found.extend(python_targets(base, roots, files));
                } else {
                    found.extend(roots.into_iter().map(|root| Target::at(lang, root, true)));
                }
            }
            _ if !args.lang.is_empty() => found.push(here(lang)),
            _ => {}
        }
    }
    if wants_python && args.lang.is_empty() {
        found.extend(python_targets(base, Vec::new(), nested.python_files));
    }
    found
}

fn searched(base: &Path, paths: &[PathBuf]) -> String {
    let folders: Vec<String> = paths
        .iter()
        .filter(|path| path.is_dir())
        .map(|path| path.display().to_string())
        .collect();
    if folders.len() > 1 {
        format!("{} or their subfolders", folders.join(", "))
    } else {
        format!("{} or its subfolders", base.display())
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PythonOptions {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) elsewhere: Vec<PathBuf>,
    pub(crate) min_confidence: u8,
    pub(crate) ignore_names: Vec<String>,
    pub(crate) ignore_decorators: Vec<String>,
    pub(crate) exclude: Vec<String>,
    pub(crate) deps: bool,
}

fn save<'a>(
    fixes: Vec<(Fix, usize)>,
    checked: impl IntoIterator<Item = &'a Path>,
    unsaved: &mut Vec<String>,
) -> usize {
    let (fixes, counts): (Vec<_>, Vec<_>) = fixes.into_iter().unzip();
    let written = crate::engine::overwrite_all(fixes, checked, crate::keep::Change::Content);
    let mut saved = 0;
    for (count, (path, written)) in counts.into_iter().zip(written) {
        match written {
            Ok(()) => saved += count,
            Err(error) => unsaved.push(format!("cannot write {}: {error}", path.display())),
        }
    }
    saved
}

fn read_all(args: &DeadcodeArgs, target: &Target, paths: &[PathBuf], cwd: &Path) -> Result<()> {
    match target.lang {
        #[cfg(feature = "js")]
        Lang::Js => drop(analyze_js(args, target)?),
        #[cfg(feature = "python")]
        Lang::Python => drop(analyze_python(args, target, paths, cwd)?),
        Lang::Rust => {}
        #[cfg(not(all(feature = "js", feature = "python")))]
        _ => _ = (args, paths, cwd),
    }
    Ok(())
}

#[cfg(feature = "js")]
fn inside(workspace: &str, target: &Target) -> String {
    let below = || {
        let folder = Path::new(workspace).canonicalize().ok()?;
        let root = target.root.canonicalize().ok()?;
        let below = folder.strip_prefix(root).ok()?;
        (target.discovered && folder.join("package.json").is_file())
            .then(|| below.to_string_lossy().replace('\\', "/"))
    };
    match below() {
        Some(below) if below.is_empty() => ".".to_owned(),
        Some(below) => below,
        None => workspace.to_owned(),
    }
}

#[cfg(feature = "js")]
fn analyze_js(args: &DeadcodeArgs, target: &Target) -> Result<(PathBuf, js::Analysis)> {
    let root = if target.discovered {
        target.root.clone()
    } else {
        js::root_of(&target.root, args.config.as_deref())?
    };
    let options = js::Options {
        config: args.config.clone(),
        production: args.production,
        strict: args.strict,
        include_entry_exports: args.include_entry_exports,
        workspace: args.workspace.as_ref().map(|name| inside(name, target)),
        include: args.include.clone(),
        exclude: args.exclude.clone(),
        only_dependencies: args.dependencies,
        only_exports: args.exports,
        only_files: args.files,
        fix: args.fix,
        remove_files: args.fix && args.allow_remove_files,
    };
    let analysis = js::analyze(&root, &options)?;
    refuse_too_deep()?;
    Ok((root, analysis))
}

#[cfg(feature = "python")]
fn analyze_python(
    args: &DeadcodeArgs,
    target: &Target,
    paths: &[PathBuf],
    cwd: &Path,
) -> Result<Vec<report::Finding>> {
    let python_paths = target.python_paths.clone().unwrap_or_else(|| {
        if target.discovered || paths.is_empty() {
            vec![target.root.clone()]
        } else {
            paths.to_vec()
        }
    });
    let options = PythonOptions {
        paths: python_paths,
        elsewhere: target.elsewhere.clone(),
        min_confidence: args.min_confidence,
        ignore_names: args.ignore_names.clone(),
        ignore_decorators: args.ignore_decorators.clone(),
        exclude: args.exclude_paths.clone(),
        deps: !args.no_deps && !args.make_whitelist,
    };
    let findings = python::analyze(&target.root, cwd, &options);
    refuse_too_deep()?;
    Ok(findings)
}

#[cfg(feature = "js")]
const NAMES_SHOWN: usize = 10;

#[cfg(feature = "js")]
fn check_names(args: &DeadcodeArgs) -> Result<()> {
    let known = report::Kind::ALL.map(report::Kind::key);
    let include = args.include.iter().map(|kind| ("--include", kind));
    let exclude = args.exclude.iter().map(|kind| ("--exclude", kind));
    for (option, kind) in include.chain(exclude) {
        if known.contains(&kind.as_str()) {
            continue;
        }
        if js::config::KNIP_ALONE.contains(&kind.as_str()) {
            if option == "--exclude" {
                continue;
            }
            bail!("rasp does not report the issue type `{kind}` of {option}");
        }
        bail!(
            "unknown issue type `{kind}` in {option}; known types are {}",
            known.join(", ")
        );
    }
    if let Some(kind) = args
        .fix_type
        .iter()
        .find(|kind| !js::fix::TYPES.contains(&kind.as_str()))
    {
        bail!(
            "unknown issue type `{kind}` in --fix-type; rasp fixes {}",
            js::fix::TYPES.join(", ")
        );
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "dispatches every language and reporter"
)]
pub(crate) fn run(args: &DeadcodeArgs) -> Result<ExitCode> {
    let started = Instant::now();
    #[cfg(feature = "js")]
    check_names(args)?;
    rasp_write::expect(rasp_write::Work::Lint);
    rasp_write::start_workers(None)?;
    let cwd = dunce::canonicalize(std::env::current_dir()?)?;
    let paths: Vec<PathBuf> = args
        .paths
        .iter()
        .map(|p| {
            dunce::canonicalize(cwd.join(p))
                .with_context(|| format!("no such path {}", p.display()))
        })
        .collect::<Result<_>>()?;
    crate::cli::refuse_special(&paths)?;
    let base = paths
        .iter()
        .find(|p| p.is_dir())
        .cloned()
        .unwrap_or_else(|| cwd.clone());
    if args.fix {
        drop(crate::config::load(&base, None)?);
    }
    let targets = targets(args, &base, &paths);
    let looks_around = targets.iter().any(|target| !target.discovered) && args.workspace.is_none();
    let mut elsewhere = elsewhere::Elsewhere::default();
    let mut unsaved = Vec::new();
    let mut left: Vec<String> = Vec::new();
    let mut crates = Vec::new();
    let mut unused_crates: Option<Vec<report::Finding>> = None;
    #[cfg(feature = "js")]
    let mut removals: Option<js::fix::Plan> = None;
    #[cfg(feature = "js")]
    let mut unsure = Vec::new();
    #[cfg(feature = "js")]
    let mut has_workspace = args.workspace.is_none();
    #[cfg(feature = "js")]
    let mut names = Vec::new();
    let mut report = Report::default();
    let mut err = rasp_write::stderr();
    if targets.is_empty() {
        drop(writeln!(
            err,
            "rasp deadcode: found no {} in {}, nothing to analyze",
            discover::LOOKED_FOR,
            searched(&base, &paths)
        ));
    }
    if args.fix && targets.len() > 1 {
        for target in &targets {
            read_all(args, target, &paths, &cwd)?;
        }
    }
    for target in targets {
        let lang_started = Instant::now();
        let name = match target.lang {
            Lang::Js => "js",
            Lang::Python => "python",
            Lang::Rust => "rust",
        };
        if !report.langs.contains(&name) {
            report.langs.push(name);
        }
        let label = if target.discovered {
            format!(
                "{name} ({})",
                target
                    .root
                    .strip_prefix(&cwd)
                    .unwrap_or(&target.root)
                    .display()
            )
        } else {
            name.to_owned()
        };
        match target.lang {
            Lang::Js => {
                #[cfg(feature = "js")]
                {
                    let (root, analysis) = analyze_js(args, &target)?;
                    has_workspace |= analysis.has_workspace;
                    names.extend(analysis.names);
                    let places = analysis.looked_at.into_iter();
                    elsewhere
                        .looked_at
                        .extend(places.map(|place| (Lang::Js, place)));
                    elsewhere.manifests.extend(analysis.manifests);
                    elsewhere.walked.push(root.clone());
                    for note in &analysis.unread {
                        let note = crate::style::visible(note);
                        writeln!(err, "warning: {note}")?;
                    }
                    let mut issues = analysis.issues;
                    for issue in &mut issues {
                        if let Ok(rel) = root.join(&issue.file).strip_prefix(&cwd) {
                            issue.file = rel.to_string_lossy().replace('\\', "/");
                        }
                    }
                    if args.fix {
                        if read_everything(&mut err, &label)? {
                            removals.get_or_insert_default().join(analysis.fixes);
                        } else {
                            unsure.extend(analysis.fixes.checked);
                        }
                    }
                    if args.stats {
                        writeln!(
                            err,
                            "{label}: {} in {}, {} known, {} in {}",
                            plural(analysis.files, "file"),
                            plural(analysis.workspaces, "workspace"),
                            plural(js::plugin_count(), "plugin"),
                            plural(issues.len(), "issue"),
                            crate::style::duration(lang_started.elapsed())
                        )?;
                    }
                    report.js.get_or_insert_with(Vec::new).extend(issues);
                }
                #[cfg(not(feature = "js"))]
                bail!("this rasp build has no JS support");
            }
            Lang::Python => {
                #[cfg(feature = "python")]
                {
                    let findings = analyze_python(args, &target, &paths, &cwd)?;
                    elsewhere.looked_at.push((Lang::Python, target.root));
                    if args.stats {
                        writeln!(
                            err,
                            "{label}: {} in {}",
                            plural(findings.len(), "finding"),
                            crate::style::duration(lang_started.elapsed())
                        )?;
                    }
                    report.findings.extend(findings);
                }
                #[cfg(not(feature = "python"))]
                bail!("this rasp build has no Python support");
            }
            Lang::Rust => {
                let analysis = rust::analyze(&target.root, &cwd)?;
                let findings = analysis.findings;
                let places = analysis.looked_at.into_iter();
                elsewhere
                    .looked_at
                    .extend(places.map(|place| (Lang::Rust, place)));
                elsewhere.manifests.extend(analysis.manifests);
                elsewhere.walked.extend(analysis.walked);
                for folder in analysis.without_code {
                    let manifest = crate::engine::relative(&cwd, &folder.join("Cargo.toml"));
                    writeln!(
                        err,
                        "rasp deadcode: did not check {}, because its folder holds no Rust file",
                        crate::style::visible(&manifest)
                    )?;
                }
                if args.stats {
                    writeln!(
                        err,
                        "{label}: {} in {}",
                        plural(findings.len(), "finding"),
                        crate::style::duration(lang_started.elapsed())
                    )?;
                }
                if args.fix {
                    crates.push(target.root);
                    if read_everything(&mut err, &label)? {
                        let unused = unused_crates.get_or_insert_default();
                        unused.extend(findings.iter().cloned());
                    }
                }
                report.findings.extend(findings);
            }
        }
    }
    #[cfg(feature = "js")]
    if let Some(name) = args.workspace.as_ref().filter(|_| !has_workspace) {
        let more = names.split_off(names.len().min(NAMES_SHOWN)).len();
        let known = match (names.join(", "), more) {
            (shown, _) if shown.is_empty() => "none found".to_owned(),
            (shown, 0) => format!("found {shown}"),
            (shown, more) => format!("found {shown} and {more} more"),
        };
        bail!("no workspace has the name or the folder `{name}`; {known}");
    }
    #[cfg(feature = "js")]
    if let Some(mut removals) = removals {
        removals.checked.extend(unsure);
        let held = js::held_back::hold(&mut removals, &cwd)?;
        let types: BTreeSet<String> = args.fix_type.iter().cloned().collect();
        let applied = removals.apply(&types, args.allow_remove_files)?;
        writeln!(
            err,
            "rasp deadcode: removed {} exports, {} dependencies and {} files",
            applied.exports, applied.dependencies, applied.files
        )?;
        if applied.kept > 0 {
            writeln!(
                err,
                "rasp deadcode: kept {} dependencies because their packages are not installed; install them and run again",
                applied.kept
            )?;
        }
        if held.run_by_tasks > 0 {
            writeln!(
                err,
                "rasp deadcode: kept {} dependencies because a script or a task file names their command",
                held.run_by_tasks
            )?;
        }
        if held.by_unread {
            writeln!(
                err,
                "rasp deadcode: removed nothing, because a file that rasp cannot read may name an unused file"
            )?;
        }
        say_named(&mut err, args, &held.files, &cwd)?;
        unsaved.extend(applied.unsaved);
        left = applied.left;
    }
    if let Some(unused) = unused_crates {
        let removed = rust::fix(&unused, &crates, &cwd, &mut unsaved)?;
        writeln!(err, "rasp deadcode: removed {removed} Rust dependencies")?;
        let is_written = |finding: &report::Finding| {
            finding.is_guess && finding.message.ends_with(rust::WRITTEN_BY_BUILD)
        };
        let noun = |count: usize| {
            if count == 1 {
                "dependency"
            } else {
                "dependencies"
            }
        };
        let written = unused.iter().filter(|finding| is_written(finding)).count();
        if written > 0 {
            writeln!(
                err,
                "rasp deadcode: kept {written} Rust {} because a build script writes code that rasp does not read; check them by hand",
                noun(written)
            )?;
        }
        let guesses = unused.iter().filter(|finding| finding.is_guess).count() - written;
        if guesses > 0 {
            let is_missing = |finding: &report::Finding| {
                finding.is_guess && finding.message.ends_with(rust::NOT_DOWNLOADED)
            };
            let advice = if unused.iter().any(is_missing) {
                "run `cargo fetch` and run again, or check them by hand"
            } else {
                "check them by hand"
            };
            writeln!(
                err,
                "rasp deadcode: kept {guesses} Rust {} because rasp cannot look up the names of their libraries; {advice}",
                noun(guesses)
            )?;
        }
    }
    if !left.is_empty() {
        unsaved.push(format!("cannot remove {}", left.join(", ")));
    }
    if !unsaved.is_empty() {
        bail!("{}", unsaved.join("\n"));
    }
    if looks_around {
        report.not_checked = elsewhere
            .packages(&base, &requested(args))
            .iter()
            .map(|folder| crate::engine::relative(&cwd, folder))
            .collect();
        elsewhere::say(&mut err, &report.not_checked)?;
    }
    let reporter = if args.make_whitelist {
        Reporter::Whitelist
    } else {
        args.reporter
    };
    let mut out = rasp_write::stdout().lock();
    if matches!(reporter, Reporter::Symbols | Reporter::Compact) {
        let mut shown = Vec::new();
        report::render(&mut shown, &report, reporter, args.sort_by_size)?;
        let shown = String::from_utf8_lossy(&shown);
        out.write_all(crate::style::visible_but_painted(&shown).as_bytes())?;
    } else {
        report::render(&mut out, &report, reporter, args.sort_by_size)?;
    }
    if matches!(
        reporter,
        Reporter::Symbols | Reporter::Compact | Reporter::Markdown
    ) {
        crate::footer::say_beside_data(format!("Found {}", plural(report.total(), "unused item")));
    }
    if args.stats {
        writeln!(err, "done in {}", crate::style::duration(started.elapsed()))?;
    }
    let errors = report.errors();
    let failed = !args.no_exit_code && errors > args.max_issues.unwrap_or(0) && !args.fix;
    if reporter == Reporter::Symbols
        && report.total() == 0
        && crate::skipped::unread_so_far().is_empty()
        && std::io::IsTerminal::is_terminal(&std::io::stdout())
    {
        writeln!(
            out,
            "{}",
            crate::style::Style::stdout().green("No dead code found")
        )?;
    }
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}
