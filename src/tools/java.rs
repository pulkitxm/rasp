use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::{Context as _, Result, anyhow, bail};
use serde::Deserialize;

use super::build_options::{self, Level};
use super::checkstyle_compat::{self, LeftOut};
use super::checkstyle_config::{self, Prepared};
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::mirror::Mirror;
use super::tool_key::Key;
use super::{FileFailure, Found, run_tool};

#[derive(Debug, Clone, Copy, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Runtime {
    Native,
    Jvm,
}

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
    runtime: Option<Runtime>,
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

pub(crate) static GOOGLE_JAVA_FORMAT: Tool = Tool {
    name: "google-java-format",
    version: "2.0.0",
    env: "RASP_GOOGLE_JAVA_FORMAT",
    assets: &[
        Asset {
            target: "linux-gnu-x86_64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format_linux-x86-64",
            sha256: "c351f587e6dd1f11836be7296894ea2ab3bd91847dbd14101f4f04d390380fe9",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-gnu-aarch64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format_linux-arm64",
            sha256: "3193ae2e3a32634a45effc9f575005e7adf202699ab4d9d6488ff1a715588d10",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format_darwin-arm64",
            sha256: "04b13ad486bcc29ef64f7168c2d3eb330e73ae458610ba5bcf44f6018b655dc4",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format_windows-x86-64.exe",
            sha256: "6e757021d3b5a8133ca3b5b1915c4cf38dc46ad0886bc9059fcc2ccb7b6036e5",
            archive: Archive::Raw,
            member: "",
        },
    ],
};

pub(crate) static GOOGLE_JAVA_FORMAT_JAR: Tool = Tool {
    name: "google-java-format-jar",
    version: "2.0.0",
    env: "RASP_GOOGLE_JAVA_FORMAT_JAR",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format-2.0.0-all-deps.jar",
            sha256: "c78feb48c549fa7114b7ea11db3b456808f7b371ffe84e6643a44dd2f9588639",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format-2.0.0-all-deps.jar",
            sha256: "c78feb48c549fa7114b7ea11db3b456808f7b371ffe84e6643a44dd2f9588639",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format-2.0.0-all-deps.jar",
            sha256: "c78feb48c549fa7114b7ea11db3b456808f7b371ffe84e6643a44dd2f9588639",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format-2.0.0-all-deps.jar",
            sha256: "c78feb48c549fa7114b7ea11db3b456808f7b371ffe84e6643a44dd2f9588639",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format-2.0.0-all-deps.jar",
            sha256: "c78feb48c549fa7114b7ea11db3b456808f7b371ffe84e6643a44dd2f9588639",
            archive: Archive::Raw,
            member: "",
        },
    ],
};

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

const JAVAC_EXPORTS: &[&str] = &["api", "code", "file", "parser", "tree", "util"];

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
        .context("Java linting and the google-java-format jar need Java; install a JDK or set JAVA_HOME or RASP_JAVA")?;
    let mut command = super::kotlin::jvm(java);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .with_context(|| format!("cannot run {}", java.display()))
}

fn format_on_jvm(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    let mut command: Vec<String> = JAVAC_EXPORTS
        .iter()
        .map(|package| {
            format!("--add-exports=jdk.compiler/com.sun.tools.javac.{package}=ALL-UNNAMED")
        })
        .collect();
    command.push("-jar".to_owned());
    command.push(
        GOOGLE_JAVA_FORMAT_JAR
            .binary()?
            .to_string_lossy()
            .into_owned(),
    );
    command.extend(args.iter().cloned());
    run_java(&command, stdin, dir, limits)
}

pub(crate) fn is_java(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "java")
}

