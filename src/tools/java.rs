use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::{Context as _, Result, anyhow, bail};
use rasp_java::lint::{checkstyle, pmd};
use rayon::prelude::*;
use serde::Deserialize;

use super::checkstyle_compat::{self, LeftOut};
use super::checkstyle_config::{self, Prepared};
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::tool_key::Key;
use super::{FileFailure, Found};

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Style {
    #[default]
    Google,
    Aosp,
}

#[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one formatter switch read from rasp.toml"
)]
pub(crate) struct JavaFormat {
    style: Option<Style>,
    sort_imports: bool,
    remove_unused_imports: bool,
    reflow_long_strings: bool,
    format_javadoc: bool,
}

impl Default for JavaFormat {
    fn default() -> Self {
        Self {
            style: None,
            sort_imports: true,
            remove_unused_imports: true,
            reflow_long_strings: true,
            format_javadoc: true,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct JavaLint {
    #[serde(default)]
    engine: Engine,
    config: Option<String>,
}
use crate::diagnostic::Severity;

pub(crate) static CHECKSTYLE: Tool = Tool {
    name: "checkstyle",
    version: "14.5.0",
    env: "RASP_CHECKSTYLE",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-14.5.0/checkstyle-14.5.0-all.jar",
            sha256: "7c0244e749b5265b0ee0c5af17b9eedfe89cb67224b7b25403953d0fa98f2b01",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-14.5.0/checkstyle-14.5.0-all.jar",
            sha256: "7c0244e749b5265b0ee0c5af17b9eedfe89cb67224b7b25403953d0fa98f2b01",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-14.5.0/checkstyle-14.5.0-all.jar",
            sha256: "7c0244e749b5265b0ee0c5af17b9eedfe89cb67224b7b25403953d0fa98f2b01",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-14.5.0/checkstyle-14.5.0-all.jar",
            sha256: "7c0244e749b5265b0ee0c5af17b9eedfe89cb67224b7b25403953d0fa98f2b01",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-14.5.0/checkstyle-14.5.0-all.jar",
            sha256: "7c0244e749b5265b0ee0c5af17b9eedfe89cb67224b7b25403953d0fa98f2b01",
            archive: Archive::Raw,
            member: "",
        },
    ],
};

pub(crate) static PMD: Tool = Tool {
    name: "pmd",
    version: "7.30.0",
    env: "RASP_PMD",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "14fbf34dbcb51e895e27c33898cd6d7e9d028b1cc22ae23a5e8b100f7538446e",
            archive: Archive::ZipTree(&["pmd-bin-7.30.0/lib/", "pmd-bin-7.30.0/LICENSE"]),
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "14fbf34dbcb51e895e27c33898cd6d7e9d028b1cc22ae23a5e8b100f7538446e",
            archive: Archive::ZipTree(&["pmd-bin-7.30.0/lib/", "pmd-bin-7.30.0/LICENSE"]),
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "14fbf34dbcb51e895e27c33898cd6d7e9d028b1cc22ae23a5e8b100f7538446e",
            archive: Archive::ZipTree(&["pmd-bin-7.30.0/lib/", "pmd-bin-7.30.0/LICENSE"]),
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "14fbf34dbcb51e895e27c33898cd6d7e9d028b1cc22ae23a5e8b100f7538446e",
            archive: Archive::ZipTree(&["pmd-bin-7.30.0/lib/", "pmd-bin-7.30.0/LICENSE"]),
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "14fbf34dbcb51e895e27c33898cd6d7e9d028b1cc22ae23a5e8b100f7538446e",
            archive: Archive::ZipTree(&["pmd-bin-7.30.0/lib/", "pmd-bin-7.30.0/LICENSE"]),
            member: "pmd-bin-7.30.0/LICENSE",
        },
    ],
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Engine {
    #[default]
    Checkstyle,
    Pmd,
}

fn run_java(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let java = super::kotlin::java()
        .context("Java linting needs Java; install a JDK or set JAVA_HOME or RASP_JAVA")?;
    let mut command = super::kotlin::jvm(java);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .with_context(|| format!("cannot run {}", java.display()))
}

pub(crate) fn is_java(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "java")
}

