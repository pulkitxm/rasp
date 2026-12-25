use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::Output;
use std::sync::LazyLock;

use anyhow::{Context as _, Result, anyhow, bail};
use rasp_java::lint::{checkstyle, pmd};
use rayon::iter::Either;
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::checkstyle_compat::{self, LeftOut};
use super::checkstyle_config::{self, Prepared};
use super::checkstyle_report;
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::missing::Absent;
use super::pmd_level::{Level, Problem};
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

const PMD_JAVA_JARS: Archive = Archive::ZipSpans(
    &[
        (5_996, 10_788),
        (13_134_236, 13_674_421),
        (15_287_935, 15_587_302),
        (16_776_108, 16_844_425),
        (17_327_610, 17_375_572),
        (18_600_768, 20_375_646),
        (36_588_547, 36_744_187),
        (36_836_170, 36_870_241),
        (40_168_437, 40_450_496),
        (41_046_417, 41_173_424),
        (47_978_963, 47_992_383),
        (48_729_232, 48_765_682),
        (49_170_889, 49_213_287),
        (61_177_560, 62_148_881),
        (67_174_233, 67_421_944),
        (122_885_094, 123_575_786),
        (123_745_903, 124_136_648),
        (124_611_200, 124_773_412),
        (125_214_357, 125_396_884),
        (126_332_464, 131_778_549),
        (133_116_457, 134_033_590),
    ],
    &["pmd-bin-7.30.0/"],
);

pub(crate) static PMD_JAVA: Tool = Tool {
    name: "pmd",
    version: "7.30.0",
    env: "RASP_PMD",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "29f0ab267921046a9a1ede8f2dad5bd2372b7158040569a8629f163886defa16",
            archive: PMD_JAVA_JARS,
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "29f0ab267921046a9a1ede8f2dad5bd2372b7158040569a8629f163886defa16",
            archive: PMD_JAVA_JARS,
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "29f0ab267921046a9a1ede8f2dad5bd2372b7158040569a8629f163886defa16",
            archive: PMD_JAVA_JARS,
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "29f0ab267921046a9a1ede8f2dad5bd2372b7158040569a8629f163886defa16",
            archive: PMD_JAVA_JARS,
            member: "pmd-bin-7.30.0/LICENSE",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
            sha256: "29f0ab267921046a9a1ede8f2dad5bd2372b7158040569a8629f163886defa16",
            archive: PMD_JAVA_JARS,
            member: "pmd-bin-7.30.0/LICENSE",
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

impl JavaLint {
    pub(super) const fn families(&self) -> &'static [&'static str] {
        match self.engine {
            Engine::Checkstyle => &["checkstyle"],
            Engine::Pmd => &["pmd"],
        }
    }
}

fn run_java(
    tool: &str,
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let java = super::kotlin::java()
        .context("Java is not installed; install a JDK or set JAVA_HOME or RASP_JAVA")?;
    let mut command = super::kotlin::jvm(java, super::kotlin::Compiler::Quick);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, tool, java))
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
    let style = super::project_formatter::java_style(path, options.style)?;
    let options = options.options(style);
    let formatted = crate::fmt::on_large_stacks(|| rasp_java::format(text, &options))?;
    formatted.map_err(|error| anyhow!("{}:{}", path.display(), place(text, &error)))
}

fn place(text: &str, error: &rasp_java::token::SyntaxError) -> String {
    let before = text.get(..error.offset as usize).unwrap_or(text);
    let line = before.rsplit('\n').next().unwrap_or_default();
    format!(
        "{}:{}: {}",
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
    #[serde(default)]
    rule: String,
    message: String,
}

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
    let tool = match options.engine {
        Engine::Checkstyle => CHECKSTYLE.name,
        Engine::Pmd => PMD.name,
    };
    let (closed, open) = without_closed(root, files, tool);
    let mut linted = lint_open(root, open, options, tool)?;
    linted.failed.extend(closed);
    Ok(linted)
}