fn format_flags(steps: &Steps) -> Vec<String> {
    let flags = [
        (steps.style == Style::Aosp, "--aosp"),
        (steps.imports != Imports::Style, "--skip-sorting-imports"),
        (
            !steps.remove_unused_imports,
            "--skip-removing-unused-imports",
        ),
        (!steps.reflow_long_strings, "--skip-reflowing-long-strings"),
        (!steps.format_javadoc, "--skip-javadoc-formatting"),
        (!steps.cleanup, "--cleanup=false"),
    ];
    let mut chosen: Vec<String> = flags
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, flag)| flag.to_owned())
        .collect();
    if let Some(length) = steps.line_length {
        chosen.extend(["--max-line-length".to_owned(), length.to_string()]);
    }
    chosen
}

fn format_on_jvm_runtime(options: &JavaFormat) -> bool {
    options.runtime.map_or_else(
        || !GOOGLE_JAVA_FORMAT.native(),
        |runtime| matches!(runtime, Runtime::Jvm),
    )
}

fn passes(steps: &Steps) -> Vec<Vec<String>> {
    let mut passes = vec![format_flags(steps)];
    if steps.imports == Imports::Google {
        let mut imports = vec!["--fix-imports-only".to_owned()];
        if !steps.remove_unused_imports {
            imports.push("--skip-removing-unused-imports".to_owned());
        }
        passes.push(imports);
    }
    passes
}

pub(crate) fn format_identity(
    key: &mut Key,
    files: &[PathBuf],
    options: &JavaFormat,
) -> Option<()> {
    key.part(Some(super::project_formatter::identity(files, |path| {
        let excludes = super::project_formatter::java_excludes(path);
        format!("{:?} {excludes:?}", steps(path, options))
    })))?;
    if format_on_jvm_runtime(options) {
        key.tool(&GOOGLE_JAVA_FORMAT_JAR)?;
        key.binary(super::kotlin::java()?)?;
        key.env(&["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"]);
        Some(())
    } else {
        key.tool(&GOOGLE_JAVA_FORMAT)
    }
}

fn run_format(
    options: &JavaFormat,
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    if format_on_jvm_runtime(options) {
        format_on_jvm(args, stdin, dir, limits)
    } else {
        run_tool(&GOOGLE_JAVA_FORMAT, args, stdin, Some(dir), limits)
    }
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
    steps(path, options).map_or_else(
        || Ok(text.to_owned()),
        |steps| format_one(path, text, options, &steps),
    )
}

fn format_one(path: &Path, text: &str, options: &JavaFormat, steps: &Steps) -> Result<String> {
    let formatted = passes(steps)
        .into_iter()
        .try_fold(text.to_owned(), |text, pass| {
            format_pass(path, &text, options, pass)
        })?;
    super::spotless::keep_fenced(&steps.fences, text, formatted)
}

fn format_pass(
    path: &Path,
    text: &str,
    options: &JavaFormat,
    mut args: Vec<String>,
) -> Result<String> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    args.push("-".to_owned());
    let output = run_format(
        options,
        &args,
        Some(text),
        dir,
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!(
            "{}",
            super::message::message(&String::from_utf8_lossy(&output.stderr))
                .replace("<stdin>", &path.display().to_string())
        );
    }
    Ok(String::from_utf8(output.stdout)?)
}

pub(crate) fn format_all(
    files: &[(&Path, &str)],
    options: &JavaFormat,
) -> Result<Vec<Result<String>>> {
    super::format_groups(
        files,
        |path| steps(path, options),
        |files, steps| format_group(files, options, &steps),
    )
}

fn format_group(
    files: &[(&Path, &str)],
    options: &JavaFormat,
    steps: &Steps,
) -> Result<Vec<Result<String>>> {
    let mirror = Mirror::new(files)?;
    let chunks = mirror
        .batches()
        .into_iter()
        .map(|range| format_range(options, steps, &mirror, files, range))
        .collect::<Result<Vec<_>>>()?;
    Ok(chunks.into_iter().flatten().collect())
}