impl JavaFormat {
    const fn options(&self, style: Style) -> rasp_java::Options {
        rasp_java::Options {
            style: match style {
                Style::Google => rasp_java::Style::Google,
                Style::Aosp => rasp_java::Style::Aosp,
            },
            sort_imports: self.sort_imports,
            remove_unused_imports: self.remove_unused_imports,
            reflow_long_strings: self.reflow_long_strings,
            format_javadoc: self.format_javadoc,
            wrap_import_comments: true,
        }
    }
}

pub(crate) fn format_identity(
    key: &mut Key,
    files: &[PathBuf],
    options: &JavaFormat,
) -> Option<()> {
    key.part(Some(super::project_formatter::identity(files, |path| {
        let style = super::project_formatter::java_style(path, options.style);
        format!("{style:?}")
    })))
}

pub(crate) fn format(path: &Path, text: &str, options: &JavaFormat) -> Result<String> {
    let Some(style) = super::project_formatter::java_style(path, options.style) else {
        return Ok(text.to_owned());
    };
    let options = options.options(style);
    let formatted = crate::fmt::on_large_stacks(|| rasp_java::format(text, &options))?;
    formatted.map_err(|error| place(path, text, &error))
}

fn place(path: &Path, text: &str, error: &rasp_java::token::SyntaxError) -> anyhow::Error {
    let before = text.get(..error.offset as usize).unwrap_or(text);
    let line = before.rsplit('\n').next().unwrap_or_default();
    anyhow!(
        "{}:{}:{}: {}",
        path.display(),
        before.matches('\n').count() + 1,
        line.chars().count() + 1,
        error.message
    )
}

#[derive(Deserialize)]
struct PmdReport {
    #[serde(default)]
    files: Vec<PmdFile>,
    #[serde(default, rename = "processingErrors")]
    processing_errors: Vec<PmdError>,
    #[serde(default, rename = "configurationErrors")]
    configuration_errors: Vec<PmdConfigError>,
}

#[derive(Deserialize)]
struct PmdFile {
    filename: String,
    violations: Vec<PmdViolation>,
}

#[derive(Deserialize)]
struct PmdViolation {
    beginline: usize,
    begincolumn: usize,
    endline: usize,
    endcolumn: usize,
    description: String,
    rule: String,
    priority: u8,
}

#[derive(Deserialize)]
struct PmdError {
    filename: String,
    message: String,
}

#[derive(Deserialize)]
struct PmdConfigError {
    message: String,
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static CHECKSTYLE_LINE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^\[(WARN|ERROR|INFO)\] (.+?):(\d+):(?:(\d+):)? (.*) \[(\w+)\]$")
        .expect("valid checkstyle pattern")
});

fn prepared(root: &Path, options: &JavaLint) -> Result<Prepared> {
    let engine = options.engine;
    let (candidates, fallback): (&[&str], &str) = match engine {
        Engine::Checkstyle => (
            &["checkstyle.xml", "config/checkstyle/checkstyle.xml"],
            GOOGLE,
        ),
        Engine::Pmd => (
            &["pmd.xml", "pmd-ruleset.xml", "config/pmd/pmd.xml"],
            QUICKSTART,
        ),
    };
    if let Some(path) = &options.config {
        let config = root.join(path).to_string_lossy().into_owned();
        return Ok(Prepared::plain(config));
    }
    if matches!(engine, Engine::Checkstyle)
        && let Some(declared) = checkstyle_config::declared(root)
    {
        return declared.prepare();
    }
    let config = candidates
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
        .map_or_else(
            || fallback.to_owned(),
            |path| path.to_string_lossy().into_owned(),
        );
    Ok(Prepared::plain(config))
}

const GOOGLE: &str = "/google_checks.xml";
const SUN: &str = "/sun_checks.xml";
const GOOGLE_SUPPRESSIONS: [&str; 2] = [
    "checkstyle-suppressions.xml",
    "checkstyle-xpath-suppressions.xml",
];
const QUICKSTART: &str = "rulesets/java/quickstart.xml";

fn google_suppressions(root: &Path) -> Option<&'static str> {
    GOOGLE_SUPPRESSIONS
        .into_iter()
        .find(|name| root.join(name).is_file())
}

enum Rules {
    Google(Option<checkstyle::project::Suppressions>),
    Quickstart,
    Checkstyle(checkstyle::project::Config),
    Pmd(pmd::project::Config),
}

