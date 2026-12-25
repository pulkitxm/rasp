use std::borrow::Cow;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::{Context as _, Result, anyhow, bail};
use rasp_java::lint::{checkstyle, pmd};
use rayon::prelude::*;
use serde::Deserialize;

use super::build_options::{self, Level};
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

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct JavaFormat {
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
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one formatter switch"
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
                (Some(true), Imports::Own) => Imports::Style,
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

fn run_java(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let java = super::jvm::java()
        .context("Java linting needs Java; install a JDK or set JAVA_HOME or RASP_JAVA")?;
    let mut command = super::jvm::jvm(java);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
}

pub(crate) fn is_java(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "java")
}

const WIDEST: u32 = 999;

impl Steps {
    fn options(&self) -> rasp_java::Options {
        let defaults = rasp_java::Options::default();
        rasp_java::Options {
            style: match self.style {
                Style::Google => rasp_java::Style::Google,
                Style::Aosp => rasp_java::Style::Aosp,
            },
            sort_imports: self.imports != Imports::Own,
            import_style: (self.imports == Imports::Google).then_some(rasp_java::Style::Google),
            remove_unused_imports: self.remove_unused_imports,
            reflow_long_strings: self.reflow_long_strings,
            format_javadoc: self.format_javadoc,
            cleanup: self.cleanup,
            max_width: self
                .line_length
                .and_then(|length| i32::try_from(length.min(WIDEST)).ok())
                .unwrap_or(defaults.max_width),
            ..defaults
        }
    }
}

pub(crate) fn format_identity(
    key: &mut Key,
    files: &[PathBuf],
    options: &JavaFormat,
) -> Option<()> {
    key.part(Some(super::project_formatter::identity(files, |path| {
        let excludes = super::project_formatter::java_excludes(path);
        format!("{:?} {excludes:?}", steps(path, options))
    })))
}

fn steps(path: &Path, options: &JavaFormat) -> Option<Steps> {
    let build = super::project_formatter::java_steps(
        path,
        options.style.is_some(),
        options.sort_imports.is_some(),
    )?;
    Some(options.over(build))
}

pub(crate) fn format(path: &Path, text: &str, options: &JavaFormat) -> Result<String> {
    let Some(steps) = steps(path, options) else {
        return Ok(text.to_owned());
    };
    let options = steps.options();
    let formatted = crate::fmt::on_large_stacks(|| rasp_java::format(text, &options))?
        .map_err(|error| place(path, text, &error))?;
    super::spotless::keep_fenced(&steps.fences, text, formatted)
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
    #[serde(default)]
    rule: String,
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

fn prepared(root: &Path, options: &JavaLint, build: &build_options::Options) -> Result<Prepared> {
    if options.engine == Engine::Pmd
        && options.config.is_none()
        && let Some(declared) = super::pmd_config::declared(root)
        && !declared.rule_sets.is_empty()
    {
        return Ok(Prepared::plain(declared.rule_sets));
    }
    let prepared = configured(root, options)?;
    Ok(match options.engine {
        Engine::Checkstyle => prepared.with(build),
        Engine::Pmd => prepared,
    })
}

fn configured(root: &Path, options: &JavaLint) -> Result<Prepared> {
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
    BuiltIn { rules: Rules, left_out: Vec<Found> },
    Official { prepared: Prepared, reason: String },
}

fn choose(root: &Path, options: &JavaLint, build: &build_options::Options) -> Result<Choice> {
    let prepared = prepared(root, options, build)?;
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
        Err(missing) => Choice::Official {
            reason: if prepared.config.contains(',') && missing.is_empty() {
                "rasp reads one rules file at a time".to_owned()
            } else if prepared.config.starts_with("category/java/") {
                "rasp reads the rules of a category from a rules file only".to_owned()
            } else {
                super::java_rules::lacks(&missing)
            },
            prepared,
        },
    })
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
    let bytes = std::fs::read(&prepared.config).unwrap_or_default();
    let text = checkstyle_compat::decoded(&bytes);
    let value = |name: &str| {
        let given = prepared.properties.iter().rev().find_map(|property| {
            let (known, value) = property.strip_prefix("-D")?.split_once('=')?;
            (known == name).then(|| value.to_owned())
        });
        given.or_else(|| {
            let folder = || dunce::simplified(folder).to_string_lossy().into_owned();
            (name == "config_loc").then(folder)
        })
    };
    let place = |name: &str| {
        let name = with_verbatim_separators(name);
        let places = [root.join(&*name), folder.join(&*name)];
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
    let build = declared(root, options);
    !matches!(choose(root, options, &build), Ok(Choice::BuiltIn { .. }))
}

