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

use super::build_options;
use super::checkstyle_compat::{self, LeftOut};
use super::checkstyle_config::{self, Prepared};
use super::checkstyle_report::{self, Reported};
use super::jvm::Compiler;
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::pmd_level::{Level, Problem};
use super::tool_key::Key;
use super::{Crashed, FileFailure, Found, Ran, Split};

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

#[derive(Debug, Clone, Copy, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Retired {
    Native,
    Jvm,
}

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct JavaFormat {
    #[schemars(extend("deprecated" = true))]
    runtime: Option<Retired>,
    style: Option<Style>,
    sort_imports: Option<bool>,
    remove_unused_imports: Option<bool>,
    reflow_long_strings: Option<bool>,
    format_javadoc: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Imports {
    Style,
    Google,
    Own,
    Kept,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one google-java-format switch"
)]
pub(super) struct Steps {
    pub(super) style: Style,
    pub(super) imports: Imports,
    pub(super) remove_unused_imports: bool,
    pub(super) reflow_long_strings: bool,
    pub(super) format_javadoc: bool,
    pub(super) cleanup: bool,
    pub(super) line_length: Option<u32>,
    pub(super) fences: Vec<super::spotless::Fence>,
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            style: Style::default(),
            imports: Imports::Style,
            remove_unused_imports: true,
            reflow_long_strings: true,
            format_javadoc: true,
            cleanup: true,
            line_length: None,
            fences: Vec::new(),
        }
    }
}

impl JavaFormat {
    fn over(&self, build: Steps) -> Steps {
        Steps {
            style: self.style.unwrap_or(build.style),
            imports: match (self.sort_imports, build.imports) {
                (Some(false), _) => Imports::Own,
                (Some(true), Imports::Own | Imports::Kept) => Imports::Style,
                (_, imports) => imports,
            },
            remove_unused_imports: self
                .remove_unused_imports
                .unwrap_or(build.remove_unused_imports),
            reflow_long_strings: self
                .reflow_long_strings
                .unwrap_or(build.reflow_long_strings),
            format_javadoc: self.format_javadoc.unwrap_or(build.format_javadoc),
            cleanup: build.cleanup,
            line_length: build.line_length,
            fences: build.fences,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct JavaLint {
    #[serde(default)]
    pub(super) engine: Engine,
    pub(super) config: Option<String>,
}
use crate::diagnostic::Severity;
use crate::skipped::Skipped;
use crate::text::Text;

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

const NO_JAVA: &str = "Java is not installed; install a JDK or set JAVA_HOME or RASP_JAVA";

fn run_java(
    tool: &str,
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    compiler: Compiler,
    limits: crate::child::Limits,
) -> Result<Output> {
    let java = super::jvm::java().context(NO_JAVA)?;
    let mut command = super::jvm::jvm(java, compiler);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, tool, java))
}

pub(crate) fn is_java(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "java")
}

impl From<Style> for rasp_java::Style {
    fn from(style: Style) -> Self {
        match style {
            Style::Google => Self::Google,
            Style::Aosp => Self::Aosp,
        }
    }
}

impl Steps {
    fn options(&self) -> rasp_java::Options {
        rasp_java::Options {
            style: self.style.into(),
            sort_imports: !matches!(self.imports, Imports::Own | Imports::Kept),
            import_order: (self.imports == Imports::Google).then_some(rasp_java::Style::Google),
            remove_unused_imports: self.remove_unused_imports,
            reflow_long_strings: self.reflow_long_strings,
            format_javadoc: self.format_javadoc,
            clean_up: self.cleanup,
            max_width: self.line_length.map_or(rasp_java::MAX_WIDTH, |length| {
                i32::try_from(length)
                    .map_or(rasp_java::WIDEST, |length| length.min(rasp_java::WIDEST))
            }),
            ..rasp_java::Options::default()
        }
    }
}

pub(crate) fn format_identity(
    key: &mut Key,
    files: &[PathBuf],
    options: &JavaFormat,
) -> Option<()> {
    key.part(Some(super::project_formatter::identity(files, |path| {
        let setup = super::project_formatter::java_setup(path);
        format!("{:?} {setup:?}", steps(path, options))
    })))
}

fn steps(path: &Path, options: &JavaFormat) -> Result<Steps> {
    if options.runtime.is_some() {
        super::infra::note(NO_RUNTIME.to_owned());
    }
    let build = super::project_formatter::java_steps(
        path,
        options.style.is_some(),
        options.sort_imports.is_some(),
    )?;
    Ok(options.over(build))
}

pub(crate) fn format(path: &Path, text: &str, options: &JavaFormat) -> Result<String> {
    let steps = steps(path, options)?;
    let options = steps.options();
    let formatted = crate::fmt::on_large_stacks(|| rasp_java::format(text, &options))?;
    let formatted = formatted.map_err(|error| place(path, text, &error))?;
    super::spotless::keep_fenced(&steps.fences, text, formatted)
}

fn place(path: &Path, text: &str, error: &rasp_java::token::SyntaxError) -> anyhow::Error {
    let (line, column) = line_and_column(text, error);
    anyhow!("{}:{line}:{column}: {}", path.display(), error.message)
}

fn line_and_column(text: &str, error: &rasp_java::token::SyntaxError) -> (usize, usize) {
    let before = text.get(..error.offset as usize).unwrap_or(text);
    let line = before.rsplit('\n').next().unwrap_or_default();
    (before.matches('\n').count() + 1, line.chars().count() + 1)
}

#[derive(Deserialize)]
struct PmdReport {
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

const PMD_CONFIG: &str = "pmd/config";

const RULE_WITHOUT_EFFECT: &str = "LoosePackageCoupling";

struct PmdRules<'a> {
    sets: &'a str,
    lowest: Option<u8>,
    tool: &'a Tool,
}