impl Rules {
    fn text<'b>(&self, bytes: &'b [u8]) -> Cow<'b, str> {
        match self {
            Self::Checkstyle(config) => config.text(bytes),
            _ => String::from_utf8_lossy(bytes),
        }
    }
}

enum Choice {
    BuiltIn {
        rules: Rules,
        left_out: Vec<Found>,
    },
    Official {
        prepared: Prepared,
        missing: Vec<String>,
    },
}

fn choose(root: &Path, options: &JavaLint) -> Result<Choice> {
    let prepared = prepared(root, options)?;
    let mut left_out = Vec::new();
    let rules = match (options.engine, prepared.config.as_str()) {
        (Engine::Checkstyle, GOOGLE) => {
            let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
            let [plain, xpath] = GOOGLE_SUPPRESSIONS;
            google_suppressions(root)
                .map(|_| checkstyle::project::Suppressions::new(plain, xpath, &read))
                .transpose()
                .map(Rules::Google)
        }
        (Engine::Pmd, QUICKSTART) => Ok(Rules::Quickstart),
        (Engine::Checkstyle, _) => checkstyle_rules(root, &prepared).map(|(rules, notes)| {
            left_out = notes;
            Rules::Checkstyle(rules)
        }),
        (Engine::Pmd, config) => std::fs::read_to_string(config)
            .ok()
            .and_then(|text| pmd::project::Ruleset::parse(&text))
            .ok_or_else(Vec::new)
            .and_then(|rules| pmd::project::Config::new(&rules))
            .map(Rules::Pmd),
    };
    Ok(match rules {
        Ok(rules) => Choice::BuiltIn { rules, left_out },
        Err(missing) => Choice::Official { prepared, missing },
    })
}

fn checkstyle_rules(
    root: &Path,
    prepared: &Prepared,
) -> Result<(checkstyle::project::Config, Vec<Found>), Vec<String>> {
    let folder = prepared.source.parent().unwrap_or(root);
    let bytes = std::fs::read(&prepared.config).unwrap_or_default();
    let text = checkstyle_compat::decoded(&bytes);
    let value = |name: &str| {
        if name == "config_loc" {
            return Some(folder.to_string_lossy().into_owned());
        }
        let mut properties = prepared.properties.iter();
        properties.find_map(|property| {
            let (known, value) = property.strip_prefix("-D")?.split_once('=')?;
            (known == name).then(|| value.to_owned())
        })
    };
    let place = |name: &str| {
        let places = [root.join(name), folder.join(name)];
        places.into_iter().find(|place| place.is_file())
    };
    let read = |name: &str| std::fs::read_to_string(place(name)?).ok();
    if prepared.config == SUN {
        let rules = checkstyle::project::Module::sun();
        return Ok((
            checkstyle::project::Config::with_files(&rules, &read)?,
            Vec::new(),
        ));
    }
    let load = |text: &str| {
        let rules = checkstyle::project::Module::parse_with(text, &value).ok_or_else(Vec::new)?;
        checkstyle::project::Config::with_files(&rules, &read)
    };
    let missing = match load(&text) {
        Ok(rules) => return Ok((rules, Vec::new())),
        Err(missing) => missing,
    };
    let places = checkstyle_compat::Places {
        folder,
        value: &value,
        has_file: &|name| place(name).is_some(),
    };
    let Some((text, left_out)) = checkstyle_compat::without_java(&text, &places) else {
        return Err(missing);
    };
    let path = crate::engine::relative(root, &prepared.source);
    let notes = left_out.iter().map(|note| left_out_finding(&path, note));
    Ok((load(&text)?, notes.collect()))
}

pub(crate) fn needs_java(root: &Path, options: &JavaLint) -> bool {
    !matches!(choose(root, options), Ok(Choice::BuiltIn { .. }))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &JavaLint) -> Result<Linted> {
    let (rules, reason) = match choose(root, options)? {
        Choice::BuiltIn { rules, left_out } => {
            let mut linted = built_in(root, files, &rules)?;
            linted.found.extend(left_out);
            match undecided(root, &rules, &linted)? {
                Some(reason) if super::kotlin::java().is_some() => {
                    (prepared(root, options)?, reason)
                }
                _ => return Ok(linted),
            }
        }
        Choice::Official { prepared, missing } => (prepared, super::java_rules::lacks(&missing)),
    };
    if super::kotlin::java().is_none() {
        return Ok(Linted::default());
    }
    let name = if rules.config == GOOGLE {
        google_suppressions(root).unwrap_or(GOOGLE).to_owned()
    } else {
        crate::engine::relative(root, &rules.source)
    };
    super::java_rules::note(options.engine, &name, &reason);
    let chunks = batches(root, files);
    match options.engine {
        Engine::Checkstyle => checkstyle_all(root, &chunks, rules),
        Engine::Pmd => run_chunks(PMD.name, &chunks, |sources| {
            pmd(root, sources, &rules.config).map(Linted::from)
        }),
    }
}