fn declared(root: &Path, options: &JavaLint) -> std::sync::Arc<build_options::Options> {
    if options.config.is_some() {
        std::sync::Arc::default()
    } else {
        build_options::declared(root, options.engine)
    }
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &JavaLint) -> Result<Linted> {
    let build = declared(root, options);
    if options.config.is_some() {
        let files: Vec<&PathBuf> = files.iter().collect();
        return lint_alike(root, &files, options, &build);
    }
    let mut groups: Vec<(build_options::Options, Vec<&PathBuf>)> = Vec::new();
    for (set, files) in build_options::by_module(root, files, options.engine) {
        let own = build.below(set.as_ref());
        match groups.iter_mut().find(|(known, _)| *known == own) {
            Some((_, known)) => known.extend(files),
            None => groups.push((own, files)),
        }
    }
    let mut linted = Linted::default();
    for (build, files) in &groups {
        let own = lint_alike(root, files, options, build)?;
        linted.found.extend(own.found);
        linted.failed.extend(own.failed);
    }
    let mut seen = std::collections::HashSet::new();
    linted.found.retain(|found| {
        !matches!(found.rule.as_str(), PMD_CONFIG | "checkstyle/config")
            || seen.insert(found.message.clone())
    });
    Ok(linted)
}

fn lint_alike(
    root: &Path,
    files: &[&PathBuf],
    options: &JavaLint,
    build: &build_options::Options,
) -> Result<Linted> {
    let files: Vec<&PathBuf> = files
        .iter()
        .copied()
        .filter(|file| !build.leaves_out(root, file))
        .collect();
    if files.is_empty() {
        return Ok(Linted::default());
    }
    let lowest = (options.engine == Engine::Pmd && options.config.is_none())
        .then(|| super::pmd_config::declared(root)?.lowest_priority)
        .flatten();
    let chosen = choose(root, options, build)?;
    let linted = with_choice(root, &files, options, build, (chosen, lowest))?;
    Ok(Linted {
        found: build.without_ignored(linted.found),
        ..linted
    })
}

fn with_choice(
    root: &Path,
    files: &[&PathBuf],
    options: &JavaLint,
    build: &build_options::Options,
    (chosen, lowest): (Choice, Option<u8>),
) -> Result<Linted> {
    let (rules, reason) = match chosen {
        Choice::BuiltIn { rules, left_out } => {
            let limits = Limits {
                fails_on: build.fails_on,
                lowest,
            };
            let mut linted = built_in(root, files, &rules, limits)?;
            linted.found.extend(left_out);
            match undecided(root, &rules, &linted)? {
                Some(reason) if super::jvm::java().is_some() => {
                    (prepared(root, options, build)?, reason)
                }
                _ => return Ok(linted),
            }
        }
        Choice::Official { prepared, reason } => (prepared, reason),
    };
    if super::jvm::java().is_none() {
        return Ok(Linted::default());
    }
    let name = if rules.config == GOOGLE {
        google_suppressions(root).unwrap_or(GOOGLE).to_owned()
    } else {
        let source = rules.source.to_string_lossy();
        let names = source
            .split(',')
            .map(|name| crate::engine::relative(root, Path::new(name)));
        names.collect::<Vec<_>>().join(", ")
    };
    super::java_rules::note(options.engine, &name, &reason);
    let chunks = batches(root, files);
    match options.engine {
        Engine::Checkstyle => checkstyle_all(root, &chunks, rules),
        Engine::Pmd => run_chunks(PMD.name, &chunks, |sources| {
            let tool = pmd_tool(root, &rules);
            pmd(root, sources, (&rules.config, lowest), tool).map(Linted::from)
        }),
    }
}

#[derive(Clone, Copy)]
struct Limits {
    fails_on: Option<Level>,
    lowest: Option<u8>,
}

fn batches(root: &Path, files: &[&PathBuf]) -> Vec<Vec<String>> {
    let (large, small): (Vec<&PathBuf>, Vec<&PathBuf>) = files.iter().copied().partition(|path| {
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
        let halving = Halving {
            tool,
            run: &run,
            is_any_done: Cell::new(false),
            stops: Cell::new(0),
        };
        halving.lint(sources)
    });
    let runs = runs.into_iter().map(|run| super::unpanicked(tool, run));
    super::gather(
        tool,
        chunks.iter().map(|chunk| super::first_of(chunk)).zip(runs),
    )
}

