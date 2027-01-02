mod base;
mod comment;
pub(crate) mod config;
mod engines;
mod fingerprint;
mod index;
mod inspect;
mod lock;
mod merge;
mod pack;
mod post;
mod remote;
mod report;
mod score;
mod store;
mod update;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use serde_json::Value;

use self::config::FailOn;
use self::merge::Effective;
use self::pack::Category;
use self::report::{BaseReport, Finding, Gate, PackRef, Report, Summary};
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DoctorFormat {
    Pretty,
    Json,
    Sarif,
    Markdown,
    Github,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum PostTarget {
    Github,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum DoctorCommand {
    #[command(
        about = "Resolve the packs against the signed index, download them and write .rasp/doctor.lock"
    )]
    Update(update::UpdateArgs),
    #[command(about = "Inspect the rule packs this project uses")]
    Packs {
        #[command(subcommand)]
        command: PacksCommand,
    },
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum PacksCommand {
    #[command(about = "List each pack, its version and where it comes from")]
    List(update::ListArgs),
    #[command(about = "Show one pack: its rules, levels, categories and where it comes from")]
    Show(inspect::ShowArgs),
    #[command(
        about = "Check every pack in .rasp/doctor.lock against the bytes rasp would use; exit 1 on a mismatch"
    )]
    Verify(inspect::VerifyArgs),
}

#[derive(Debug, clap::Args)]
pub(crate) struct DoctorArgs {
    #[command(subcommand)]
    command: Option<DoctorCommand>,
    #[arg(
        value_name = "PATH",
        help = "Files or folders to check; the whole project by default"
    )]
    paths: Vec<PathBuf>,
    #[arg(
        long = "pack",
        value_name = "SPEC",
        help = "Rule pack to use, repeatable: an official pack like rasp/strict@^1, a path to a .json or .yaml pack or an https URL; replaces [doctor] packs"
    )]
    packs: Vec<String>,
    #[arg(
        long,
        value_enum,
        help = "Output format; pretty by default, github inside GitHub Actions"
    )]
    format: Option<DoctorFormat>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Also write the JSON report to this file"
    )]
    json_out: Option<PathBuf>,
    #[arg(
        long,
        value_enum,
        help = "Fail on findings of this level or worse; error in CI, none locally by default"
    )]
    fail_on: Option<FailOn>,
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u8).range(0..=100), help = "Also fail when the score is below N")]
    min_score: Option<u8>,
    #[arg(
        long,
        value_enum,
        value_name = "NAME",
        help = "Show only findings in this category, repeatable; the score still counts everything"
    )]
    category: Vec<Category>,
    #[arg(long, help = "Show every finding instead of the first five per rule")]
    verbose: bool,
    #[arg(
        long,
        value_name = "PATH",
        help = "Use this rasp.toml instead of searching for one"
    )]
    config: Option<PathBuf>,
    #[arg(
        long,
        help = "Require .rasp/doctor.lock and use exactly the packs it lists; on by default in CI"
    )]
    locked: bool,
    #[arg(
        long,
        value_name = "REF",
        help = "Compare with this commit: mark findings new or existing, list fixed ones and show the score change; the gate then counts only new findings"
    )]
    base: Option<String>,
    #[arg(
        long,
        value_enum,
        value_name = "TARGET",
        help = "Post the result: github adds a check run, one pull request comment edited in place and the job summary; the base defaults to the pull request's"
    )]
    post: Option<PostTarget>,
}

const CODE_EXTENSIONS: &[&str] = &[
    "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "vue", "svelte", "astro", "py", "pyi",
    "swift",
];

fn kloc(files: &engines::Files) -> f64 {
    let options = crate::loc::Options {
        doc_strings_as_comments: false,
    };
    let has_a_known_ending = |path: &&PathBuf| {
        let extension = path.extension().and_then(std::ffi::OsStr::to_str);
        extension.is_some_and(|extension| CODE_EXTENSIONS.contains(&extension))
    };
    let code: Vec<&PathBuf> = files
        .all
        .iter()
        .filter(has_a_known_ending)
        .chain(&files.python_scripts)
        .collect();
    let counted = crate::engine::spread(&code, |path| {
        let lang = crate::loc::Lang::from_path(path)?;
        let bytes = rasp_write::read_disk(path).ok()?;
        Some(crate::loc::parse(lang, &bytes, options).code)
    });
    let code: usize = counted.into_iter().flatten().sum();
    #[expect(clippy::cast_precision_loss, reason = "line counts are far below 2^52")]
    let code = code as f64;
    code / 1000.0
}