fn lint_open(
    root: &Path,
    files: Vec<PathBuf>,
    options: &JavaLint,
    tool: &'static str,
) -> Result<Linted> {
    let (rules, left_out) = match choose(root, options)? {
        Choice::BuiltIn { rules, left_out } => (rules, left_out),
        Choice::Official { prepared, missing } => {
            if !super::kotlin::available() {
                return Ok(Linted {
                    absent: vec![Absent::java(files)],
                    ..Linted::default()
                });
            }
            let reason = super::java_rules::lacks(&missing);
            return official(root, &files, options, tool, prepared, &reason);
        }
    };
    let mut linted = built_in(root, &files, &rules)?;
    linted.found.extend(left_out);
    if linted.failed.is_empty() {
        return Ok(linted);
    }
    let retry = undecided(root, &rules, &linted)?
        .map(|reason| (files.clone(), reason))
        .or_else(|| older_java(root, &files, options.engine, &linted));
    let Some((mut refused, reason)) = retry else {
        return Ok(linted);
    };
    if !super::kotlin::available() {
        return Ok(linted);
    }
    let rules = prepared(root, options)?;
    if checks_folders(&rules) {
        refused = files;
    }
    match official(root, &refused, options, tool, rules, &reason) {
        Ok(run) => replace(root, &mut linted, &refused, run),
        Err(error) => super::java_rules::warn(format!(
            "the official {tool} could not run; {reason}: {error}"
        )),
    }
    Ok(linted)
}

const UNREAD: [&str; 2] = ["illegal character '\\u{1a}'", "unicode escapes outside of"];

static NEWER_NAMES: LazyLock<Regex> =
    LazyLock::new(|| used_as_names("_|permits|record|sealed|var|yield"));

static NEWER_KEYWORDS: LazyLock<Regex> =
    LazyLock::new(|| used_as_names("_|assert|enum|permits|record|sealed|var|yield"));

#[expect(clippy::unwrap_used, reason = "the pattern is a constant")]
fn used_as_names(words: &str) -> Regex {
    Regex::new(&format!(
        r"\b(?:class|interface|extends|implements|new)\s+(?:{words})\b|\b(?:{words})\s*[=;,.\[)]"
    ))
    .unwrap()
}

fn checks_folders(rules: &Prepared) -> bool {
    rules.config == SUN
        || std::fs::read(&rules.config)
            .is_ok_and(|bytes| checkstyle_compat::decoded(&bytes).contains("JavadocPackage"))
}

fn older_java(
    root: &Path,
    files: &[PathBuf],
    engine: Engine,
    linted: &Linted,
) -> Option<(Vec<PathBuf>, String)> {
    let names = match engine {
        Engine::Checkstyle => &NEWER_NAMES,
        Engine::Pmd => &NEWER_KEYWORDS,
    };
    let is_older = |failure: &&FileFailure| {
        let bytes = std::fs::read(root.join(&failure.path)).unwrap_or_default();
        UNREAD.iter().any(|reason| failure.reason.contains(reason))
            || names.is_match(&String::from_utf8_lossy(&bytes))
    };
    let refused: Vec<&FileFailure> = linted.failed.iter().filter(is_older).collect();
    let FileFailure { path, reason, .. } = refused.first()?;
    let reason = format!("rasp cannot read {path} as the newest Java, {reason}");
    let paths: HashSet<&str> = refused.iter().map(|one| one.path.as_str()).collect();
    let is_refused = |file: &&PathBuf| paths.contains(crate::engine::relative(root, file).as_str());
    Some((files.iter().filter(is_refused).cloned().collect(), reason))
}

fn replace(root: &Path, linted: &mut Linted, files: &[PathBuf], run: Linted) {
    let paths: HashSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    linted.found.retain(|found| !paths.contains(&found.path));
    linted
        .failed
        .retain(|failure| !paths.contains(&failure.path));
    let found = run.found.into_iter();
    linted
        .found
        .extend(found.filter(|found| paths.contains(&found.path)));
    linted.failed.extend(run.failed);
    linted.absent.extend(run.absent);
}

fn official(
    root: &Path,
    files: &[PathBuf],
    options: &JavaLint,
    tool: &'static str,
    rules: Prepared,
    reason: &str,
) -> Result<Linted> {
    let name = if rules.config == GOOGLE {
        google_suppressions(root).unwrap_or(GOOGLE).to_owned()
    } else {
        crate::engine::relative(root, &rules.source)
    };
    let chunks = batches(root, files);
    let mut linted = match options.engine {
        Engine::Checkstyle => checkstyle_all(root, &chunks, rules),
        Engine::Pmd => {
            let pmd_tool = pmd_tool(&rules);
            let ruleset = one_ruleset(root, rules.config);
            run_chunks(tool, &chunks, |sources| {
                pmd(root, sources, &ruleset, pmd_tool)
            })
        }
    }?;
    let mut config = HashSet::new();
    linted
        .found
        .retain(|found| found.rule != "pmd/config" || config.insert(found.message.clone()));
    super::java_rules::note(options.engine, &name, reason);
    Ok(linted)
}