struct Halving<R> {
    tool: &'static str,
    run: R,
    is_any_done: Cell<bool>,
    stops: Cell<usize>,
}

impl<R: Fn(&[String]) -> Result<Linted>> Halving<R> {
    fn lint(&self, sources: &[String]) -> Result<Linted> {
        let error = match (self.run)(sources) {
            Err(error) if error.is::<Crashed>() || error.is::<crate::child::Stopped>() => error,
            done => {
                self.is_any_done.set(self.is_any_done.get() || done.is_ok());
                return done;
            }
        };
        let mut linted = Linted::default();
        if let [path] = sources {
            if error.is::<crate::child::Stopped>() {
                self.stops.set(self.stops.get() + 1);
            }
            linted
                .failed
                .push(FileFailure::new(self.tool, path, &error));
            return Ok(linted);
        }
        for half in sources.chunks(sources.len().div_ceil(2)) {
            if !self.is_any_done.get() && self.stops.get() >= super::GIVES_UP_AFTER {
                let left = half
                    .iter()
                    .map(|path| FileFailure::new(self.tool, path, &error));
                linted.failed.extend(left);
                continue;
            }
            match self.lint(half) {
                Ok(half) => linted.append(half),
                Err(error) if error.is::<super::managed::NotInstalled>() => return Err(error),
                Err(error) => {
                    let first = super::first_of(half);
                    linted
                        .failed
                        .push(FileFailure::new(self.tool, &first, &error));
                }
            }
        }
        Ok(linted)
    }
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
    let dir = crate::crash::folder()?;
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

const ENGINE: &str = super::Linter::Java.tool();

fn built_in(root: &Path, files: &[&PathBuf], rules: &Rules, limits: Limits) -> Result<Linted> {
    let paths: Vec<String> = files.iter().map(|file| slashed(file)).collect();
    let firsts = match rules {
        Rules::Checkstyle(config) => config.firsts(paths.iter().map(String::as_str)),
        _ => vec![false; files.len()],
    };
    let tool = match rules {
        Rules::Google(_) | Rules::Checkstyle(_) => CHECKSTYLE.name,
        Rules::Quickstart | Rules::Pmd(_) => PMD.name,
    };
    let runs: Vec<Result<Vec<Found>, FileFailure>> = crate::fmt::on_large_stacks(|| {
        (files.par_iter(), firsts)
            .into_par_iter()
            .map(|(file, is_first)| {
                let path = crate::engine::relative(root, file);
                if let Some(left_out) = FileFailure::left_out(ENGINE, file, &path) {
                    return Err(left_out);
                }
                let _working = rasp_crash::working(ENGINE, file);
                check(root, file, rules, limits, is_first)
                    .map_err(|error| FileFailure::new(tool, &path, &error))
            })
            .collect()
    })?;
    let mut linted = Linted::from(Vec::new());
    for run in runs {
        match run {
            Ok(found) => linted.found.extend(found),
            Err(failure) => linted.failed.push(failure),
        }
    }
    Ok(linted)
}

fn slashed(file: &Path) -> String {
    file.to_string_lossy().replace('\\', "/")
}

fn check(
    root: &Path,
    file: &Path,
    rules: &Rules,
    limits: Limits,
    is_first: bool,
) -> Result<Vec<Found>> {
    let bytes = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let text = rules.text(&bytes);
    let path = crate::engine::relative(root, file);
    let full = slashed(file);
    let severity = checkstyle_severity(checkstyle::project::Severity::Warning, limits.fails_on);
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
                    let severity = checkstyle_severity(finding.severity, limits.fails_on);
                    let place = (finding.line, finding.column);
                    line_finding(&path, &finding.rule, severity, place, finding.message)
                })
                .collect()
        }),
        Rules::Quickstart => pmd::check(&full, &text)
            .map(|violations| pmd_findings(&path, violations, limits.lowest)),
        Rules::Pmd(config) => config
            .check(&full, &text)
            .map(|violations| pmd_findings(&path, violations, limits.lowest)),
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