fn default_fail_on() -> FailOn {
    if crate::style::in_ci() {
        FailOn::Error
    } else {
        FailOn::None
    }
}

fn gate(
    findings: &[Finding],
    fail_on: FailOn,
    min_score: Option<u8>,
    score: u8,
    only_new: bool,
    engines: &[engines::EngineRun],
) -> Gate {
    let mut reasons = Vec::new();
    let new = if only_new { "new " } else { "" };
    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = findings
        .iter()
        .filter(|f| f.severity == Severity::Warn)
        .count();
    match fail_on {
        FailOn::Error if errors > 0 => {
            reasons.push(crate::style::plural(errors, &format!("{new}error")));
        }
        FailOn::Warn if errors + warnings > 0 => {
            reasons.push(format!(
                "{} at warn or worse",
                crate::style::plural(errors + warnings, &format!("{new}finding"))
            ));
        }
        _ => {}
    }
    if let Some(min) = min_score
        && score < min
    {
        reasons.push(format!("score {score} is below {min}"));
    }
    reasons.extend(
        engines
            .iter()
            .filter(|engine| engine.status == engines::Status::Failed)
            .map(|engine| format!("{} failed", engine.name)),
    );
    Gate {
        passed: reasons.is_empty(),
        reasons,
    }
}

fn findings(
    root: &Path,
    collected: Vec<crate::diagnostic::Diagnostic>,
    effective: &Effective,
) -> Vec<Finding> {
    let mut diagnostics: Vec<_> = collected
        .into_iter()
        .filter(|d| d.severity != Severity::Off)
        .collect();
    diagnostics.sort();
    diagnostics.dedup_by(|a, b| {
        a.path == b.path && a.line == b.line && a.column == b.column && a.rule == b.rule
    });
    let prints = fingerprint::fingerprints(root, &diagnostics);
    diagnostics
        .into_iter()
        .zip(prints)
        .map(|(d, fingerprint)| {
            let meta = effective.meta.get(d.rule.as_str());
            Finding {
                category: effective.category(&d.rule),
                suggestion: meta.and_then(|m| m.hint.clone()),
                docs: meta.and_then(|m| m.docs.clone()),
                pack: effective.pack_for(&d.rule, d.source.as_deref()),
                status: "existing",
                fingerprint,
                rule: d.rule.into(),
                severity: d.severity,
                path: d.path.into(),
                line: d.line,
                column: d.column,
                end_line: d.end_line,
                end_column: d.end_column,
                message: d.message.into(),
                fixable: d.fixable,
                source: d.source.map(Into::into),
            }
        })
        .collect()
}

fn write(
    format: DoctorFormat,
    report: &Report,
    root: &Path,
    verbose: bool,
    duration: Duration,
    annotate: bool,
) -> Result<()> {
    let mut out = std::io::BufWriter::new(rasp_write::stdout().lock());
    match format {
        DoctorFormat::Pretty => {
            let mut shown = Vec::new();
            report::pretty(&mut shown, report, verbose)?;
            let shown = String::from_utf8_lossy(&shown);
            out.write_all(crate::style::visible_but_painted(&shown).as_bytes())?;
            crate::footer::say(format!(
                "Scored {}",
                crate::style::plural(report.summary.files, "file")
            ));
        }
        DoctorFormat::Json => report::json(&mut out, report)?,
        DoctorFormat::Sarif => report::sarif(&mut out, report)?,
        DoctorFormat::Markdown => report::markdown(&mut out, report)?,
        DoctorFormat::Github if !annotate => {
            writeln!(out, "rasp doctor: {}/100 {}", report.score, report.label)?;
        }
        DoctorFormat::Github => {
            let outcome = crate::engine::Outcome {
                diagnostics: report.findings.iter().map(Finding::diagnostic).collect(),
                files_checked: report.summary.files,
                duration,
                ..crate::engine::Outcome::default()
            };
            crate::output::render(
                &mut out,
                crate::output::Format::Github,
                &outcome,
                &root.to_string_lossy(),
            )?;
            writeln!(out, "rasp doctor: {}/100 {}", report.score, report.label)?;
            if let Some(note) = report.partial_note() {
                writeln!(out, "::warning title=rasp doctor::{note}")?;
            }
        }
    }
    out.flush()?;
    if !matches!(format, DoctorFormat::Pretty) && !report.summary.gate.passed {
        writeln!(
            rasp_write::stderr().lock(),
            "rasp doctor: gate failed: {}",
            report.summary.gate.reasons.join("; ")
        )?;
    }
    Ok(())
}