pub(super) struct Chosen {
    pub(super) prepared: Prepared,
    pub(super) lowest: Option<u8>,
}

pub(super) struct Group {
    pub(super) build: build_options::Options,
    pub(super) files: Vec<PathBuf>,
    pub(super) chosen: Chosen,
    choice: Choice,
}

impl Group {
    fn new(
        root: &Path,
        options: &JavaLint,
        build: build_options::Options,
        files: Vec<PathBuf>,
    ) -> Result<Self> {
        let chosen = chosen(root, options, &build)?;
        let choice = choose(root, options.engine, &chosen.prepared);
        Ok(Self {
            build,
            files,
            chosen,
            choice,
        })
    }

    pub(super) const fn is_official(&self) -> bool {
        matches!(self.choice, Choice::Official { .. })
    }

    pub(super) fn tool(&self, root: &Path, engine: Engine) -> Option<&'static Tool> {
        self.is_official().then(|| match engine {
            Engine::Checkstyle => &CHECKSTYLE,
            Engine::Pmd => pmd_tool(root, &self.chosen.prepared),
        })
    }

    pub(super) fn note(&self, root: &Path, engine: Engine) {
        if let Choice::Official { reason } = &self.choice {
            note(root, engine, &self.chosen.prepared, reason);
        }
    }
}

fn note(root: &Path, engine: Engine, rules: &Prepared, reason: &str) {
    let name = if rules.config == GOOGLE {
        google_suppressions(root).unwrap_or(GOOGLE).to_owned()
    } else {
        named(root, &rules.source)
    };
    super::java_rules::note(engine, &name, reason);
}

pub(super) fn plan(root: &Path, files: &[PathBuf], options: &JavaLint) -> Result<Vec<Group>> {
    if options.config.is_some() {
        let build = build_options::Options::default();
        return Ok(vec![Group::new(root, options, build, files.to_vec())?]);
    }
    modules(root, files, options)
        .into_iter()
        .map(|(build, files)| {
            Group::new(root, options, build, files.into_iter().cloned().collect())
        })
        .collect()
}

impl Chosen {
    fn pmd(&self, root: &Path) -> PmdRules<'_> {
        PmdRules {
            sets: &self.prepared.config,
            lowest: self.lowest,
            tool: pmd_tool(root, &self.prepared),
        }
    }
}

fn chosen(root: &Path, options: &JavaLint, build: &build_options::Options) -> Result<Chosen> {
    let declared = (options.engine == Engine::Pmd && options.config.is_none())
        .then(|| super::pmd_config::declared(root))
        .flatten();
    let lowest = declared
        .as_ref()
        .and_then(|declared| declared.lowest_priority);
    let prepared = match declared {
        Some(declared) if !declared.rule_sets.is_empty() => Prepared::plain(declared.rule_sets),
        _ => {
            let mut rules = prepared(root, options)?;
            if options.engine == Engine::Pmd {
                rules.config = one_ruleset(root, rules.config);
            }
            rules
        }
    };
    Ok(Chosen {
        prepared: prepared.with(build),
        lowest,
    })
}

