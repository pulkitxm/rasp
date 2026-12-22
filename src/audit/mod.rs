pub(crate) mod aria;
pub(crate) mod assets;
pub(crate) mod budget;
pub(crate) mod checks;
pub(crate) mod config;
pub(crate) mod detail;
pub(crate) mod edit;
pub(crate) mod fix;
pub(crate) mod image_size;
pub(crate) mod jpeg_encode;
#[cfg(feature = "js")]
pub(crate) mod jsx;
pub(crate) mod lighthouse;
pub(crate) mod markup;
pub(crate) mod measured;
pub(crate) mod origin;
pub(crate) mod page;
pub(crate) mod plan;
pub(crate) mod problem;
pub(crate) mod proof;
pub(crate) mod recompress;
pub(crate) mod remedies;
pub(crate) mod report;
pub(crate) mod runtime;
pub(crate) mod serve;
pub(crate) mod site;
pub(crate) mod sources;
pub(crate) mod static_audit;
pub(crate) mod styles;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use clap::{Args, Subcommand, ValueEnum};

use self::budget::{Baseline, TargetResult, check_budgets, check_regressions};
use self::config::{ChromeSource, FormFactor, WebConfig};
use self::detail::Detail;
use self::fix::{Case, Mode};
use self::page::Page;
use self::report::Report;
use self::runtime::Runtime;
use self::serve::StaticServer;
use self::static_audit::Found;
use crate::style::Style;

#[derive(Debug, Subcommand)]
pub(crate) enum AuditCommand {
    #[command(
        about = "Run Lighthouse against URLs or a built static directory, check budgets and regressions, plus an offline static audit"
    )]
    Web(WebArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum ReportFormat {
    Pretty,
    Json,
    Markdown,
    Html,
    Github,
}

#[derive(Debug, Args, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one independent command line flag"
)]
pub(crate) struct WebArgs {
    #[arg(
        help = "URLs or a built static directory to serve and audit, defaults to urls and dir under [audit.web]"
    )]
    pub(crate) targets: Vec<String>,
    #[arg(
        long = "page",
        value_name = "PATH",
        help = "Page of a served directory to audit, repeatable (default /)"
    )]
    pub(crate) pages: Vec<String>,
    #[arg(
        long,
        help = "Lighthouse runs per page and form factor; the median counts"
    )]
    pub(crate) runs: Option<usize>,
    #[arg(
        long = "form-factor",
        value_enum,
        help = "Form factor to emulate, repeatable (default mobile and desktop)"
    )]
    pub(crate) form_factors: Vec<FormFactor>,
    #[arg(
        long,
        value_name = "auto|managed|system|PATH",
        help = "Chrome to drive: the system install, the pinned managed Chrome for Testing, or a path"
    )]
    pub(crate) chrome: Option<String>,
    #[arg(
        long,
        conflicts_with = "no_static",
        help = "Only run the offline static audit, skip Lighthouse"
    )]
    pub(crate) static_only: bool,
    #[arg(long, help = "Skip the offline static audit")]
    pub(crate) no_static: bool,
    #[arg(
        long,
        help = "Fix what the audit finds in the source of the site, then audit again when no build is needed"
    )]
    pub(crate) fix: bool,
    #[arg(
        long = "unsafe",
        help = "With --fix or --diff, also apply fixes that can change how the page looks or loads"
    )]
    pub(crate) unsafe_fixes: bool,
    #[arg(long, help = "Show the fixes as a diff and write nothing")]
    pub(crate) diff: bool,
    #[arg(
        long,
        help = "Baseline file to compare against (default .rasp/audit/baseline.json)"
    )]
    pub(crate) baseline: Option<PathBuf>,
    #[arg(long, help = "Write the medians of this run as the new baseline")]
    pub(crate) update_baseline: bool,
    #[arg(
        long,
        visible_alias = "output-format",
        value_enum,
        help = "Output format, defaults to pretty, or github inside GitHub Actions"
    )]
    pub(crate) format: Option<ReportFormat>,
    #[arg(
        long,
        value_name = "DIR",
        help = "Write report.json, report.md and report.html into DIR"
    )]
    pub(crate) report_dir: Option<PathBuf>,
    #[arg(long, help = "Path to a rasp.toml")]
    pub(crate) config: Option<PathBuf>,
}

pub(crate) fn command(command: AuditCommand) -> Result<ExitCode> {
    match command {
        AuditCommand::Web(args) => web(&args),
    }
}