fn project_name(root: &Path) -> String {
    crate::engine::read_text(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|manifest| {
            manifest
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .or_else(|| {
            root.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| ".".to_owned())
}

fn resolve_paths(cwd: &Path, root: &Path, paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if paths.is_empty() {
        return Ok(vec![root.to_path_buf()]);
    }
    paths
        .iter()
        .map(|p| {
            cwd.join(p)
                .canonicalize()
                .with_context(|| format!("no such path {}", p.display()))
        })
        .collect()
}

fn specs(packs: &[String], doctor: &config::DoctorConfig) -> Vec<config::PackEntry> {
    if !packs.is_empty() {
        return packs
            .iter()
            .map(|spec| config::PackEntry::Spec(spec.clone()))
            .collect();
    }
    doctor.packs.clone().unwrap_or_else(|| {
        pack::OFFICIAL
            .iter()
            .map(|spec| config::PackEntry::Spec((*spec).to_owned()))
            .collect()
    })
}

struct Evaluated {
    engines: Vec<engines::EngineRun>,
    all: Vec<Finding>,
    files: usize,
    only_text: std::collections::BTreeMap<&'static str, usize>,
    size: f64,
    scored: score::Scored,
}

fn effective(
    root: &Path,
    packs: &[pack::Loaded],
    project_config: &crate::config::Config,
) -> Effective {
    let project = pack::Project::detect(root);
    let user = project_config
        .doctor
        .rules
        .iter()
        .map(|(rule, level)| {
            (
                rule.clone(),
                serde_json::to_value(level).unwrap_or(Value::Null),
            )
        })
        .collect();
    merge::merge(packs, |loaded| pack::applies(loaded, &project), &user)
}

fn refuse_unknown_rules(
    rules: &std::collections::BTreeMap<String, Severity>,
    packs: &[pack::Loaded],
) -> Result<()> {
    let is_custom = |rule: &str| {
        let mut custom = packs.iter().flat_map(|loaded| &loaded.pack.custom);
        let id = rule.strip_prefix(crate::rules::CUSTOM).unwrap_or(rule);
        custom.any(|known| known.id == id)
    };
    let is_known = |rule: &str| match rule.split_once('/') {
        _ if is_custom(rule) => true,
        Some((_, "")) => false,
        Some(("swiftlint", _)) => true,
        Some(("ruff", code)) => crate::python::ruff_code(code).is_some(),
        Some(_) => crate::oxlint::rule(rule).is_some(),
        None => crate::rules::is_built_in(rule),
    };
    if let Some(rule) = rules.keys().find(|rule| !is_known(rule)) {
        anyhow::bail!(
            "unknown rule `{rule}` in [doctor.rules]; `rasp doctor packs show <PACK>` lists the rules of a pack"
        );
    }
    Ok(())
}

struct Excluded<'a> {
    root: &'a Path,
    tree: &'a crate::config::Tree,
}

impl Excluded<'_> {
    fn holds(&self, path: &Path) -> Result<bool> {
        let home = self.tree.home(path.parent().unwrap_or(self.root))?;
        Ok(home.excludes(path))
    }

    fn drop_from(&self, root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
        let mut kept = Vec::with_capacity(files.len());
        for file in std::mem::take(files) {
            let seen = file
                .strip_prefix(root)
                .map_or_else(|_| file.clone(), |rel| self.root.join(rel));
            if !self.holds(&seen)? {
                kept.push(file);
            }
        }
        *files = kept;
        Ok(())
    }
}

fn evaluate(
    root: &Path,
    paths: &[PathBuf],
    effective: &Effective,
    excluded: &Excluded<'_>,
) -> Result<Evaluated> {
    rasp_write::has_space_to_work("rasp doctor", 32)?;
    rasp_write::expect(rasp_write::Work::Score);
    rasp_write::start_workers(None)?;
    let project = excluded.tree.home(excluded.root)?;
    let ignored = engines::ignored(effective, &project.config);
    let mut files = engines::Files::collect(root, paths, ignored, excluded)?;
    files.turn_off(root, excluded)?;
    let mut collected = engines::run(root, paths, &files, effective);
    collected.diagnostics.retain(|found| {
        !excluded
            .holds(&excluded.root.join(&found.path))
            .unwrap_or(false)
    });
    let all = findings(root, collected.diagnostics, effective);
    let size = kloc(&files);
    let counted: Vec<score::Counted<'_>> = all
        .iter()
        .map(|f| score::Counted {
            rule: &f.rule,
            category: f.category,
            severity: f.severity,
        })
        .collect();
    let mut scored = score::score(&counted, &effective.score, size);
    scored.cover(&engines::coverage(effective, &files, &collected.engines));
    Ok(Evaluated {
        only_text: files.only_text,
        engines: collected.engines,
        all,
        files: files.all.len(),
        size,
        scored,
    })
}

struct Scope<'a> {
    root: &'a Path,
    paths: &'a [PathBuf],
    effective: &'a Effective,
    config: &'a crate::config::Config,
    excluded: &'a Excluded<'a>,
}