fn pmd_findings(path: &str, violations: Vec<pmd::Violation>, lowest: Option<u8>) -> Vec<Found> {
    let is_wanted =
        |violation: &pmd::Violation| lowest.is_none_or(|lowest| violation.priority <= lowest);
    let violations = violations.into_iter().filter(is_wanted);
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

fn checkstyle_severity(
    severity: checkstyle::project::Severity,
    fails_on: Option<Level>,
) -> Severity {
    use checkstyle::project::Severity as Set;
    match severity {
        Set::Error => Severity::Error,
        Set::Warning if fails_on.is_some() => Severity::Error,
        Set::Info if fails_on == Some(Level::Info) => Severity::Error,
        _ => Severity::Warn,
    }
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
            stopped: false,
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
    let is_set = args.iter().any(|arg| arg.starts_with("-Dconfig_loc="));
    if let Some(folder) = rules
        .source
        .parent()
        .filter(|_| !is_set && rules.source.is_file())
    {
        args.push(format!(
            "-Dconfig_loc={}",
            dunce::simplified(folder).display()
        ));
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
            severity: match caps.get(1).map_or("", |m| m.as_str()) {
                "ERROR" => Severity::Error,
                "WARN" if rules.fails_on.is_some() => Severity::Error,
                "INFO" if rules.fails_on == Some(Level::Info) => Severity::Error,
                _ => Severity::Warn,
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

const PMD_CONFIG: &str = "pmd/config";

const RULE_WITHOUT_EFFECT: &str = "LoosePackageCoupling";

fn is_java_only(root: &Path, rulesets: &str) -> bool {
    rulesets.split(',').all(|ruleset| {
        ["category/java/", "rulesets/java/"]
            .iter()
            .any(|start| ruleset.starts_with(start))
            || std::fs::read_to_string(root.join(ruleset)).is_ok_and(|text| reads_java(&text))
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

fn pmd_tool(root: &Path, rules: &Prepared) -> &'static Tool {
    if is_java_only(root, &rules.config) && !PMD.is_installed() {
        &PMD_JAVA
    } else {
        &PMD
    }
}

fn pmd(
    root: &Path,
    sources: &[String],
    (ruleset, lowest): (&str, Option<u8>),
    tool: &Tool,
) -> Result<Vec<Found>> {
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
    args.extend(lowest.map(|priority| format!("--minimum-priority={priority}")));
    args.push("--".to_owned());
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
    let builds = ["pom.xml", "build.gradle", "build.gradle.kts"];
    let config = ruleset
        .split(',')
        .chain(builds)
        .map(|name| root.join(name))
        .find(|path| path.is_file());
    for error in report.configuration_errors {
        if error.rule == RULE_WITHOUT_EFFECT {
            continue;
        }
        let Some(config) = &config else {
            bail!("pmd configuration error: {}", error.message);
        };
        found.push(Found {
            rule: PMD_CONFIG.to_owned(),
            severity: Severity::Warn,
            path: crate::engine::relative(root, config),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: format!("PMD left out the rule {}: {}", error.rule, error.message),
            fixes: Vec::new(),
        });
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
    use super::{Imports, JavaFormat, Path, Steps, format, reads_java, with_verbatim_separators};

    #[test]
    fn a_verbatim_path_has_backslashes_only() {
        let named = with_verbatim_separators(r"\\?\C:\shop\rules/one/suppressions.xml");
        assert_eq!(named, r"\\?\C:\shop\rules\one\suppressions.xml");
        for plain in [r"C:\shop/suppressions.xml", "/shop/suppressions.xml"] {
            assert_eq!(with_verbatim_separators(plain), plain);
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
        let of = |options: &JavaFormat| options.over(Steps::default()).options();
        let empty: JavaFormat = toml::from_str("").unwrap();
        let config = crate::config::Config::parse("", Path::new("rasp.toml")).unwrap();
        for options in [&JavaFormat::default(), &empty, &config.fmt.java] {
            assert_eq!(of(options), all);
        }
        let set: JavaFormat = toml::from_str("style = \"aosp\"\nsort_imports = false\n").unwrap();
        let expected = rasp_java::Options {
            style: rasp_java::Style::Aosp,
            sort_imports: false,
            ..all
        };
        assert_eq!(of(&set), expected);
    }

    #[test]
    fn steps_of_a_build_reach_the_formatter() {
        let steps = Steps {
            imports: Imports::Google,
            cleanup: false,
            line_length: Some(120),
            ..Steps::default()
        };
        let options = JavaFormat::default().over(steps).options();
        assert_eq!(options.import_style, Some(rasp_java::Style::Google));
        assert!(options.sort_imports && !options.cleanup);
        assert_eq!(options.max_width, 120);
    }

    #[test]
    fn an_error_names_the_place() {
        let text = "class A {\n  String s = \"\u{e9}\" + ;\n}\n";
        let error = format(Path::new("a/A.java"), text, &JavaFormat::default()).unwrap_err();
        assert!(error.to_string().starts_with("a/A.java:2:20: "), "{error}");
    }
}