fn one_ruleset(root: &Path, config: String) -> String {
    if !config.contains(',') {
        return config;
    }
    let near = crate::engine::relative(root, Path::new(&config));
    if near.contains(',') {
        config
    } else {
        format!("./{near}")
    }
}

fn argument(path: &str) -> String {
    let dot = if path.starts_with(['-', '@']) {
        "./"
    } else {
        ""
    };
    format!("{dot}{path}")
}

fn without_closed(
    root: &Path,
    files: &[PathBuf],
    tool: &'static str,
) -> (Vec<FileFailure>, Vec<PathBuf>) {
    files.par_iter().partition_map(|file| {
        let path = crate::engine::relative(root, file);
        let reason = if file.to_str().is_none() {
            "its path is not valid UTF-8".to_owned()
        } else {
            match std::fs::File::open(root.join(&path)) {
                Ok(_) => return Either::Right(file.clone()),
                Err(error) => format!("the file cannot be opened: {error}"),
            }
        };
        Either::Left(FileFailure { tool, path, reason })
    })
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
    let runs = super::run_bounded(chunks.iter().collect(), super::cores(), |sources| {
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
    let reason = match run(sources) {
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
            reason,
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
struct Crashed(Cow<'static, str>);

const ENDED_EARLY: Crashed = Crashed(Cow::Borrowed("a signal that ended it early"));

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
        .map(|error| Crashed(error.into()))
}

fn uncaught(stderr: &str) -> Option<Crashed> {
    let error = stderr
        .lines()
        .find_map(|line| line.strip_prefix("Exception in thread "))?;
    let cause = stderr
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("Caused by: "));
    let error = cause
        .or_else(|| error.split_once("\" ").map(|(_, error)| error))
        .unwrap_or(error);
    Some(Crashed(error.trim_end().to_owned().into()))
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
    if checkstyle_report::read(&stdout).finished {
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
    found.map_err(|error| anyhow!(place(&text, &error)))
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
        let (part, stopped) = checkstyle_until_stopped(root, rest, rules)?;
        linted.found.extend(part.found);
        linted.failed.extend(part.failed);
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
    let index = stderr
        .lines()
        .filter(|line| {
            line.starts_with("com.puppycrawl.tools.checkstyle.api.CheckstyleException: ")
                || line.starts_with("Exception in thread ")
        })
        .find_map(|line| {
            let line = line.trim_end().replace('\\', "/");
            if let Some((_, path)) = line.split_once(" was thrown while processing ") {
                return sources.iter().position(|source| argument(source) == path);
            }
            sources
                .iter()
                .enumerate()
                .filter(|(_, source)| line.ends_with(&format!(" {}", argument(source))))
                .max_by_key(|(_, source)| source.len())
                .map(|(index, _)| index)
        })?;
    let reason = checkstyle_report::cause(stderr)
        .map(str::to_owned)
        .or_else(|| {
            crashed(stderr)
                .or_else(|| uncaught(stderr))
                .map(|crash| crash.to_string())
        })
        .unwrap_or_else(|| "it could not be parsed".to_owned());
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
        "-f".to_owned(),
        "xml".to_owned(),
        "-c".to_owned(),
        config.to_string_lossy().into_owned(),
    ]);
    args.extend(sources.iter().map(|path| argument(path)));
    run_java(
        "checkstyle",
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
) -> Result<(Linted, Option<Unparsable>)> {
    let output = run_checkstyle(root, sources, Path::new(&rules.config), rules)?;
    let report = checkstyle_report::read(&String::from_utf8_lossy(&output.stdout));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stopped = stopped_on(&stderr, sources);
    if stopped.is_none() {
        let died = !report.finished && output.status.code().is_none();
        if let Some(crash) = crashed(&stderr).or_else(|| died.then_some(ENDED_EARLY)) {
            return Err(crash.into());
        }
        if !report.finished || stderr.contains("CheckstyleException") {
            bail!("checkstyle failed: {}", super::reason(&output));
        }
        if let Some(crash) = uncaught(&stderr) {
            return Err(crash.into());
        }
    }
    let opened = stopped
        .as_ref()
        .and_then(|stopped| sources.get(..stopped.index))
        .unwrap_or(sources);
    let paths = project_paths(root, &report.files, rules);
    let mut linted = Linted {
        failed: never_opened(root, opened, &paths, rules)?,
        ..Linted::default()
    };
    for violation in report.violations {
        let path = paths
            .get(violation.file.as_str())
            .cloned()
            .unwrap_or_default();
        linted.found.push(Found {
            rule: format!("checkstyle/{}", violation.rule),
            severity: if violation.error {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: path.clone(),
            line: violation.line,
            column: violation.column,
            end_line: violation.line,
            end_column: violation.column,
            message: violation.message.clone(),
            fixes: Vec::new(),
        });
        if violation.unfinished {
            linted.failed.push(FileFailure {
                tool: CHECKSTYLE.name,
                path,
                reason: violation.message,
            });
        }
    }
    Ok((linted, stopped))
}

fn project_paths<'a>(
    root: &Path,
    reported: &'a [String],
    rules: &Prepared,
) -> HashMap<&'a str, String> {
    let base = reported
        .iter()
        .any(|file| !Path::new(file).is_absolute())
        .then(|| {
            let config = std::fs::read(&rules.config).ok()?;
            let folder = dunce::simplified(rules.source.parent()?);
            checkstyle_compat::basedir(
                &checkstyle_compat::decoded(&config),
                folder,
                &rules.properties,
            )
        })
        .flatten();
    let base = base.as_deref().unwrap_or(root);
    reported
        .iter()
        .map(|file| {
            let path = without_dots(&base.join(file));
            (file.as_str(), crate::engine::relative(root, &path))
        })
        .collect()
}

fn without_dots(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = plain.pop(),
            _ => plain.push(part),
        }
    }
    plain
}