fn ran(engines: &[engines::EngineRun]) -> BTreeSet<&'static str> {
    engines
        .iter()
        .filter(|engine| engine.status == engines::Status::Ran)
        .map(|engine| engine.name)
        .collect()
}

fn against_base(
    scope: &Scope<'_>,
    commit: &base::Commit,
    head: &mut Evaluated,
) -> Result<(BaseReport, Vec<Finding>)> {
    let tree = base::checkout(scope.root, &commit.sha)?;
    let paths: Vec<PathBuf> = scope
        .paths
        .iter()
        .map(|path| {
            tree.root
                .join(path.strip_prefix(scope.root).unwrap_or(path))
        })
        .collect();
    let base = evaluate(&tree.root, &paths, scope.effective, scope.excluded)?;
    if let Some(missing) = base.engines.iter().find(|engine| {
        engine.status == engines::Status::Failed && ran(&head.engines).contains(engine.name)
    }) {
        bail!(
            "{} failed on {}, so there is nothing to compare its findings with",
            missing.name,
            commit.name
        );
    }
    let fixed = base::compare(&mut head.all, &base.all);
    let comparable = ran(&head.engines) == ran(&base.engines);
    let note = (!comparable).then(|| {
        "the engines that ran differ between this commit and the base, so the score change is left out".to_owned()
    });
    let report = BaseReport {
        name: commit.name.clone(),
        sha: commit.sha.clone(),
        score: base.scored.score,
        label: base.scored.label,
        delta: comparable.then(|| i16::from(head.scored.score) - i16::from(base.scored.score)),
        categories: base
            .scored
            .categories
            .iter()
            .map(|(category, score)| (*category, score.score))
            .collect(),
        note,
    };
    Ok((report, fixed))
}

fn base_commit(
    args: &DoctorArgs,
    root: &Path,
    notes: &mut Vec<String>,
) -> Result<Option<base::Commit>> {
    match (&args.base, args.post) {
        (Some(reference), _) => Ok(Some(base::resolve(root, Some(reference))?)),
        (None, Some(_)) => Ok(base::resolve(root, None)
            .map_err(|error| notes.push(format!("{error:#}")))
            .ok()),
        (None, None) => Ok(None),
    }
}

fn severity_count(findings: &[Finding], severity: Severity, only_new: bool) -> usize {
    findings
        .iter()
        .filter(|f| f.severity == severity && (!only_new || f.status == "new"))
        .count()
}

fn build(
    args: &DoctorArgs,
    scope: &Scope<'_>,
    head: Evaluated,
    compared: Option<(BaseReport, Vec<Finding>)>,
    notes: Vec<String>,
) -> Report {
    let doctor = &scope.config.doctor;
    let effective = scope.effective;
    let has_base = compared.is_some();
    let gated: Vec<Finding> = head
        .all
        .iter()
        .filter(|f| !has_base || f.status == "new")
        .cloned()
        .collect();
    let fail_on = args
        .fail_on
        .or(doctor.fail_on)
        .unwrap_or_else(default_fail_on);
    let gate = gate(
        &gated,
        fail_on,
        args.min_score.or(doctor.min_score),
        head.scored.score,
        has_base,
        &head.engines,
    );
    let shown: BTreeSet<Category> = args.category.iter().copied().collect();
    let visible: Vec<Finding> = head
        .all
        .iter()
        .filter(|f| shown.is_empty() || shown.contains(&f.category))
        .cloned()
        .collect();
    let partial = head.engines.iter().any(engines::EngineRun::did_not_run);
    let (base, fixed) = compared.map_or((None, Vec::new()), |(base, fixed)| (Some(base), fixed));
    let mut unsupported = effective.unsupported.clone();
    unsupported.extend(notes);
    Report {
        schema_version: 1,
        score_version: effective.score.version,
        preset_version: effective
            .applied
            .iter()
            .map(|p| format!("{}@{}", p.name, p.version))
            .collect::<Vec<_>>()
            .join(" "),
        root: scope.root.to_string_lossy().into_owned(),
        name: project_name(scope.root),
        scope: "full",
        base,
        packs: effective.applied.iter().map(PackRef::from).collect(),
        engines: head.engines,
        score: head.scored.score,
        label: head.scored.label,
        partial,
        summary: Summary {
            errors: severity_count(&head.all, Severity::Error, false),
            warnings: severity_count(&head.all, Severity::Warn, false),
            new_errors: severity_count(&head.all, Severity::Error, true),
            new_warnings: severity_count(&head.all, Severity::Warn, true),
            fixed: fixed.len(),
            files: head.files,
            rules_off: effective.turned_off.clone(),
            unsupported,
            only_text: head
                .only_text
                .into_iter()
                .map(|(language, files)| report::OnlyText { language, files })
                .collect(),
            gate,
        },
        projects: vec![report::scored_project(".", head.scored, head.size)],
        findings: visible,
        fixed,
    }
}