fn batches(root: &Path, files: &[PathBuf]) -> Vec<Vec<String>> {
    let (large, small): (Vec<&PathBuf>, Vec<&PathBuf>) = files.iter().partition(|path| {
        std::fs::metadata(path)
            .is_ok_and(|file| usize::try_from(file.len()).is_ok_and(|len| len > super::LARGE_FILE))
    });
    large
        .chunks(1)
        .chain(small.chunks(256))
        .map(|chunk| {
            chunk
                .iter()
                .map(|path| crate::engine::relative(root, path))
                .collect()
        })
        .collect()
}

fn undecided(root: &Path, rules: &Rules, linted: &Linted) -> Result<Option<String>> {
    if matches!(rules, Rules::Google(None) | Rules::Quickstart) {
        return Ok(None);
    }
    crate::fmt::on_large_stacks(|| {
        let is_java = |failure: &&FileFailure| {
            std::fs::read(root.join(&failure.path))
                .is_ok_and(|bytes| checkstyle::check(&failure.path, &rules.text(&bytes)).is_ok())
        };
        let first = linted.failed.iter().find(is_java);
        first.map(|failure| format!("rasp cannot decide its rules here: {}", failure.reason))
    })
}

fn run_chunks(
    tool: &'static str,
    chunks: &[Vec<String>],
    run: impl Fn(&[String]) -> Result<Linted> + Sync,
) -> Result<Linted> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let runs = super::run_bounded(chunks.iter().collect(), cores, |sources| {
        run_halves(tool, sources, &run)
    });
    let mut linted = Linted::default();
    for run in runs {
        let run = run.map_err(|_| anyhow!("the Java linter panicked"))??;
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
    }
    Ok(linted)
}

fn run_halves(
    tool: &'static str,
    sources: &[String],
    run: &impl Fn(&[String]) -> Result<Linted>,
) -> Result<Linted> {
    let stopped = match run(sources) {
        Ok(linted) => return Ok(linted),
        Err(error) => match error.downcast::<Crashed>() {
            Ok(crashed) => crashed.to_string(),
            Err(other) => other.downcast::<crate::child::Stopped>()?.to_string(),
        },
    };
    let mut linted = Linted::default();
    if let [path] = sources {
        linted.failed.push(FileFailure {
            tool,
            path: path.clone(),
            reason: stopped,
        });
        return Ok(linted);
    }
    for half in sources.chunks(sources.len().div_ceil(2)) {
        let half = run_halves(tool, half, run)?;
        linted.found.extend(half.found);
        linted.failed.extend(half.failed);
    }
    Ok(linted)
}

#[derive(Debug)]
struct Crashed(&'static str);

impl std::fmt::Display for Crashed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "java ran into {}", self.0)
    }
}

impl std::error::Error for Crashed {}

fn crashed(stderr: &str) -> Option<Crashed> {
    ["java.lang.StackOverflowError", "java.lang.OutOfMemoryError"]
        .into_iter()
        .find(|error| stderr.contains(error))
        .map(Crashed)
}

fn checkstyle_all(root: &Path, chunks: &[Vec<String>], mut rules: Prepared) -> Result<Linted> {
    let failed = match run_chunks(CHECKSTYLE.name, chunks, |sources| {
        checkstyle(root, sources, &rules)
    }) {
        Ok(linted) => return Ok(linted),
        Err(error) => error,
    };
    let config = PathBuf::from(&rules.config);
    if !config.is_file() {
        return Err(failed);
    }
    let folder = rules.source.parent().unwrap_or(root);
    let adapted =
        checkstyle_compat::adapt(&config, folder, |config| load_error(root, config, &rules))?;
    let Some(adapted) = adapted else {
        return Err(failed);
    };
    rules.config = adapted.config.to_string_lossy().into_owned();
    let path = crate::engine::relative(root, &rules.source);
    let mut linted = run_chunks(CHECKSTYLE.name, chunks, |sources| {
        checkstyle(root, sources, &rules)
    })?;
    linted.found.extend(
        adapted
            .left_out
            .iter()
            .map(|left_out| left_out_finding(&path, left_out)),
    );
    Ok(linted)
}