fn format_range(
    options: &JavaFormat,
    steps: &Steps,
    mirror: &Mirror,
    files: &[(&Path, &str)],
    range: std::ops::Range<usize>,
) -> Result<Vec<Result<String>>> {
    let files = files.get(range.clone()).unwrap_or_default();
    let paths: Vec<&Path> = files.iter().map(|(path, _)| *path).collect();
    let relative = mirror.relative.get(range.clone()).unwrap_or_default();
    let targets = mirror.targets.get(range).unwrap_or_default();
    let mut errors = Some(HashMap::new());
    for pass in passes(steps) {
        let found = format_chunk(options, pass, &mirror.cwd(), relative, &paths)?;
        errors = errors.zip(found).map(|(known, mut found)| {
            found.extend(known);
            found
        });
    }
    let Some(mut errors) = errors else {
        return Ok(files
            .iter()
            .map(|(path, text)| format_one(path, text, options, steps))
            .collect());
    };
    Ok(targets
        .iter()
        .zip(files)
        .enumerate()
        .map(|(at, (target, (_, text)))| {
            if let Some(message) = errors.remove(&at) {
                bail!("{message}");
            }
            super::spotless::keep_fenced(&steps.fences, text, mirror.read(target)?)
        })
        .collect())
}

fn format_chunk(
    options: &JavaFormat,
    mut args: Vec<String>,
    cwd: &Path,
    relative: &[String],
    paths: &[&Path],
) -> Result<Option<HashMap<usize, String>>> {
    args.push("--replace".to_owned());
    args.extend(relative.iter().cloned());
    let output = run_format(
        options,
        &args,
        None,
        cwd,
        crate::child::Limits::per_batch(relative.len()),
    )?;
    if output.status.success() {
        return Ok(Some(HashMap::new()));
    }
    Ok(attribute(
        &String::from_utf8_lossy(&output.stderr),
        relative,
        paths,
    ))
}