fn prepared(root: &Path, options: &JavaLint) -> Result<Prepared> {
    let engine = options.engine;
    let (candidates, fallback): (&[&str], &str) = match engine {
        Engine::Checkstyle => (
            &["checkstyle.xml", "config/checkstyle/checkstyle.xml"],
            GOOGLE,
        ),
        Engine::Pmd => (super::pmd_config::CONFIGS, QUICKSTART),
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
        .find(|path| rasp_write::is_there(path))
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
pub(super) const QUICKSTART: &str = "rulesets/java/quickstart.xml";

fn google_suppressions(root: &Path) -> Option<&'static str> {
    GOOGLE_SUPPRESSIONS
        .into_iter()
        .find(|name| rasp_write::is_file(&root.join(name)))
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
    BuiltIn { rules: Rules, left_out: Vec<Found> },
    Official { reason: String },
}

fn sets_for(prepared: &Prepared, prefix: &str) -> Option<String> {
    prepared.properties.iter().find_map(|property| {
        let (name, _) = property.strip_prefix("-D")?.split_once('=')?;
        name.starts_with(prefix)
            .then(|| format!("rasp does not read `{name}`, which the build sets"))
    })
}

fn pmd_rules(
    root: &Path,
    prepared: &Prepared,
) -> Result<(pmd::project::Config, Vec<Found>), String> {
    let sets = prepared.source.to_string_lossy();
    let ruleset = if let Some(ruleset) = pmd::project::Ruleset::of_categories(&sets) {
        Some(ruleset)
    } else if sets.contains(',') && !rasp_write::is_file(&prepared.source) {
        return Err("rasp reads one rule set of a project at a time".to_owned());
    } else {
        rasp_write::read_to_string(&prepared.source)
            .ok()
            .and_then(|text| pmd::project::Ruleset::parse(&text))
    };
    let lacks = |missing: Vec<String>| super::java_rules::lacks(&missing);
    let ruleset = ruleset.ok_or_else(|| lacks(Vec::new()))?;
    let rules = pmd::project::Config::new(&ruleset).map_err(lacks)?;
    let unusable = rules.unusable().iter();
    let unusable = unusable.map(|(rule, message)| PmdConfigError {
        rule: (*rule).to_owned(),
        message: (*message).to_owned(),
    });
    let left_out = unusable_rules(root, &sets, unusable.collect());
    Ok((rules, left_out))
}

fn choose(root: &Path, engine: Engine, prepared: &Prepared) -> Choice {
    let lacks = |missing: Vec<String>| super::java_rules::lacks(&missing);
    let rules = match (engine, prepared.config.as_str()) {
        (Engine::Checkstyle, GOOGLE) => {
            let read = |name: &str| rasp_write::read_to_string(&root.join(name));
            let [plain, xpath] = GOOGLE_SUPPRESSIONS;
            sets_for(prepared, "org.checkstyle.google.")
                .map_or(Ok(()), Err)
                .and_then(|()| {
                    google_suppressions(root)
                        .map(|_| checkstyle::project::Suppressions::new(plain, xpath, &read))
                        .transpose()
                        .map(|hidden| (Rules::Google(hidden), Vec::new()))
                        .map_err(lacks)
                })
        }
        (Engine::Pmd, QUICKSTART) => Ok((Rules::Quickstart, Vec::new())),
        (Engine::Checkstyle, config) => sets_for(prepared, "org.checkstyle.sun.")
            .filter(|_| config == SUN)
            .map_or(Ok(()), Err)
            .and_then(|()| {
                checkstyle_rules(root, prepared)
                    .map(|(rules, notes)| (Rules::Checkstyle(rules), notes))
                    .map_err(lacks)
            }),
        (Engine::Pmd, _) => {
            pmd_rules(root, prepared).map(|(rules, notes)| (Rules::Pmd(rules), notes))
        }
    };
    match rules {
        Ok((rules, left_out)) => Choice::BuiltIn { rules, left_out },
        Err(reason) => Choice::Official { reason },
    }
}

fn with_verbatim_separators(name: &str) -> Cow<'_, str> {
    if name.starts_with(r"\\?\") {
        Cow::Owned(name.replace('/', r"\"))
    } else {
        Cow::Borrowed(name)
    }
}

fn checkstyle_rules(
    root: &Path,
    prepared: &Prepared,
) -> Result<(checkstyle::project::Config, Vec<Found>), Vec<String>> {
    let folder = dunce::simplified(prepared.source.parent().unwrap_or(root));
    let bytes = rasp_write::read(Path::new(&prepared.config)).unwrap_or_default();
    let text = checkstyle_compat::without_language(&checkstyle_compat::decoded(&bytes));
    let value = |name: &str| {
        let mut properties = prepared.properties.iter().rev();
        let set = properties.find_map(|property| {
            let (known, value) = property.strip_prefix("-D")?.split_once('=')?;
            (known == name).then(|| value.to_owned())
        });
        set.or_else(|| (name == "config_loc").then(|| folder.to_string_lossy().into_owned()))
    };
    let place = |name: &str| {
        let name = with_verbatim_separators(name);
        let places = checkstyle_config::places(root, folder, &name);
        places.into_iter().find(|place| rasp_write::is_file(place))
    };
    let read = |name: &str| {
        let place = place(name).ok_or(std::io::ErrorKind::NotFound)?;
        rasp_write::read_to_string(&place)
    };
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

fn is_built_in(root: &Path, options: &JavaLint) -> Result<bool> {
    let build = build_of(root, options);
    let chosen = chosen(root, options, &build)?;
    let choice = choose(root, options.engine, &chosen.prepared);
    Ok(matches!(choice, Choice::BuiltIn { .. }))
}

fn build_of(root: &Path, options: &JavaLint) -> build_options::Options {
    if options.config.is_some() {
        build_options::Options::default()
    } else {
        build_options::declared(root, options.engine)
            .as_ref()
            .clone()
    }
}

pub(crate) fn needs_java(root: &Path, options: &JavaLint) -> bool {
    !is_built_in(root, options).unwrap_or(false)
}

pub(super) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &JavaLint,
    known: Option<&[Group]>,
) -> Result<Linted> {
    let found;
    let groups = if let Some(groups) = known {
        groups
    } else {
        found = plan(root, files, options)?;
        &found
    };
    let wanted: HashSet<&PathBuf> = files.iter().collect();
    let mut linted = Linted::default();
    for group in groups {
        let files: Vec<&PathBuf> = group
            .files
            .iter()
            .filter(|file| wanted.contains(file))
            .collect();
        if !files.is_empty() {
            linted.append(lint_alike(root, &files, options.engine, group)?);
        }
    }
    let mut seen = HashSet::new();
    linted.found.retain(|found| {
        !matches!(found.rule.as_str(), PMD_CONFIG | "checkstyle/config")
            || seen.insert((found.path.clone(), found.line, found.message.clone()))
    });
    Ok(linted)
}

pub(super) const LEFT_OUT: &str = "left out by the settings of the build";

fn modules<'a>(
    root: &Path,
    files: &'a [PathBuf],
    options: &JavaLint,
) -> Vec<(build_options::Options, Vec<&'a PathBuf>)> {
    let build = build_options::declared(root, options.engine);
    let mut groups: Vec<(build_options::Options, Vec<&PathBuf>)> = Vec::new();
    for (set, files) in build_options::by_module(root, files, options.engine) {
        let own = build.below(set.as_ref());
        match groups.iter_mut().find(|(known, _)| *known == own) {
            Some((_, known)) => known.extend(files),
            None => groups.push((own, files)),
        }
    }
    groups
}

pub(super) fn left_out(root: &Path, files: &[PathBuf], options: &JavaLint) -> HashSet<PathBuf> {
    if options.config.is_some() {
        return HashSet::new();
    }
    let groups = modules(root, files, options).into_iter();
    groups
        .flat_map(|(build, files)| {
            let files = files.into_iter();
            files.filter(move |file| build.leaves_out(root, file))
        })
        .cloned()
        .collect()
}

fn lint_alike(root: &Path, files: &[&PathBuf], engine: Engine, group: &Group) -> Result<Linted> {
    let build = &group.build;
    let (left_out, files): (Vec<&PathBuf>, Vec<&PathBuf>) = files
        .iter()
        .copied()
        .partition(|file| build.leaves_out(root, file));
    let tool = match engine {
        Engine::Checkstyle => CHECKSTYLE.name,
        Engine::Pmd => PMD.name,
    };
    let (closed, open) = without_closed(root, &files, tool);
    let mut linted = if open.is_empty() {
        Linted::default()
    } else {
        lint_open(root, &open, engine, group)?
    };
    linted.failed.extend(closed);
    linted.skipped.extend(left_out.into_iter().map(|file| {
        let path = crate::engine::relative(root, file);
        Skipped::by_design(&path, LEFT_OUT)
    }));
    linted.found = build.without_ignored(linted.found);
    Ok(linted)
}

fn lint_open(root: &Path, open: &[&PathBuf], engine: Engine, group: &Group) -> Result<Linted> {
    let chosen = &group.chosen;
    let reason = match &group.choice {
        Choice::BuiltIn { rules, left_out } => {
            let mut linted = built_in(root, open, rules, chosen)?;
            linted.found.extend(left_out.iter().cloned());
            retry(root, open, engine, chosen, rules, &mut linted)?;
            return Ok(linted);
        }
        Choice::Official { reason } => reason,
    };
    if super::jvm::java().is_none() {
        return Ok(Linted {
            failed: open
                .iter()
                .map(|file| FileFailure {
                    tool: ENGINE,
                    path: crate::engine::relative(root, file),
                    reason: format!("{NO_JAVA}; {reason}"),
                })
                .collect(),
            ..Linted::default()
        });
    }
    official(root, open, engine, chosen, reason)
}

fn official(
    root: &Path,
    open: &[&PathBuf],
    engine: Engine,
    chosen: &Chosen,
    reason: &str,
) -> Result<Linted> {
    note(root, engine, &chosen.prepared, reason);
    let chunks = batches(root, open);
    match engine {
        Engine::Checkstyle => checkstyle_all(root, &chunks, &chosen.prepared),
        Engine::Pmd => {
            let rules = chosen.pmd(root);
            run_chunks(
                PMD.name,
                &chunks,
                |sources| pmd(root, sources, &rules),
                |sources| run_pmd(root, sources, &rules, Level::Newest).is_ok(),
            )
        }
    }
}

fn named(root: &Path, source: &Path) -> String {
    if rasp_write::is_file(source) {
        return crate::engine::relative(root, source);
    }
    let sets = source.to_string_lossy();
    let sets = sets
        .split(',')
        .map(|set| crate::engine::relative(root, Path::new(set)));
    sets.collect::<Vec<_>>().join(", ")
}

fn retry(
    root: &Path,
    open: &[&PathBuf],
    engine: Engine,
    chosen: &Chosen,
    rules: &Rules,
    linted: &mut Linted,
) -> Result<()> {
    if linted.failed.is_empty() {
        return Ok(());
    }
    let refused = undecided(root, rules, linted)?
        .map(|reason| (open.to_vec(), reason))
        .or_else(|| older_java(root, open, engine, linted));
    let Some((mut refused, reason)) = refused.filter(|_| super::jvm::java().is_some()) else {
        return Ok(());
    };
    if checks_folders(&chosen.prepared) {
        refused = open.to_vec();
    }
    match official(root, &refused, engine, chosen, &reason) {
        Ok(run) => replace(root, linted, &refused, run),
        Err(error) => {
            let tool = match engine {
                Engine::Checkstyle => CHECKSTYLE.name,
                Engine::Pmd => PMD.name,
            };
            super::java_rules::warn(format!(
                "the official {tool} could not run; {reason}: {error}"
            ));
        }
    }
    Ok(())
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
        || rasp_write::read(Path::new(&rules.config))
            .is_ok_and(|bytes| checkstyle_compat::decoded(&bytes).contains("JavadocPackage"))
}

fn older_java<'a>(
    root: &Path,
    files: &[&'a PathBuf],
    engine: Engine,
    linted: &Linted,
) -> Option<(Vec<&'a PathBuf>, String)> {
    let names = match engine {
        Engine::Checkstyle => &NEWER_NAMES,
        Engine::Pmd => &NEWER_KEYWORDS,
    };
    let is_older = |failure: &&FileFailure| {
        let bytes = rasp_write::read(&root.join(&failure.path)).unwrap_or_default();
        UNREAD.iter().any(|reason| failure.reason.contains(reason))
            || names.is_match(&String::from_utf8_lossy(&bytes))
    };
    let refused: Vec<&FileFailure> = linted.failed.iter().filter(is_older).collect();
    let FileFailure { path, reason, .. } = refused.first()?;
    let reason = format!("rasp cannot read {path} as the newest Java, {reason}");
    let paths: HashSet<&str> = refused.iter().map(|one| one.path.as_str()).collect();
    let files = files.iter().copied();
    let is_refused = |file: &&PathBuf| paths.contains(crate::engine::relative(root, file).as_str());
    Some((files.filter(is_refused).collect(), reason))
}

fn replace(root: &Path, linted: &mut Linted, files: &[&PathBuf], mut run: Linted) {
    let paths: HashSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    linted
        .found
        .retain(|found| !paths.contains(found.path.as_str()));
    linted
        .failed
        .retain(|failure| !paths.contains(&failure.path));
    run.found
        .retain(|found| paths.contains(found.path.as_str()));
    linted.append(run);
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

fn without_closed<'a>(
    root: &Path,
    files: &[&'a PathBuf],
    tool: &'static str,
) -> (Vec<FileFailure>, Vec<&'a PathBuf>) {
    files.par_iter().partition_map(|&file| {
        let path = crate::engine::relative(root, file);
        let reason = if file.to_str().is_none() {
            "its path is not valid UTF-8".to_owned()
        } else {
            match rasp_write::once_let_go(file, || std::fs::File::open(root.join(&path))) {
                Ok(_) => return Either::Right(file),
                Err(error) => format!("the file cannot be opened: {error}"),
            }
        };
        Either::Left(FileFailure { tool, path, reason })
    })
}

const NO_RUNTIME: &str = "`runtime` in `[fmt.java]` no longer does anything, because rasp formats Java itself; remove it";
const LARGE_FILE: usize = 128 * 1024;

fn is_large(path: &Path) -> bool {
    rasp_write::metadata(path)
        .is_ok_and(|file| usize::try_from(file.len()).is_ok_and(|len| len > LARGE_FILE))
}

fn compiler(root: &Path, sources: &[String]) -> Compiler {
    if sources.iter().any(|path| is_large(&root.join(path))) {
        Compiler::Full
    } else {
        Compiler::Quick
    }
}

fn batches(root: &Path, files: &[&PathBuf]) -> Vec<Vec<String>> {
    let (large, small): (Vec<&PathBuf>, Vec<&PathBuf>) =
        files.iter().copied().partition(|path| is_large(path));
    let name = |path: &PathBuf| crate::engine::relative(root, path);
    let small = small.into_iter().map(name).collect();
    large
        .into_iter()
        .map(|path| vec![name(path)])
        .chain(super::batches::within_args(small, 256))
        .collect()
}

fn undecided(root: &Path, rules: &Rules, linted: &Linted) -> Result<Option<String>> {
    if matches!(rules, Rules::Google(None) | Rules::Quickstart) {
        return Ok(None);
    }
    crate::fmt::on_large_stacks(|| {
        let is_java = |failure: &&FileFailure| {
            rasp_write::read(&root.join(&failure.path))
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
    ends: impl Fn(&[String]) -> bool + Sync,
) -> Result<Linted> {
    let probe = std::sync::OnceLock::new();
    let works = || *probe.get_or_init(|| can_run(&ends));
    let runs = super::run_bounded(chunks.iter().collect(), super::cores(), |sources| {
        Split::new(tool, |sources: &[String]| {
            run(sources).map_err(|error| {
                if !super::ends_one_file(&error) || works() {
                    error
                } else if error.is::<Crashed>() {
                    anyhow!("{tool} failed: {error}")
                } else {
                    anyhow!("{error:#}")
                }
            })
        })
        .one_at_a_time_after_a_timeout()
        .lint(sources)
    });
    super::gather(
        tool,
        chunks
            .iter()
            .zip(runs)
            .map(|(chunk, run)| Ran::new(chunk.clone(), super::unpanicked(tool, run))),
    )
}

fn can_run(run: &impl Fn(&[String]) -> bool) -> bool {
    let probe = || -> Result<bool> {
        let dir = crate::crash::folder()?;
        let path = dir.path().join("Probe.java");
        std::fs::write(&path, "class Probe {}\n")?;
        Ok(run(&[path.to_string_lossy().into_owned()]))
    };
    probe().unwrap_or(false)
}

fn ran_into(error: &str) -> Crashed {
    Crashed(format!("java ran into {error}"))
}

fn ended_early() -> Crashed {
    ran_into("a signal that ended it early")
}

const FATAL: [(&str, &str); 2] = [
    (
        "A fatal error has been detected by the Java Runtime Environment",
        "a fatal error in the Java Runtime Environment",
    ),
    (
        "There is insufficient memory for the Java Runtime Environment",
        "insufficient memory for the Java Runtime Environment",
    ),
];

fn died(output: &Output) -> Option<Crashed> {
    let told = [&output.stderr, &output.stdout].map(|told| String::from_utf8_lossy(told));
    let fatal = told
        .iter()
        .flat_map(|told| told.lines())
        .filter(|line| line.starts_with('#'))
        .find_map(|line| FATAL.iter().find(|(said, _)| line.contains(said)))
        .map(|(_, reason)| ran_into(reason));
    fatal.or_else(|| output.status.code().is_none().then(ended_early))
}

fn crashed(stderr: &str) -> Option<Crashed> {
    ["java.lang.StackOverflowError", "java.lang.OutOfMemoryError"]
        .into_iter()
        .find(|error| stderr.contains(error))
        .map(ran_into)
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
    Some(ran_into(error.trim_end()))
}

fn checkstyle_all(root: &Path, chunks: &[Vec<String>], rules: &Prepared) -> Result<Linted> {
    let config = PathBuf::from(&rules.config);
    let probed = std::sync::OnceLock::new();
    let failed = match run_chunks(
        CHECKSTYLE.name,
        chunks,
        |sources| checkstyle(root, sources, rules),
        |sources| {
            run_checkstyle(root, sources, &config, rules).is_ok_and(|output| {
                drop(probed.set(unloaded(&output)));
                audited(root, sources, rules, output).is_ok()
            })
        },
    ) {
        Ok(linted) => return Ok(linted),
        Err(error) => error,
    };
    let config = PathBuf::from(&rules.config);
    if !rasp_write::is_there(&config) {
        return Err(failed);
    }
    let folder = rules.source.parent().unwrap_or(root);
    let mut probed = probed.into_inner();
    let adapted = checkstyle_compat::adapt(&config, folder, |config| {
        probed
            .take()
            .map_or_else(|| load_error(root, config, rules), Ok)
    })?;
    let Some(adapted) = adapted else {
        return Err(failed);
    };
    let usable = rules.with_config(adapted.config.to_string_lossy().into_owned());
    let path = crate::engine::relative(root, &rules.source);
    let mut linted = run_chunks(
        CHECKSTYLE.name,
        chunks,
        |sources| checkstyle(root, sources, &usable),
        |sources| checkstyle(root, sources, &usable).is_ok(),
    )?;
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
        rule: "checkstyle/config".into(),
        severity: Severity::Warn,
        path: path.into(),
        line: left_out.line,
        column: 1,
        end_line: left_out.line,
        end_column: 1,
        message: Text::from(&left_out.message),
        has_fix: false,
        fixes: Vec::new(),
    }
}

fn load_error(root: &Path, config: &Path, rules: &Prepared) -> Result<Option<String>> {
    let dir = crate::crash::folder()?;
    let probe = dir.path().join("Probe.java");
    std::fs::write(&probe, "class Probe {}\n")?;
    let output = run_checkstyle(root, &[probe.to_string_lossy().into_owned()], config, rules)?;
    Ok(unloaded(&output))
}

fn unloaded(output: &Output) -> Option<String> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    (!checkstyle_report::read(&stdout).finished).then(|| format!("{stdout}\n{stderr}"))
}

const ENGINE: &str = super::Linter::Java.tool();

fn built_in(root: &Path, files: &[&PathBuf], rules: &Rules, chosen: &Chosen) -> Result<Linted> {
    let paths: Vec<String> = files.iter().map(|file| slashed(file)).collect();
    let firsts = match rules {
        Rules::Checkstyle(config) => config.firsts(paths.iter().map(String::as_str)),
        _ => vec![false; files.len()],
    };
    let tool = match rules {
        Rules::Google(_) | Rules::Checkstyle(_) => CHECKSTYLE.name,
        Rules::Quickstart | Rules::Pmd(_) => PMD.name,
    };
    let runs: Vec<Linted> = crate::fmt::on_large_stacks(|| {
        (files.par_iter(), firsts)
            .into_par_iter()
            .map(|(file, is_first)| {
                let path = crate::engine::relative(root, file);
                let mut linted = Linted::default();
                if let Some(left_out) = FileFailure::left_out(ENGINE, file, &path) {
                    linted.failed.push(left_out);
                    return linted;
                }
                let _working = rasp_crash::working(ENGINE, file);
                match check(root, file, rules, chosen, is_first) {
                    Ok(found) => linted.found = found,
                    Err(problem) if tool == PMD.name => {
                        leave_unfinished(&mut linted, path, &problem);
                    }
                    Err(problem) => linted.failed.push(FileFailure {
                        tool,
                        path,
                        reason: problem.to_string(),
                    }),
                }
                linted
            })
            .collect()
    })?;
    Ok(runs.into_iter().collect())
}

fn slashed(file: &Path) -> String {
    dunce::simplified(file).to_string_lossy().replace('\\', "/")
}

const fn checkstyle_severity(level: Reported, fails_on: Option<build_options::Level>) -> Severity {
    match (level, fails_on) {
        (Reported::Error, _)
        | (Reported::Warning, Some(_))
        | (Reported::Info, Some(build_options::Level::Info)) => Severity::Error,
        (Reported::Warning | Reported::Info, _) => Severity::Warn,
    }
}

fn check(
    root: &Path,
    file: &Path,
    rules: &Rules,
    chosen: &Chosen,
    is_first: bool,
) -> Result<Vec<Found>, Problem> {
    let fails_on = chosen.prepared.fails_on;
    let is_asked_for = |violation: &pmd::Violation| {
        chosen
            .lowest
            .is_none_or(|lowest| violation.priority <= lowest)
    };
    let bytes = rasp_write::read(file)
        .map_err(|error| Problem::stopped(format!("cannot read {}: {error}", file.display())))?;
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
                        let severity = checkstyle_severity(Reported::Warning, fails_on);
                        line_finding(&path, finding.rule, severity, place, finding.message)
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
                    let level = match finding.severity {
                        checkstyle::project::Severity::Error => Reported::Error,
                        checkstyle::project::Severity::Warning => Reported::Warning,
                        checkstyle::project::Severity::Info => Reported::Info,
                    };
                    let severity = checkstyle_severity(level, fails_on);
                    let place = (finding.line, finding.column);
                    line_finding(&path, &finding.rule, severity, place, finding.message)
                })
                .collect()
        }),
        Rules::Quickstart => pmd::check(&full, &text)
            .map(|violations| pmd_findings(&path, violations.into_iter().filter(is_asked_for))),
        Rules::Pmd(config) => config
            .check(&full, &text)
            .map(|violations| pmd_findings(&path, violations.into_iter().filter(is_asked_for))),
    };
    found.map_err(|error| Problem {
        place: Some(line_and_column(&text, &error)),
        reason: error.message,
    })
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
        rule: format!("checkstyle/{rule}").into(),
        severity,
        path: path.into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: message.into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