#[derive(Debug)]
enum Target {
    Url(String),
    Dir(PathBuf),
}

fn is_url(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

fn targets(args: &WebArgs, web: &WebConfig, root: &Path, cwd: &Path) -> Result<Vec<Target>> {
    let from_cli = !args.targets.is_empty();
    let raw: Vec<(String, &Path)> = if from_cli {
        args.targets.iter().map(|t| (t.clone(), cwd)).collect()
    } else {
        web.urls
            .iter()
            .cloned()
            .chain(web.dir.iter().cloned())
            .map(|t| (t, root))
            .collect()
    };
    if raw.is_empty() {
        bail!(
            "nothing to audit; pass a URL or a built directory, or set urls or dir under [audit.web] in rasp.toml"
        );
    }
    raw.into_iter()
        .map(|(text, base)| {
            if is_url(&text) {
                return Ok(Target::Url(text));
            }
            if text.contains("://") {
                bail!("{text} is not an http(s) URL; rasp audits http and https URLs or a built directory");
            }
            let dir = base.join(&text);
            if !dir.is_dir() {
                bail!(
                    "{} is not a directory or an http(s) URL; build the site first or pass its URL",
                    dir.display()
                );
            }
            Ok(Target::Dir(dir.canonicalize().unwrap_or(dir)))
        })
        .collect()
}

fn chrome_source(args: &WebArgs, web: &WebConfig) -> ChromeSource {
    match args.chrome.as_deref() {
        None => web.chrome.clone(),
        Some("auto") => ChromeSource::Auto,
        Some("managed") => ChromeSource::Managed,
        Some("system") => ChromeSource::System,
        Some(path) => ChromeSource::Path(path.to_owned()),
    }
}

fn progress(text: &str) {
    let mut err = std::io::stderr().lock();
    drop(writeln!(err, "{text}"));
}

#[derive(Debug, Default)]
struct Scan {
    found: Vec<Found>,
    urls: Vec<(String, String)>,
}

fn static_pass(target: &Target, root: &Path, web: &WebConfig, skip: bool) -> Result<Scan> {
    let mut scan = Scan::default();
    match target {
        Target::Dir(dir) if !skip => {
            scan.found = static_audit::audit_dir(dir, root, &web.static_audit)?;
        }
        Target::Dir(_) => {}
        Target::Url(url) => match crate::schema::fetch::download("the page", url, 16 * 1024 * 1024)
        {
            Ok(bytes) => {
                let source = String::from_utf8_lossy(&bytes).into_owned();
                if !skip {
                    let page = Page::parse(url, source.clone());
                    scan.found = static_audit::audit_page(&page, &web.static_audit, &|_| None);
                }
                scan.urls.push((url.clone(), source));
            }
            Err(error) => progress(&format!(
                "rasp audit: skipped the static audit of {url}: {error:#}"
            )),
        },
    }
    Ok(scan)
}

fn pages(args: &WebArgs, web: &WebConfig) -> Vec<String> {
    if !args.pages.is_empty() {
        return args.pages.clone();
    }
    if !web.pages.is_empty() {
        return web.pages.clone();
    }
    vec!["/".to_owned()]
}

struct Lab<'a> {
    runtime: &'a Runtime,
    look_closer: bool,
}