fn left_out_finding(path: &str, left_out: &LeftOut) -> Found {
    Found {
        rule: "checkstyle/config".to_owned(),
        severity: Severity::Warn,
        path: path.to_owned(),
        line: left_out.line,
        column: 1,
        end_line: left_out.line,
        end_column: 1,
        message: left_out.message.clone(),
        fixes: Vec::new(),
    }
}

fn load_error(root: &Path, config: &Path, rules: &Prepared) -> Result<Option<String>> {
    let dir = tempfile::tempdir()?;
    let probe = dir.path().join("Probe.java");
    std::fs::write(&probe, "class Probe {}\n")?;
    let output = run_checkstyle(root, &[probe.to_string_lossy().into_owned()], config, rules)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.contains("Audit done.") {
        return Ok(None);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok(Some(format!("{stdout}\n{stderr}")))
}

fn built_in(root: &Path, files: &[PathBuf], rules: &Rules) -> Result<Linted> {
    let paths: Vec<String> = files.iter().map(|file| slashed(file)).collect();
    let firsts = match rules {
        Rules::Checkstyle(config) => config.firsts(paths.iter().map(String::as_str)),
        _ => vec![false; files.len()],
    };
    let runs: Vec<std::thread::Result<Result<Vec<Found>>>> = crate::fmt::on_large_stacks(|| {
        (files.par_iter(), firsts)
            .into_par_iter()
            .map(|(file, is_first)| {
                let run = || check(root, file, rules, is_first);
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
            })
            .collect()
    })?;
    let mut linted = Linted::from(Vec::new());
    for (file, run) in files.iter().zip(runs) {
        let reason = match run {
            Ok(Ok(found)) => {
                linted.found.extend(found);
                continue;
            }
            Ok(Err(error)) => error.to_string(),
            Err(panic) => super::panic_message(panic.as_ref()).to_owned(),
        };
        linted.failed.push(FileFailure {
            tool: match rules {
                Rules::Google(_) | Rules::Checkstyle(_) => CHECKSTYLE.name,
                Rules::Quickstart | Rules::Pmd(_) => PMD.name,
            },
            path: crate::engine::relative(root, file),
            reason,
        });
    }
    Ok(linted)
}

fn slashed(file: &Path) -> String {
    file.to_string_lossy().replace('\\', "/")
}

fn check(root: &Path, file: &Path, rules: &Rules, is_first: bool) -> Result<Vec<Found>> {
    let bytes = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let text = rules.text(&bytes);
    let path = crate::engine::relative(root, file);
    let full = slashed(file);
    let found = match rules {
        Rules::Google(hidden) => {
            let findings = checkstyle::check(&full, &text).and_then(|findings| match hidden {
                Some(hidden) => hidden.keep(&full, &text, findings),
                None => Ok(findings),
            });
            findings.map(|findings| {
                let findings = findings.into_iter();
                findings
                    .map(|finding| {
                        let place = (finding.line, finding.column);
                        line_finding(&path, finding.rule, Severity::Warn, place, finding.message)
                    })
                    .collect()
            })
        }
        Rules::Checkstyle(config) => if is_first {
            config.check_first(&full, &text)
        } else {
            config.check(&full, &text)
        }
        .map(|findings| {
            let findings = findings.into_iter();
            findings
                .map(|finding| {
                    let severity = match finding.severity {
                        checkstyle::project::Severity::Error => Severity::Error,
                        _ => Severity::Warn,
                    };
                    let place = (finding.line, finding.column);
                    line_finding(&path, &finding.rule, severity, place, finding.message)
                })
                .collect()
        }),
        Rules::Quickstart => {
            pmd::check(&full, &text).map(|violations| pmd_findings(&path, violations))
        }
        Rules::Pmd(config) => config
            .check(&full, &text)
            .map(|violations| pmd_findings(&path, violations)),
    };
    found.map_err(|error| place(file, &text, &error))
}

fn line_finding(
    path: &str,
    rule: &str,
    severity: Severity,
    (line, column): (u32, Option<u32>),
    message: String,
) -> Found {
    let (line, column) = (line as usize, column.unwrap_or(1) as usize);
    Found {
        rule: format!("checkstyle/{rule}"),
        severity,
        path: path.to_owned(),
        line,
        column,
        end_line: line,
        end_column: column,
        message,
        fixes: Vec::new(),
    }
}

fn pmd_findings(path: &str, violations: Vec<pmd::Violation>) -> Vec<Found> {
    let violations = violations.into_iter();
    violations
        .map(|violation| Found {
            rule: format!("pmd/{}", violation.rule),
            severity: pmd_severity(violation.priority),
            path: path.to_owned(),
            line: violation.start.0 as usize,
            column: violation.start.1 as usize,
            end_line: violation.end.0 as usize,
            end_column: violation.end.1 as usize,
            message: violation.message,
            fixes: Vec::new(),
        })
        .collect()
}

const fn pmd_severity(priority: u8) -> Severity {
    if priority <= 2 {
        Severity::Error
    } else {
        Severity::Warn
    }
}

fn checkstyle(root: &Path, sources: &[String], rules: &Prepared) -> Result<Linted> {
    let mut linted = Linted::default();
    let mut rest = sources;
    loop {
        let (found, stopped) = checkstyle_until_stopped(root, rest, rules)?;
        linted.found.extend(found);
        let Some(Unparsable { index, reason }) = stopped else {
            return Ok(linted);
        };
        let (done, after) = rest.split_at_checked(index + 1).unwrap_or((rest, &[]));
        linted.failed.extend(done.last().map(|path| FileFailure {
            tool: "checkstyle",
            path: path.clone(),
            reason,
        }));
        if after.is_empty() {
            return Ok(linted);
        }
        rest = after;
    }
}

struct Unparsable {
    index: usize,
    reason: String,
}

fn stopped_on(stderr: &str, sources: &[String]) -> Option<Unparsable> {
    let path = stderr
        .lines()
        .find_map(|line| {
            line.split_once("Exception was thrown while processing ")
                .or_else(|| line.split_once("Error was thrown while processing "))
        })
        .map(|(_, path)| path.trim().replace('\\', "/"))?;
    let index = sources.iter().position(|source| *source == path)?;
    let reason = stderr
        .lines()
        .rev()
        .filter(|line| line.starts_with("Caused by: "))
        .find_map(|line| line.split_once("Exception: "))
        .map_or_else(
            || {
                crashed(stderr)
                    .map_or_else(|| "it could not be parsed".to_owned(), |c| c.to_string())
            },
            |(_, reason)| reason.trim().to_owned(),
        );
    Some(Unparsable { index, reason })
}

fn run_checkstyle(
    root: &Path,
    sources: &[String],
    config: &Path,
    rules: &Prepared,
) -> Result<Output> {
    let mut args = rules.properties.clone();
    if let Some(folder) = rules.source.parent().filter(|_| rules.source.is_file()) {
        args.push(format!("-Dconfig_loc={}", folder.display()));
    }
    args.extend([
        "-jar".to_owned(),
        CHECKSTYLE.binary()?.to_string_lossy().into_owned(),
        "-c".to_owned(),
        config.to_string_lossy().into_owned(),
    ]);
    args.extend(sources.iter().cloned());
    run_java(
        &args,
        None,
        root,
        crate::child::Limits::per_batch(sources.len()),
    )
}

fn checkstyle_until_stopped(
    root: &Path,
    sources: &[String],
    rules: &Prepared,
) -> Result<(Vec<Found>, Option<Unparsable>)> {
    let output = run_checkstyle(root, sources, Path::new(&rules.config), rules)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut found = Vec::new();
    let mut matched = false;
    for line in stdout.lines() {
        let Some(caps) = CHECKSTYLE_LINE.captures(line) else {
            continue;
        };
        matched = true;
        let number = |i: usize| {
            caps.get(i)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1)
        };
        let (line, column) = (number(3), number(4));
        let file = root.join(caps.get(2).map_or("", |m| m.as_str()));
        found.push(Found {
            rule: format!("checkstyle/{}", caps.get(6).map_or("", |m| m.as_str())),
            severity: if caps.get(1).is_some_and(|m| m.as_str() == "ERROR") {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: crate::engine::relative(root, &file),
            line,
            column,
            end_line: line,
            end_column: column,
            message: caps.get(5).map_or("", |m| m.as_str()).to_owned(),
            fixes: Vec::new(),
        });
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stopped = stopped_on(&stderr, sources);
    let finished = matched || stdout.contains("Audit done.");
    if stopped.is_none()
        && let Some(crash) = crashed(&stderr)
    {
        return Err(crash.into());
    }
    if stopped.is_none() && (!finished || stderr.contains("CheckstyleException")) {
        bail!("checkstyle failed: {}", super::reason(&output));
    }
    Ok((found, stopped))
}

fn pmd(root: &Path, sources: &[String], ruleset: &str) -> Result<Vec<Found>> {
    let lib = PMD
        .binary()?
        .parent()
        .context("pmd has no install directory")?
        .join("lib");
    let separator = if cfg!(windows) { ";" } else { ":" };
    let classpath = format!("{}{separator}{}", lib.join("*").display(), lib.display());
    let mut args = vec![
        "-cp".to_owned(),
        classpath,
        "net.sourceforge.pmd.cli.PmdCli".to_owned(),
        "check".to_owned(),
        "--no-cache".to_owned(),
        "--no-progress".to_owned(),
        "-f".to_owned(),
        "json".to_owned(),
        "-R".to_owned(),
        ruleset.to_owned(),
        "--".to_owned(),
    ];
    args.extend(sources.iter().cloned());
    let output = run_java(
        &args,
        None,
        root,
        crate::child::Limits::per_batch(sources.len()),
    )?;
    let crash = crashed(&String::from_utf8_lossy(&output.stderr));
    let Ok(report) = serde_json::from_slice::<PmdReport>(&output.stdout) else {
        if let Some(crash) = crash {
            return Err(crash.into());
        }
        bail!("pmd failed: {}", super::reason(&output));
    };
    if report.processing_errors.is_empty()
        && let Some(crash) = crash
    {
        return Err(crash.into());
    }
    let mut found = Vec::new();
    if let Some(error) = report.configuration_errors.first() {
        bail!("pmd configuration error: {}", error.message);
    }
    for file in report.files {
        let path = crate::engine::relative(root, &root.join(&file.filename));
        for violation in file.violations {
            found.push(Found {
                rule: format!("pmd/{}", violation.rule),
                severity: pmd_severity(violation.priority),
                path: path.clone(),
                line: violation.beginline,
                column: violation.begincolumn,
                end_line: violation.endline,
                end_column: violation.endcolumn,
                message: violation.description,
                fixes: Vec::new(),
            });
        }
    }
    for error in report.processing_errors {
        let path = crate::engine::relative(root, &root.join(&error.filename));
        found.push(Found {
            rule: "pmd/processing-error".to_owned(),
            severity: Severity::Error,
            path,
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: error.message.lines().next().unwrap_or_default().to_owned(),
            fixes: Vec::new(),
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{JavaFormat, Path, Style, format};

    #[test]
    fn defaults_keep_every_pass_on() {
        let all = rasp_java::Options::default();
        let empty: JavaFormat = toml::from_str("").unwrap();
        let config = crate::config::Config::parse("", Path::new("rasp.toml")).unwrap();
        for options in [&JavaFormat::default(), &empty, &config.fmt.java] {
            assert_eq!(options.options(Style::default()), all);
        }
        let set: JavaFormat = toml::from_str("style = \"aosp\"\nsort_imports = false\n").unwrap();
        let expected = rasp_java::Options {
            style: rasp_java::Style::Aosp,
            sort_imports: false,
            ..all
        };
        assert_eq!(set.style, Some(Style::Aosp));
        assert_eq!(set.options(Style::Aosp), expected);
    }

    #[test]
    fn an_error_names_the_place() {
        let text = "class A {\n  String s = \"\u{e9}\" + ;\n}\n";
        let error = format(Path::new("a/A.java"), text, &JavaFormat::default()).unwrap_err();
        assert!(error.to_string().starts_with("a/A.java:2:20: "), "{error}");
    }
}