fn pmd_findings(path: &str, violations: impl Iterator<Item = pmd::Violation>) -> Vec<Found> {
    violations
        .map(|violation| Found {
            rule: format!("pmd/{}", violation.rule).into(),
            severity: pmd_severity(violation.priority),
            path: path.into(),
            line: violation.start.0 as usize,
            column: violation.start.1 as usize,
            end_line: violation.end.0 as usize,
            end_column: violation.end.1 as usize,
            message: violation.message.into(),
            has_fix: false,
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
        super::add_to(&mut linted.found, part.found);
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
                return sources
                    .iter()
                    .position(|source| super::argument(source) == path);
            }
            sources
                .iter()
                .enumerate()
                .filter(|(_, source)| line.ends_with(&format!(" {}", super::argument(source))))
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
    let is_set = args
        .iter()
        .any(|arg| arg.starts_with(checkstyle_config::SETS_CONFIG_LOC));
    if let Some(folder) = rules
        .source
        .parent()
        .filter(|_| !is_set && rasp_write::is_file(&rules.source))
    {
        args.push(format!(
            "-Dconfig_loc={}",
            dunce::simplified(folder).display()
        ));
    }
    args.extend([
        "-jar".to_owned(),
        CHECKSTYLE.binary()?.to_string_lossy().into_owned(),
        "-f".to_owned(),
        "xml".to_owned(),
        "-c".to_owned(),
        dunce::simplified(config).to_string_lossy().into_owned(),
    ]);
    args.extend(sources.iter().map(|path| super::argument(path)));
    run_java(
        "checkstyle",
        &args,
        None,
        root,
        compiler(root, sources),
        crate::child::Limits::per_batch(sources.len()),
    )
}

fn checkstyle_until_stopped(
    root: &Path,
    sources: &[String],
    rules: &Prepared,
) -> Result<(Linted, Option<Unparsable>)> {
    let output = run_checkstyle(root, sources, Path::new(&rules.config), rules)?;
    audited(root, sources, rules, output)
}

fn audited(
    root: &Path,
    sources: &[String],
    rules: &Prepared,
    mut output: Output,
) -> Result<(Linted, Option<Unparsable>)> {
    let report = checkstyle_report::read(&String::from_utf8_lossy(&output.stdout));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stopped = stopped_on(&stderr, sources);
    if stopped.is_none() {
        let ended = || {
            if report.finished {
                None
            } else {
                uncaught(&stderr).or_else(|| died(&output))
            }
        };
        if let Some(crash) = crashed(&stderr).or_else(ended) {
            return Err(crash.into());
        }
        if !report.finished || stderr.contains("CheckstyleException") {
            bail!("checkstyle failed: {}", super::reason(&output));
        }
        let ended_main = stderr
            .lines()
            .any(|line| line.starts_with("Exception in thread \"main\" "));
        if let Some(crash) = uncaught(&stderr).filter(|_| ended_main) {
            return Err(crash.into());
        }
    }
    output.stdout = Vec::new();
    let opened = stopped
        .as_ref()
        .and_then(|stopped| sources.get(..stopped.index))
        .unwrap_or(sources);
    let paths = project_paths(root, &report.files, rules);
    let mut linted = Linted {
        failed: never_opened(root, opened, &paths, rules)?,
        ..Linted::default()
    };
    linted.found.reserve_exact(report.violations.len());
    for violation in report.violations {
        let path = paths
            .get(violation.file.as_str())
            .map_or("", String::as_str);
        linted.found.push(Found {
            rule: format!("checkstyle/{}", violation.rule).into(),
            severity: checkstyle_severity(violation.level, rules.fails_on),
            path: path.into(),
            line: violation.line,
            column: violation.column,
            end_line: violation.line,
            end_column: violation.column,
            message: violation.message.clone(),
            has_fix: false,
            fixes: Vec::new(),
        });
        if violation.unfinished {
            linted.failed.push(FileFailure {
                tool: CHECKSTYLE.name,
                path: path.to_owned(),
                reason: violation.message.into(),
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
            let config = rasp_write::own_text(Path::new(&rules.config))?;
            let folder = dunce::simplified(rules.source.parent()?);
            checkstyle_compat::basedir(&config, folder, &rules.properties)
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
    let unseen = sources.iter().filter(|source| !seen.contains(source));
    let lost = out_of_reach(root, unseen.cloned().collect(), rules)?;
    Ok(lost
        .into_iter()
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

fn pmd(root: &Path, sources: &[String], rules: &PmdRules<'_>) -> Result<Linted> {
    let mut linted = Linted::default();
    let mut waiting = BTreeMap::new();
    match run_pmd(root, sources, rules, Level::Newest) {
        Ok(mut report) => {
            let unusable = std::mem::take(&mut report.configuration_errors);
            linted.found = unusable_rules(root, rules.sets, unusable);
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
        run_again(root, rules, level, files, &mut linted, &mut waiting);
    }
    Ok(linted)
}

fn unusable_rules(root: &Path, ruleset: &str, errors: Vec<PmdConfigError>) -> Vec<Found> {
    let own = std::iter::once(ruleset)
        .chain(ruleset.split(','))
        .map(|name| root.join(name))
        .find(|path| rasp_write::is_file(path));
    let builds = ["pom.xml", "build.gradle", "build.gradle.kts"];
    let place = own
        .clone()
        .or_else(|| {
            builds
                .iter()
                .map(|name| root.join(name))
                .find(|path| rasp_write::is_file(path))
        })
        .unwrap_or_else(|| root.join(ruleset));
    let path = crate::engine::relative(root, &place);
    errors
        .into_iter()
        .filter(|error| own.is_some() || error.rule != RULE_WITHOUT_EFFECT)
        .map(|error| Found {
            rule: PMD_CONFIG.into(),
            severity: Severity::Warn,
            path: Text::from(&path),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: format!("PMD cannot use the rule {}: {}", error.rule, error.message).into(),
            has_fix: false,
            fixes: Vec::new(),
        })
        .collect()
}

fn run_again(
    root: &Path,
    rules: &PmdRules<'_>,
    level: Level,
    mut files: Vec<(String, Problem)>,
    linted: &mut Linted,
    waiting: &mut Waiting,
) {
    let sources: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
    let error = match run_pmd(root, &sources, rules, level) {
        Ok(report) => return take(root, report, level, &files, linted, waiting),
        Err(error) => error,
    };
    if files.len() > 1 {
        let rest = files.split_off(files.len().div_ceil(2));
        run_again(root, rules, level, files, linted, waiting);
        return run_again(root, rules, level, rest, linted, waiting);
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
        let text = || rasp_write::own_file(&root.join(&path)).unwrap_or_default();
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
        rule: "pmd/processing-error".into(),
        severity: Severity::Error,
        path: path.into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: format!("PMD could not finish this file: {}", problem.reason).into(),
        has_fix: false,
        fixes: Vec::new(),
    });
}

fn violations(root: &Path, files: Vec<PmdFile>) -> Vec<Found> {
    files
        .into_iter()
        .flat_map(|file| {
            let path = crate::engine::relative(root, &root.join(&file.filename));
            file.violations.into_iter().map(move |violation| Found {
                rule: format!("pmd/{}", violation.rule).into(),
                severity: pmd_severity(violation.priority),
                path: Text::from(&path),
                line: violation.beginline,
                column: violation.begincolumn,
                end_line: violation.endline,
                end_column: violation.endcolumn,
                message: violation.description.into(),
                has_fix: false,
                fixes: Vec::new(),
            })
        })
        .collect()
}

fn is_java_only(root: &Path, rules: &str) -> bool {
    rules.split(',').all(|rules| {
        ["category/java/", "rulesets/java/"]
            .iter()
            .any(|own| rules.starts_with(own))
            || rasp_write::own_text(&root.join(rules)).is_some_and(|text| reads_java(&text))
    })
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
    let chosen = chosen(root, options, &build_of(root, options)).ok()?;
    if let Choice::BuiltIn { .. } = choose(root, options.engine, &chosen.prepared) {
        return None;
    }
    Some(match options.engine {
        Engine::Checkstyle => &CHECKSTYLE,
        Engine::Pmd => pmd_tool(root, &chosen.prepared),
    })
}

pub(super) fn pmd_tool(root: &Path, rules: &Prepared) -> &'static Tool {
    if is_java_only(root, &rules.config) && !PMD.is_installed() {
        &PMD_JAVA
    } else {
        &PMD
    }
}

fn run_pmd(
    root: &Path,
    sources: &[String],
    rules: &PmdRules<'_>,
    level: Level,
) -> Result<PmdReport> {
    let lib = super::java_inputs::library(&rules.tool.binary()?)
        .context("pmd has no install directory")?;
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
        rules.sets.to_owned(),
    ];
    args.extend(
        rules
            .lowest
            .map(|priority| format!("--minimum-priority={priority}")),
    );
    args.extend(level.flag());
    args.push("--".to_owned());
    args.extend(sources.iter().map(|path| super::argument(path)));
    let output = run_java(
        "pmd",
        &args,
        None,
        root,
        compiler(root, sources),
        crate::child::Limits::per_batch(sources.len()),
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let crash = crashed(&stderr);
    let mut report: PmdReport = match super::report("pmd", &output) {
        Ok(report) => report,
        Err(error) => {
            let thrown = || uncaught(&stderr).filter(|_| !output.stdout.is_empty());
            let crash = crash.or_else(thrown).or_else(|| died(&output));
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
        .filter(|source| not_found.contains(&super::argument(source).replace('\\', "/")))
        .map(|source| PmdError {
            filename: source.clone(),
            message: "PMD did not find it".to_owned(),
        });
    report.processing_errors.extend(gone);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::{
        Imports, JavaFormat, LARGE_FILE, Path, PathBuf, Steps, Style, compiler, format,
        one_ruleset, reads_java, with_verbatim_separators,
    };
    use crate::tools::jvm::Compiler;

    #[test]
    fn a_batch_fits_on_a_command_line() {
        let root = Path::new("project");
        let folder = root.join("a-long-name-of-a-folder/".repeat(12));
        let files: Vec<PathBuf> = (0..600)
            .map(|at| folder.join(format!("Class{at}.java")))
            .collect();
        let batches = super::batches(root, &files.iter().collect::<Vec<_>>());
        assert_eq!(batches.iter().flatten().count(), files.len());
        for batch in &batches {
            let bytes: usize = batch.iter().map(|name| name.len() + 1).sum();
            assert!(batch.len() <= 256, "{}", batch.len());
            assert!(!cfg!(windows) || bytes < 32_000, "{bytes}");
        }
    }

    #[test]
    fn a_verbatim_path_has_backslashes_only() {
        let named = with_verbatim_separators(r"\\?\C:\shop\rules/one/suppressions.xml");
        assert_eq!(named, r"\\?\C:\shop\rules\one\suppressions.xml");
        for plain in [r"C:\shop/suppressions.xml", "/shop/suppressions.xml"] {
            assert_eq!(with_verbatim_separators(plain), plain);
        }
    }

    #[test]
    fn only_a_run_with_a_large_file_gets_the_full_compiler() {
        let dir = tempfile::tempdir().unwrap();
        for (name, length) in [("Small.java", LARGE_FILE), ("Large.java", LARGE_FILE + 1)] {
            std::fs::write(dir.path().join(name), " ".repeat(length)).unwrap();
        }
        for (sources, full) in [
            (vec!["Small.java"], false),
            (vec!["Gone.java"], false),
            (vec!["Small.java", "Large.java"], true),
        ] {
            let sources: Vec<_> = sources.into_iter().map(str::to_owned).collect();
            assert_eq!(
                compiler(dir.path(), &sources) == Compiler::Full,
                full,
                "{sources:?}"
            );
        }
    }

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
            assert_eq!(options.over(Steps::default()).options(), all);
        }
        for runtime in ["native", "jvm"] {
            let old: JavaFormat = toml::from_str(&format!("runtime = \"{runtime}\"")).unwrap();
            assert_eq!(old.over(Steps::default()), Steps::default());
        }
        let set: JavaFormat = toml::from_str("style = \"aosp\"\nsort_imports = false\n").unwrap();
        let expected = rasp_java::Options {
            style: rasp_java::Style::Aosp,
            sort_imports: false,
            ..all
        };
        assert_eq!(set.style, Some(Style::Aosp));
        assert_eq!(set.over(Steps::default()).options(), expected);
    }

    #[test]
    fn the_steps_of_a_build_reach_the_formatter() {
        let steps = Steps {
            style: Style::Aosp,
            imports: Imports::Google,
            cleanup: false,
            line_length: Some(120),
            ..Steps::default()
        };
        let expected = rasp_java::Options {
            style: rasp_java::Style::Aosp,
            import_order: Some(rasp_java::Style::Google),
            clean_up: false,
            max_width: 120,
            ..rasp_java::Options::default()
        };
        assert_eq!(steps.options(), expected);
    }

    #[test]
    fn an_error_names_the_place() {
        let text = "class A {\n  String s = \"\u{e9}\" + ;\n}\n";
        let error = format(Path::new("a/A.java"), text, &JavaFormat::default()).unwrap_err();
        assert!(error.to_string().starts_with("a/A.java:2:20: "), "{error}");
    }
}