impl Lab<'_> {
    fn pass(
        &self,
        targets: &[Target],
        args: &WebArgs,
        web: &WebConfig,
    ) -> Result<Vec<TargetResult>> {
        let runs = args.runs.unwrap_or(web.runs).max(1);
        let form_factors = if args.form_factors.is_empty() {
            web.form_factors.clone()
        } else {
            args.form_factors.clone()
        };
        let mut results = Vec::new();
        for (owner, target) in targets.iter().enumerate() {
            let (server, list): (Option<StaticServer>, Vec<(String, String)>) = match target {
                Target::Url(url) => (None, vec![(url.clone(), url.clone())]),
                Target::Dir(dir) => {
                    let server = StaticServer::start(dir)?;
                    let list = pages(args, web)
                        .into_iter()
                        .map(|page| (page.clone(), server.url(&page)))
                        .collect();
                    (Some(server), list)
                }
            };
            for (label, url) in list {
                for &form_factor in &form_factors {
                    let result = self.measure(&label, &url, form_factor, runs)?;
                    results.push(TargetResult { owner, ..result });
                }
            }
            drop(server);
        }
        Ok(results)
    }

    fn again(&self, target: &Target, result: &TargetResult, runs: usize) -> Result<TargetResult> {
        let server = match target {
            Target::Url(_) => None,
            Target::Dir(dir) => Some(StaticServer::start(dir)?),
        };
        let url = server
            .as_ref()
            .map_or_else(|| result.url.clone(), |server| server.url(&result.target));
        let after = self.measure(&result.target, &url, result.form_factor, runs)?;
        drop(server);
        Ok(TargetResult {
            owner: result.owner,
            ..after
        })
    }

    fn measure(
        &self,
        label: &str,
        url: &str,
        form_factor: FormFactor,
        runs: usize,
    ) -> Result<TargetResult> {
        let mut measurements = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let mut detail = Detail::default();
        for run in 1..=runs {
            progress(&format!(
                "rasp audit: {label} [{}] run {run}/{runs}",
                form_factor.name()
            ));
            let outcome = lighthouse::run_once(self.runtime, url, form_factor, self.look_closer)?;
            measurements.push(outcome.measurement);
            if run == 1 {
                detail = outcome.detail;
            }
            for warning in outcome.warnings {
                if !warnings.contains(&warning) {
                    warnings.push(warning);
                }
            }
        }
        Ok(TargetResult {
            target: label.to_owned(),
            url: url.to_owned(),
            form_factor,
            runs,
            median: lighthouse::median(&measurements),
            warnings,
            each: measurements,
            detail,
            owner: 0,
        })
    }
}

fn default_format() -> ReportFormat {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        ReportFormat::Github
    } else {
        ReportFormat::Pretty
    }
}

fn write_reports(dir: &Path, report: &Report) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let mut json = Vec::new();
    report::json(&mut json, report)?;
    std::fs::write(dir.join("report.json"), json)?;
    std::fs::write(dir.join("report.md"), report::markdown(report))?;
    std::fs::write(dir.join("report.html"), report::html(report))?;
    Ok(())
}

fn job_summary(report: &Report) -> Result<()> {
    let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") else {
        return Ok(());
    };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("cannot open {}", PathBuf::from(&path).display()))?;
    writeln!(file, "{}", report::markdown(report))?;
    Ok(())
}

struct Session<'a> {
    args: &'a WebArgs,
    web: &'a WebConfig,
    root: &'a Path,
    targets: Vec<Target>,
}