fn never_opened(
    root: &Path,
    sources: &[String],
    reported: &HashMap<&str, String>,
    rules: &Prepared,
) -> Result<Vec<FileFailure>> {
    let seen: HashSet<&String> = reported.values().collect();
    let (plain, other): (Vec<&String>, Vec<&String>) = sources
        .iter()
        .filter(|source| !seen.contains(source))
        .partition(|source| source.is_ascii());
    let other: Vec<String> = other.into_iter().cloned().collect();
    let lost = plain
        .into_iter()
        .filter(|source| !root.join(source).exists())
        .cloned()
        .chain(out_of_reach(root, other, rules)?);
    Ok(lost
        .map(|path| FileFailure {
            tool: CHECKSTYLE.name,
            path,
            reason: "checkstyle did not open it".to_owned(),
        })
        .collect())
}

const NO_CHECKS: &str = r#"<?xml version="1.0"?>
<!DOCTYPE module PUBLIC "-//Checkstyle//DTD Checkstyle Configuration 1.3//EN" "https://checkstyle.org/dtds/configuration_1_3.dtd">
<module name="Checker"/>
"#;

fn out_of_reach(root: &Path, sources: Vec<String>, rules: &Prepared) -> Result<Vec<String>> {
    if sources.is_empty() {
        return Ok(sources);
    }
    let dir = tempfile::tempdir()?;
    let config = dir.path().join("checkstyle.xml");
    std::fs::write(&config, NO_CHECKS)?;
    let output = run_checkstyle(root, &sources, &config, rules)?;
    let report = checkstyle_report::read(&String::from_utf8_lossy(&output.stdout));
    if report.files.len() == sources.len() {
        return Ok(Vec::new());
    }
    let seen: HashSet<String> = report
        .files
        .iter()
        .map(|file| crate::engine::relative(root, &root.join(file)))
        .collect();
    Ok(sources
        .into_iter()
        .filter(|source| !seen.contains(source))
        .collect())
}

fn pmd(root: &Path, sources: &[String], ruleset: &str, tool: &Tool) -> Result<Linted> {
    let mut linted = Linted::default();
    let mut waiting = BTreeMap::new();
    match run_pmd(root, sources, ruleset, Level::Newest, tool) {
        Ok(mut report) => {
            let unusable = std::mem::take(&mut report.configuration_errors);
            linted.found = unusable_rules(root, ruleset, unusable);
            take(root, report, Level::Newest, &[], &mut linted, &mut waiting);
        }
        Err(error) => {
            let ([path], Some(reason)) = (sources, gave_up(&error)) else {
                return Err(error);
            };
            leave_unfinished(&mut linted, path.clone(), &Problem::stopped(reason));
        }
    }
    while let Some((level, files)) = waiting.pop_last() {
        run_again(
            root,
            (ruleset, tool),
            level,
            files,
            &mut linted,
            &mut waiting,
        );
    }
    Ok(linted)
}