pub(crate) fn run(args: &DoctorArgs) -> Result<ExitCode> {
    match &args.command {
        Some(DoctorCommand::Update(update)) => return update::update(update),
        Some(DoctorCommand::Packs { command }) => {
            return match command {
                PacksCommand::List(list) => update::list(list),
                PacksCommand::Show(show) => inspect::show(show),
                PacksCommand::Verify(verify) => inspect::verify(verify),
            };
        }
        None => rasp_write::has_space_to_work("rasp doctor", 32)?,
    }
    let started = Instant::now();
    let cwd = crate::canonical::working_folder()?;
    let loaded = crate::config::load(&cwd, args.config.as_deref())?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let project_config = loaded.config;
    let paths = resolve_paths(&cwd, &root, &args.paths)?;
    let packs = update::run_packs(
        &root,
        &specs(&args.packs, &project_config.doctor),
        args.locked,
    )?;
    if args.packs.is_empty() {
        refuse_unknown_rules(&project_config.doctor.rules, &packs)?;
    }
    let effective = effective(&root, &packs, &project_config);
    let excluded = Excluded {
        root: &root,
        tree: &crate::config::Tree::new(&root, args.config.as_deref())?,
    };
    let scope = Scope {
        root: &root,
        paths: &paths,
        effective: &effective,
        config: &project_config,
        excluded: &excluded,
    };
    let mut head = evaluate(&root, &paths, &effective, &excluded)?;
    let mut notes = Vec::new();
    let compared = match base_commit(args, &root, &mut notes)? {
        Some(commit) => match against_base(&scope, &commit, &mut head) {
            Ok(compared) => Some(compared),
            Err(error) if args.base.is_none() => {
                notes.push(format!("cannot compare with {}: {error:#}", commit.name));
                None
            }
            Err(error) => return Err(error),
        },
        None => None,
    };
    let report = build(args, &scope, head, compared, notes);
    if let Some(path) = &args.json_out {
        let mut buffer = Vec::new();
        report::json(&mut buffer, &report)?;
        crate::write::replace(&cwd.join(path), buffer)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    let format = args.format.unwrap_or_else(|| {
        if crate::variables::is_on("GITHUB_ACTIONS") {
            DoctorFormat::Github
        } else {
            DoctorFormat::Pretty
        }
    });
    let posting = args.post == Some(PostTarget::Github);
    write(
        format,
        &report,
        &root,
        args.verbose,
        started.elapsed(),
        !posting,
    )?;
    if posting {
        post::github(&report, &root);
    }
    exit(&report)
}

fn exit(report: &Report) -> Result<ExitCode> {
    for note in crate::tools::take_notes() {
        let note = crate::style::visible_but_colored(&note);
        writeln!(rasp_write::stderr().lock(), "rasp doctor: warning: {note}")?;
    }
    if report.partial {
        let mut err = rasp_write::stderr().lock();
        for engine in report.engines.iter().filter(|engine| engine.did_not_run()) {
            writeln!(
                err,
                "rasp doctor: {} did not run: {}",
                engine.name,
                engine.reason.as_deref().unwrap_or("unknown error")
            )?;
        }
        return Ok(ExitCode::from(2));
    }
    Ok(if report.summary.gate.passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