impl Session<'_> {
    const fn mode(&self) -> Mode {
        let allow_unsafe = self.args.unsafe_fixes;
        if self.args.diff {
            Mode::Diff { allow_unsafe }
        } else if self.args.fix {
            Mode::Write { allow_unsafe }
        } else {
            Mode::Look
        }
    }

    fn scan(&self) -> Result<Vec<Scan>> {
        let skip = self.args.no_static || !self.web.static_audit.enabled;
        self.targets
            .iter()
            .map(|target| match target {
                Target::Url(_) if skip && self.mode() == Mode::Look => Ok(Scan::default()),
                _ => static_pass(target, self.root, self.web, skip),
            })
            .collect()
    }

    fn treat(
        &self,
        scans: Vec<Scan>,
        results: Vec<TargetResult>,
        lab: Option<&Lab<'_>>,
        report: &mut Report,
    ) -> Result<Vec<String>> {
        let mut diffs = Vec::new();
        let folders: Vec<PathBuf> = self
            .targets
            .iter()
            .filter_map(|target| match target {
                Target::Dir(dir) => Some(dir.clone()),
                Target::Url(_) => None,
            })
            .collect();
        let mut results = results;
        for (owner, (target, scan)) in self.targets.iter().zip(scans).enumerate() {
            let (own, rest) = results
                .into_iter()
                .partition(|result| result.owner == owner);
            results = rest;
            let measure = |result: &TargetResult, runs: usize| match lab {
                Some(lab) => lab.again(target, result, runs),
                None => bail!("Lighthouse is not running"),
            };
            let outcome = fix::treat(Case {
                root: self.root,
                folder: match target {
                    Target::Dir(dir) => Some(dir),
                    Target::Url(_) => None,
                },
                urls: scan.urls,
                others: folders.clone(),
                web: self.web,
                mode: self.mode(),
                found: scan.found,
                results: own,
                measure: &measure,
            })?;
            report
                .static_findings
                .extend(outcome.found.into_iter().map(|found| found.diagnostic));
            report.results.extend(outcome.results);
            report.before.extend(outcome.before);
            report.fixes.extend(outcome.fixes);
            report.problems.extend(outcome.problems);
            report.next.extend(outcome.next);
            diffs.extend(outcome.diffs);
        }
        report.static_findings.sort();
        Ok(diffs)
    }

    fn compare(&self, report: &mut Report) -> Result<()> {
        let path = self
            .args
            .baseline
            .clone()
            .or_else(|| self.web.baseline.as_ref().map(|b| self.root.join(b)))
            .unwrap_or_else(|| self.root.join(".rasp").join("audit").join("baseline.json"));
        let baseline = Baseline::load(&path)?;
        for result in &report.results {
            report
                .findings
                .extend(check_budgets(result, &self.web.budgets));
            if let Some(before) = baseline.as_ref().and_then(|b| b.entries.get(&result.key())) {
                report
                    .findings
                    .extend(check_regressions(result, before, self.web.regression));
            }
        }
        if baseline.is_some() {
            report.baseline = Some(display(&path, self.root));
        }
        if self.args.update_baseline {
            Baseline::from_results(&report.results).save(&path)?;
            progress(&format!(
                "rasp audit: wrote the baseline to {}",
                display(&path, self.root)
            ));
        }
        Ok(())
    }

    fn check_baseline(&self) -> Result<()> {
        let named = self
            .args
            .baseline
            .as_ref()
            .map(|path| (path.display().to_string(), path.clone()))
            .or_else(|| {
                self.web
                    .baseline
                    .as_ref()
                    .map(|path| (path.clone(), self.root.join(path)))
            });
        if let Some((name, path)) = named
            && !self.args.update_baseline
            && !path.exists()
        {
            bail!("baseline {name} does not exist; run with --update-baseline to create it");
        }
        Ok(())
    }

    fn show(&self, report: &Report, diffs: &[String]) -> Result<()> {
        let mut out = std::io::stdout().lock();
        let audited = format!(
            "Audited {}",
            crate::style::plural(report.results.len(), "page")
        );
        let format = self.args.format.unwrap_or_else(default_format);
        if matches!(format, ReportFormat::Pretty | ReportFormat::Github) {
            for diff in diffs {
                write!(out, "{diff}")?;
            }
        }
        match format {
            ReportFormat::Pretty => {
                report::pretty(&mut out, report, Style::stdout())?;
                crate::footer::say(audited);
            }
            ReportFormat::Json => report::json(&mut out, report)?,
            ReportFormat::Markdown => write!(out, "{}", report::markdown(report))?,
            ReportFormat::Html => write!(out, "{}", report::html(report))?,
            ReportFormat::Github => {
                report::github(&mut out, report)?;
                report::pretty(&mut out, report, Style { color: false })?;
            }
        }
        let report_dir = self
            .args
            .report_dir
            .clone()
            .or_else(|| self.web.output.as_ref().map(|o| self.root.join(o)));
        if let Some(dir) = report_dir {
            write_reports(&dir, report)?;
        }
        job_summary(report)
    }
}

fn web(args: &WebArgs) -> Result<ExitCode> {
    let cwd = std::env::current_dir()?;
    let loaded = crate::config::load(&cwd, args.config.as_deref())?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let web = loaded.config.audit.web;
    web.budgets.validate()?;
    if args.unsafe_fixes && !args.fix && !args.diff {
        bail!("--unsafe goes with --fix or --diff");
    }
    let session = Session {
        targets: targets(args, &web, &root, &cwd)?,
        args,
        web: &web,
        root: &root,
    };
    let mut report = Report {
        runs: args.runs.unwrap_or(web.runs).max(1),
        ..Report::default()
    };
    let scans = session.scan()?;
    let runtime = if args.static_only {
        None
    } else {
        session.check_baseline()?;
        Some(Runtime::prepare(&chrome_source(args, &web), &root)?)
    };
    let lab = runtime.as_ref().map(|runtime| Lab {
        runtime,
        look_closer: args.unsafe_fixes,
    });
    let results = lab
        .as_ref()
        .map(|lab| lab.pass(&session.targets, args, &web))
        .transpose()?
        .unwrap_or_default();
    let diffs = session.treat(scans, results, lab.as_ref(), &mut report)?;
    if let Some(runtime) = &runtime {
        report.lighthouse = Some(runtime.lighthouse_label.clone());
        report.chrome = Some(runtime.chrome_label.clone());
        session.compare(&mut report)?;
    }
    report.passed = report.failures() == 0 && report.static_errors() == 0;
    session.show(&report, &diffs)?;
    Ok(if report.passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn display(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