fn unusable_rules(root: &Path, ruleset: &str, errors: Vec<PmdConfigError>) -> Vec<Found> {
    errors
        .into_iter()
        .map(|error| Found {
            rule: "pmd/config".to_owned(),
            severity: Severity::Warn,
            path: crate::engine::relative(root, &root.join(ruleset)),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: format!("PMD cannot use the rule {}: {}", error.rule, error.message),
            fixes: Vec::new(),
        })
        .collect()
}

fn run_again(
    root: &Path,
    (ruleset, tool): (&str, &Tool),
    level: Level,
    mut files: Vec<(String, Problem)>,
    linted: &mut Linted,
    waiting: &mut Waiting,
) {
    let sources: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
    let error = match run_pmd(root, &sources, ruleset, level, tool) {
        Ok(report) => return take(root, report, level, &files, linted, waiting),
        Err(error) => error,
    };
    if files.len() > 1 {
        let rest = files.split_off(files.len().div_ceil(2));
        run_again(root, (ruleset, tool), level, files, linted, waiting);
        return run_again(root, (ruleset, tool), level, rest, linted, waiting);
    }
    for (path, problem) in files {
        let problem = gave_up(&error).map_or_else(|| problem.followed_by(&error), Problem::stopped);
        leave_unfinished(linted, path, &problem);
    }
}

fn gave_up(error: &anyhow::Error) -> Option<String> {
    let crashed = error.downcast_ref::<Crashed>().map(ToString::to_string);
    crashed.or_else(|| {
        error
            .downcast_ref::<crate::child::Stopped>()
            .map(ToString::to_string)
    })
}

type Waiting = BTreeMap<Level, Vec<(String, Problem)>>;

fn take(
    root: &Path,
    report: PmdReport,
    level: Level,
    earlier: &[(String, Problem)],
    linted: &mut Linted,
    waiting: &mut Waiting,
) {
    linted.found.extend(violations(root, report.files));
    for error in report.processing_errors {
        let path = crate::engine::relative(root, &root.join(&error.filename));
        let problem = Problem::read(&error.message, &error.filename);
        let text = || std::fs::read(root.join(&path)).unwrap_or_default();
        let older = level
            .asked_for(&problem)
            .or_else(|| level.for_old_name(&problem, &String::from_utf8_lossy(&text())));
        if let Some(older) = older {
            waiting.entry(older).or_default().push((path, problem));
            continue;
        }
        let first = earlier
            .iter()
            .find(|(known, _)| *known == path)
            .filter(|(_, first)| first.may_be_an_old_name() || problem.only_needs_newer_java())
            .map_or(&problem, |(_, first)| first);
        leave_unfinished(linted, path.clone(), first);
    }
}

fn leave_unfinished(linted: &mut Linted, path: String, problem: &Problem) {
    let reason = problem.to_string();
    if linted
        .failed
        .iter()
        .any(|failed| failed.path == path && failed.reason == reason)
    {
        return;
    }
    linted.failed.push(FileFailure {
        tool: PMD.name,
        path: path.clone(),
        reason,
    });
    let (line, column) = problem.place.unwrap_or((1, 1));
    linted.found.push(Found {
        rule: "pmd/processing-error".to_owned(),
        severity: Severity::Error,
        path,
        line,
        column,
        end_line: line,
        end_column: column,
        message: format!("PMD could not finish this file: {}", problem.reason),
        fixes: Vec::new(),
    });
}

fn violations(root: &Path, files: Vec<PmdFile>) -> Vec<Found> {
    files
        .into_iter()
        .flat_map(|file| {
            let path = crate::engine::relative(root, &root.join(&file.filename));
            file.violations.into_iter().map(move |violation| Found {
                rule: format!("pmd/{}", violation.rule),
                severity: pmd_severity(violation.priority),
                path: path.clone(),
                line: violation.beginline,
                column: violation.begincolumn,
                end_line: violation.endline,
                end_column: violation.endcolumn,
                message: violation.description,
                fixes: Vec::new(),
            })
        })
        .collect()
}

fn is_java_only(ruleset: &str) -> bool {
    std::fs::read_to_string(ruleset).is_ok_and(|text| reads_java(&text))
}