fn attribute(stderr: &str, relative: &[String], paths: &[&Path]) -> Option<HashMap<usize, String>> {
    let index: HashMap<&str, usize> = relative
        .iter()
        .enumerate()
        .map(|(at, rel)| (rel.as_str(), at))
        .collect();
    let mut errors: HashMap<usize, String> = HashMap::new();
    let mut current = None;
    for line in stderr.split_inclusive('\n') {
        let owner = line
            .split_once(':')
            .and_then(|(file, rest)| Some((*index.get(file)?, rest)));
        let (at, text) = match (owner, current) {
            (Some((at, rest)), _) => (at, format!("{}:{rest}", paths.get(at)?.display())),
            (None, Some(at)) => (at, line.to_owned()),
            (None, None) if line.trim().is_empty() => continue,
            (None, None) => return None,
        };
        current = Some(at);
        errors.entry(at).or_default().push_str(&text);
    }
    (!errors.is_empty()).then(|| {
        errors
            .into_iter()
            .map(|(at, block)| (at, block.trim().to_owned()))
            .collect()
    })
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

fn rules(root: &Path, options: &JavaLint) -> Result<Prepared> {
    let engine = options.engine;
    let (candidates, fallback): (&[&str], &str) = match engine {
        Engine::Checkstyle => (
            &["checkstyle.xml", "config/checkstyle/checkstyle.xml"],
            "/google_checks.xml",
        ),
        Engine::Pmd => (super::pmd_config::CONFIGS, "rulesets/java/quickstart.xml"),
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

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &JavaLint) -> Result<Linted> {
    if super::kotlin::java().is_none() {
        return Ok(Linted::default());
    }
    if options.config.is_some() {
        let files: Vec<&PathBuf> = files.iter().collect();
        return lint_alike(root, &files, options, &build_options::Options::default());
    }
    let build = build_options::declared(root, options.engine);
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
    let declared = (options.engine == Engine::Pmd && options.config.is_none())
        .then(|| super::pmd_config::declared(root))
        .flatten();
    let rules = match &declared {
        Some(declared) if !declared.rule_sets.is_empty() => {
            Prepared::plain(declared.rule_sets.clone())
        }
        _ => rules(root, options)?,
    };
    let files: Vec<&PathBuf> = files
        .iter()
        .copied()
        .filter(|file| !build.leaves_out(root, file))
        .collect();
    let lowest = declared.and_then(|declared| declared.lowest_priority);
    let chunks = batches(root, &files);
    match options.engine {
        Engine::Checkstyle => {
            checkstyle_all(root, &chunks, rules.with(build)).map(|linted| Linted {
                found: build.without_ignored(linted.found),
                ..linted
            })
        }
        Engine::Pmd => run_chunks(PMD.name, &chunks, |sources| {
            pmd(root, sources, &rules.config, lowest).map(Linted::from)
        }),
    }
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
    let is_set = args.iter().any(|arg| arg.starts_with("-Dconfig_loc="));
    if let Some(folder) = rules
        .source
        .parent()
        .filter(|_| !is_set && rules.source.is_file())
    {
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

fn pmd(root: &Path, sources: &[String], ruleset: &str, lowest: Option<u8>) -> Result<Vec<Found>> {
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
                severity: if violation.priority <= 2 {
                    Severity::Error
                } else {
                    Severity::Warn
                },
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
    use super::{JavaFormat, Path, Steps, attribute, format_flags};

    #[test]
    fn defaults_keep_every_google_java_format_pass_on() {
        let flags = |options: &JavaFormat| format_flags(&options.over(Steps::default()));
        let empty: JavaFormat = toml::from_str("").unwrap();
        assert_eq!(flags(&empty), Vec::<String>::new());
        let config = crate::config::Config::parse("", Path::new("rasp.toml")).unwrap();
        assert_eq!(flags(&config.fmt.java), Vec::<String>::new());
        let set: JavaFormat = toml::from_str("style = \"aosp\"\nsort_imports = false\n").unwrap();
        assert_eq!(flags(&set), ["--aosp", "--skip-sorting-imports"]);
    }

    #[test]
    fn batch_errors_are_attributed_to_their_files() {
        let relative = [
            "a/Two.java".to_owned(),
            "a/b/Bad.java".to_owned(),
            "a/Good.java".to_owned(),
        ];
        let two = Path::new("/repo/a/Two.java");
        let bad = Path::new("/repo/a/b/Bad.java");
        let good = Path::new("/repo/a/Good.java");
        let stderr = "a/Two.java:1:33: error: ';' expected\nclass Two { int y = 2 }\n                     ^\na/b/Bad.java:2:11: error: illegal start of expression\n  int x = ;\n          ^\na/b/Bad.java:4:2: error: reached end of file while parsing\n}\n ^\n";
        let errors = attribute(stderr, &relative, &[two, bad, good]).unwrap();
        assert_eq!(errors.len(), 2);
        assert_eq!(
            errors.get(&0).map(String::as_str),
            Some(
                "/repo/a/Two.java:1:33: error: ';' expected\nclass Two { int y = 2 }\n                     ^"
            )
        );
        assert_eq!(
            errors.get(&1).map(String::as_str),
            Some(
                "/repo/a/b/Bad.java:2:11: error: illegal start of expression\n  int x = ;\n          ^\n/repo/a/b/Bad.java:4:2: error: reached end of file while parsing\n}\n ^"
            )
        );
        let windows = stderr.replace('\n', "\r\n");
        let errors = attribute(&windows, &relative, &[two, bad, good]).unwrap();
        assert_eq!(
            errors.get(&0).map(String::as_str),
            Some(
                "/repo/a/Two.java:1:33: error: ';' expected\r\nclass Two { int y = 2 }\r\n                     ^"
            )
        );
        assert!(attribute("Exception in thread main\n", &relative, &[two, bad, good]).is_none());
        assert!(attribute("", &relative, &[two, bad, good]).is_none());
    }
}