fn reads_java(ruleset: &str) -> bool {
    let text = ruleset.replace(char::is_whitespace, "").replace('\'', "\"");
    let all = |name: &str, allowed: &[&str]| {
        text.split(name)
            .skip(1)
            .all(|value| allowed.iter().any(|start| value.starts_with(start)))
    };
    text.contains("<ruleset")
        && all("ref=", &["\"category/java/", "\"rulesets/java/"])
        && all("language=", &["\"java\""])
}

pub(super) fn linter_tool(root: &Path, options: &JavaLint) -> Option<&'static Tool> {
    let Ok(Choice::Official { prepared, .. }) = choose(root, options) else {
        return None;
    };
    super::kotlin::available().then(|| match options.engine {
        Engine::Checkstyle => &CHECKSTYLE,
        Engine::Pmd => pmd_tool(&prepared),
    })
}

fn pmd_tool(rules: &Prepared) -> &'static Tool {
    if is_java_only(&rules.config) && !PMD.is_installed() {
        &PMD_JAVA
    } else {
        &PMD
    }
}

fn run_pmd(
    root: &Path,
    sources: &[String],
    ruleset: &str,
    level: Level,
    tool: &Tool,
) -> Result<PmdReport> {
    let lib = tool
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
    ];
    args.extend(level.flag());
    args.push("--".to_owned());
    args.extend(sources.iter().map(|path| argument(path)));
    let output = run_java(
        "pmd",
        &args,
        None,
        root,
        crate::child::Limits::per_batch(sources.len()),
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let crash = crashed(&stderr);
    let mut report: PmdReport = match super::report("pmd", &output) {
        Ok(report) => report,
        Err(error) => {
            let died = output.status.code().is_none();
            let thrown = || uncaught(&stderr).filter(|_| !output.stdout.is_empty());
            let crash = crash
                .or_else(thrown)
                .or_else(|| died.then_some(ENDED_EARLY));
            return Err(crash.map_or(error, Into::into));
        }
    };
    if (sources.len() > 1 || report.processing_errors.is_empty())
        && let Some(crash) = crash.or_else(|| uncaught(&stderr))
    {
        return Err(crash.into());
    }
    let not_found: HashSet<String> = stderr
        .lines()
        .filter_map(|line| line.split_once("No such file "))
        .map(|(_, path)| path.replace('\\', "/"))
        .collect();
    let gone = sources
        .iter()
        .filter(|source| not_found.contains(&argument(source).replace('\\', "/")))
        .map(|source| PmdError {
            filename: source.clone(),
            message: "PMD did not find it".to_owned(),
        });
    report.processing_errors.extend(gone);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::{JavaFormat, Path, Style, format, one_ruleset, reads_java};

    #[test]
    fn a_comma_above_the_project_does_not_split_the_ruleset() {
        for (root, config, want) in [
            ("/p", "/p/rules", "/p/rules"),
            (
                "/p",
                "rulesets/java/quickstart.xml",
                "rulesets/java/quickstart.xml",
            ),
            ("/a, b", "/a, b/rules", "./rules"),
            ("/a, b", "/a, b/c,d.xml", "/a, b/c,d.xml"),
        ] {
            assert_eq!(one_ruleset(Path::new(root), config.to_owned()), want);
        }
    }

    #[test]
    fn only_a_ruleset_that_names_java_alone_uses_the_small_download() {
        let java = r#"<rule ref="category/java/errorprone.xml"/>"#;
        let own = r#"<rule name="Own" language="java" class="net.sourceforge.pmd.X"/>"#;
        for (rules, expected) in [
            (java.to_owned(), true),
            (format!("{java}\n{own}"), true),
            (java.replace('"', "'"), true),
            (java.replace('=', " =\n "), true),
            (
                format!("{java}<rule ref=\"category/ecmascript/x.xml\"/>"),
                false,
            ),
            (format!("{java}<rule ref = \"category/xml/x.xml\"/>"), false),
            (format!("{java}<rule ref=\"more/own.xml\"/>"), false),
            (own.replace("\"java\"", "\"javascript\""), false),
            (own.replace("\"java\"", "\"kotlin\""), false),
        ] {
            let text = format!("<?xml version=\"1.0\"?>\n<ruleset name=\"a\">{rules}</ruleset>");
            assert_eq!(reads_java(&text), expected, "{text}");
        }
        assert!(!reads_java("not a ruleset"));
    }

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
