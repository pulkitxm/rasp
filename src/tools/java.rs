use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::Output;

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::iter::Either;
use rayon::prelude::*;
use serde::Deserialize;

use super::checkstyle_compat::{self, LeftOut};
use super::checkstyle_config::{self, Prepared};
use super::checkstyle_report;
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::mirror::Mirror;
use super::pmd_level::{Level, Problem};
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

#[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one google-java-format switch read from rasp.toml"
)]
pub(crate) struct JavaFormat {
    runtime: Option<Runtime>,
    style: Option<Style>,
    sort_imports: bool,
    remove_unused_imports: bool,
    reflow_long_strings: bool,
    format_javadoc: bool,
}

impl Default for JavaFormat {
    fn default() -> Self {
        Self {
            runtime: None,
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
    pub(super) engine: Engine,
    config: Option<String>,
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

const JAVAC_EXPORTS: &[&str] = &["api", "code", "file", "parser", "tree", "util"];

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
    compiler: super::kotlin::Compiler,
    limits: crate::child::Limits,
) -> Result<Output> {
    let java = super::kotlin::java()
        .context("Java is not installed; install a JDK or set JAVA_HOME or RASP_JAVA")?;
    let mut command = super::kotlin::jvm(java, compiler);
    _ = command.args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, tool, java))
}

fn format_on_jvm(
    args: &[String],
    stdin: Option<&str>,
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    if !super::kotlin::available() {
        return Err(super::missing::java_for_google_java_format().into());
    }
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
    run_java(
        "google-java-format",
        &command,
        stdin,
        dir,
        super::kotlin::Compiler::Quick,
        limits,
    )
}

pub(crate) fn is_java(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "java")
}

fn format_flags(options: &JavaFormat) -> Vec<String> {
    let flags = [
        (options.style == Some(Style::Aosp), "--aosp"),
        (!options.sort_imports, "--skip-sorting-imports"),
        (
            !options.remove_unused_imports,
            "--skip-removing-unused-imports",
        ),
        (
            !options.reflow_long_strings,
            "--skip-reflowing-long-strings",
        ),
        (!options.format_javadoc, "--skip-javadoc-formatting"),
    ];
    flags
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, flag)| flag.to_owned())
        .collect()
}

pub(super) fn formats_on_jvm(options: &JavaFormat) -> bool {
    options.runtime.map_or_else(
        || !GOOGLE_JAVA_FORMAT.native(),
        |runtime| matches!(runtime, Runtime::Jvm),
    )
}

pub(crate) fn format_identity(
    key: &mut Key,
    files: &[PathBuf],
    options: &JavaFormat,
) -> Option<()> {
    key.part(Some(super::project_formatter::identity(files, |path| {
        let style = super::project_formatter::java_style(path, options.style);
        format!("{style:?}")
    })))?;
    if formats_on_jvm(options) {
        key.tool(&GOOGLE_JAVA_FORMAT_JAR)?;
        key.java()?;
        key.env(&super::kotlin::JVM_OPTIONS);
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
    if formats_on_jvm(options) {
        format_on_jvm(args, stdin, dir, limits)
    } else {
        run_tool(&GOOGLE_JAVA_FORMAT, args, stdin, Some(dir), limits)
    }
}

fn styled(path: &Path, options: &JavaFormat) -> Result<JavaFormat> {
    let style = super::project_formatter::java_style(path, options.style)?;
    Ok(JavaFormat {
        style: Some(style),
        ..options.clone()
    })
}

pub(crate) fn format(path: &Path, text: &str, options: &JavaFormat) -> Result<String> {
    format_styled(path, text, &styled(path, options)?)
}

fn format_styled(path: &Path, text: &str, options: &JavaFormat) -> Result<String> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut args = format_flags(options);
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
            named(
                &String::from_utf8_lossy(&output.stderr),
                &path.display().to_string()
            )
        );
    }
    Ok(String::from_utf8(output.stdout)?)
}

const NATIVE_FILES_PER_RUN: usize = 64;

fn files_per_run(options: &JavaFormat) -> usize {
    if formats_on_jvm(options) {
        usize::MAX
    } else {
        NATIVE_FILES_PER_RUN
    }
}

fn named(told: &str, path: &str) -> String {
    placed(&super::message::message(told), path)
}

fn placed(message: &str, path: &str) -> String {
    message
        .split_inclusive('\n')
        .map(|line| {
            line.strip_prefix("<stdin>:")
                .map_or_else(|| line.to_owned(), |rest| format!("{path}:{rest}"))
        })
        .collect()
}

pub(crate) fn format_all(
    files: &[(&Path, &str)],
    options: &JavaFormat,
) -> Result<Vec<Result<String>>> {
    super::format_groups(
        files,
        files_per_run(options),
        |path| Ok(super::project_formatter::java_style(path, options.style)?),
        |files, style| {
            let options = JavaFormat {
                style: Some(style),
                ..options.clone()
            };
            format_all_styled(files, &options)
        },
    )
}

fn format_all_styled(files: &[(&Path, &str)], options: &JavaFormat) -> Result<Vec<Result<String>>> {
    let mirror = Mirror::new(files)?;
    let chunks = mirror
        .batches()
        .into_iter()
        .map(|range| format_range(options, &mirror, files, range))
        .collect::<Result<Vec<_>>>()?;
    Ok(chunks.into_iter().flatten().collect())
}

fn format_range(
    options: &JavaFormat,
    mirror: &Mirror,
    files: &[(&Path, &str)],
    range: std::ops::Range<usize>,
) -> Result<Vec<Result<String>>> {
    let files = files.get(range.clone()).unwrap_or_default();
    let relative = mirror.relative.get(range.clone()).unwrap_or_default();
    let targets = mirror.targets.get(range).unwrap_or_default();
    let Some(mut errors) = format_chunk(options, &mirror.cwd(), relative)? else {
        return Ok(files
            .iter()
            .map(|(path, text)| format_styled(path, text, options))
            .collect());
    };
    Ok(targets
        .iter()
        .zip(files)
        .enumerate()
        .map(|(at, (target, (path, _)))| {
            errors.remove(&at).map_or_else(
                || mirror.read(target),
                |told| Err(anyhow!("{}", named(&told, &path.display().to_string()))),
            )
        })
        .collect())
}

fn format_chunk(
    options: &JavaFormat,
    cwd: &Path,
    relative: &[String],
) -> Result<Option<HashMap<usize, String>>> {
    let mut args = format_flags(options);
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
        let printed = String::from_utf8_lossy(&output.stdout);
        let Some(line) = printed.lines().find(|line| !line.trim().is_empty()) else {
            return Ok(Some(HashMap::new()));
        };
        let told = format!("google-java-format printed something unexpected: {line}");
        return Ok(Some(
            (0..relative.len()).map(|at| (at, told.clone())).collect(),
        ));
    }
    Ok(attribute(
        &String::from_utf8_lossy(&output.stderr),
        relative,
    ))
}

fn attribute(stderr: &str, relative: &[String]) -> Option<HashMap<usize, String>> {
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
            (Some((at, rest)), _) => (at, format!("<stdin>:{rest}")),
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

pub(super) const PMD_RULES: &str = "rulesets/java/quickstart.xml";

pub(super) fn rules(root: &Path, options: &JavaLint) -> Result<Prepared> {
    let engine = options.engine;
    let (candidates, fallback): (&[&str], &str) = match engine {
        Engine::Checkstyle => (
            &["checkstyle.xml", "config/checkstyle/checkstyle.xml"],
            "/google_checks.xml",
        ),
        Engine::Pmd => (
            &["pmd.xml", "pmd-ruleset.xml", "config/pmd/pmd.xml"],
            PMD_RULES,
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

pub(super) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &JavaLint,
    known: Option<&Prepared>,
) -> Result<Linted> {
    let found;
    let rules = if let Some(rules) = known {
        rules
    } else {
        found = rules(root, options)?;
        &found
    };
    let tool = match options.engine {
        Engine::Checkstyle => CHECKSTYLE.name,
        Engine::Pmd => PMD.name,
    };
    let (closed, open) = without_closed(root, files, tool);
    let chunks = batches(root, &open);
    let mut linted = match options.engine {
        Engine::Checkstyle => checkstyle_all(root, &chunks, rules),
        Engine::Pmd => {
            let pmd_tool = pmd_tool(rules);
            let ruleset = one_ruleset(root, rules.config.clone());
            run_chunks(
                tool,
                &chunks,
                |sources| pmd(root, sources, &ruleset, pmd_tool),
                |sources| run_pmd(root, sources, &ruleset, Level::Newest, pmd_tool).is_ok(),
            )
        }
    }?;
    let mut config = HashSet::new();
    linted
        .found
        .retain(|found| found.rule != "pmd/config" || config.insert(found.message.clone()));
    linted.failed.extend(closed);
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

fn is_large(path: &Path) -> bool {
    std::fs::metadata(path)
        .is_ok_and(|file| usize::try_from(file.len()).is_ok_and(|len| len > super::LARGE_FILE))
}

fn compiler(root: &Path, sources: &[String]) -> super::kotlin::Compiler {
    if sources.iter().any(|path| is_large(&root.join(path))) {
        super::kotlin::Compiler::Full
    } else {
        super::kotlin::Compiler::Quick
    }
}

fn batches(root: &Path, files: &[PathBuf]) -> Vec<Vec<String>> {
    let (large, small): (Vec<&PathBuf>, Vec<&PathBuf>) =
        files.iter().partition(|path| is_large(path));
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
    ends: impl Fn(&[String]) -> bool + Sync,
) -> Result<Linted> {
    let probe = std::sync::OnceLock::new();
    let works = || *probe.get_or_init(|| can_run(&ends));
    let runs = super::run_bounded(chunks.iter().collect(), super::cores(), |sources| {
        run_halves(tool, sources, &run, &works)
    });
    let mut linted = Linted::default();
    for run in runs {
        let run = run.map_err(|_| anyhow!("the Java linter panicked"))??;
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
    }
    Ok(linted)
}

fn can_run(run: &impl Fn(&[String]) -> bool) -> bool {
    let probe = || -> Result<bool> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Probe.java");
        std::fs::write(&path, "class Probe {}\n")?;
        Ok(run(&[path.to_string_lossy().into_owned()]))
    };
    probe().unwrap_or(false)
}

fn run_halves(
    tool: &'static str,
    sources: &[String],
    run: &impl Fn(&[String]) -> Result<Linted>,
    works: &impl Fn() -> bool,
) -> Result<Linted> {
    let (reason, size) = match run(sources) {
        Ok(linted) => return Ok(linted),
        Err(error) => {
            let Some(reason) = gave_up(&error).filter(|_| works()) else {
                return Err(match error.downcast::<Crashed>() {
                    Ok(crashed) => anyhow!("{tool} failed: {crashed}"),
                    Err(error) => error,
                });
            };
            let ran_out_of_time = error
                .downcast_ref::<crate::child::Stopped>()
                .is_some_and(crate::child::Stopped::ran_out_of_time);
            let size = if ran_out_of_time {
                1
            } else {
                sources.len().div_ceil(2)
            };
            (reason, size)
        }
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
    for part in sources.chunks(size) {
        let part = run_halves(tool, part, run, works)?;
        linted.found.extend(part.found);
        linted.failed.extend(part.failed);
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
        .map(|(_, reason)| Crashed((*reason).into()));
    fatal.or_else(|| output.status.code().is_none().then_some(ENDED_EARLY))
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

fn checkstyle_all(root: &Path, chunks: &[Vec<String>], rules: &Prepared) -> Result<Linted> {
    let failed = match run_chunks(
        CHECKSTYLE.name,
        chunks,
        |sources| checkstyle(root, sources, rules),
        |sources| checkstyle(root, sources, rules).is_ok(),
    ) {
        Ok(linted) => return Ok(linted),
        Err(error) => error,
    };
    let config = PathBuf::from(&rules.config);
    if !config.is_file() {
        return Err(failed);
    }
    let folder = rules.source.parent().unwrap_or(root);
    let adapted =
        checkstyle_compat::adapt(&config, folder, |config| load_error(root, config, rules))?;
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
        rule: "checkstyle/config".to_owned(),
        severity: Severity::Warn,
        path: path.to_owned(),
        line: left_out.line,
        column: 1,
        end_line: left_out.line,
        end_column: 1,
        message: left_out.message.clone(),
        has_fix: false,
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
            has_fix: false,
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
            let config = std::fs::read_to_string(&rules.config).ok()?;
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
            has_fix: false,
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
                has_fix: false,
                fixes: Vec::new(),
            })
        })
        .collect()
}

fn is_java_only(ruleset: &str) -> bool {
    ruleset == PMD_RULES || std::fs::read_to_string(ruleset).is_ok_and(|text| reads_java(&text))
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

pub(super) fn linter_tool(options: &JavaLint, rules: &Prepared) -> &'static Tool {
    match options.engine {
        Engine::Checkstyle => &CHECKSTYLE,
        Engine::Pmd => pmd_tool(rules),
    }
}

pub(super) fn pmd_tool(rules: &Prepared) -> &'static Tool {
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
    use super::{JavaFormat, Path, attribute, compiler, format_flags, one_ruleset, reads_java};
    use crate::tools::LARGE_FILE;
    use crate::tools::kotlin::Compiler;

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
    fn defaults_keep_every_google_java_format_pass_on() {
        assert_eq!(format_flags(&JavaFormat::default()), Vec::<String>::new());
        let empty: JavaFormat = toml::from_str("").unwrap();
        assert_eq!(format_flags(&empty), Vec::<String>::new());
        let config = crate::config::Config::parse("", Path::new("rasp.toml")).unwrap();
        assert_eq!(format_flags(&config.fmt.java), Vec::<String>::new());
        let set: JavaFormat = toml::from_str("style = \"aosp\"\nsort_imports = false\n").unwrap();
        assert_eq!(format_flags(&set), ["--aosp", "--skip-sorting-imports"]);
    }

    #[test]
    fn a_long_path_does_not_push_the_reason_out() {
        let path = format!("/repo/{}/A.java", "directory/".repeat(60));
        assert_eq!(
            super::named(
                "<stdin>:1:19: error: illegal start of expression\nclass A { int x = ; }\n",
                &path
            ),
            format!("{path}:1:19: error: illegal start of expression")
        );
    }

    #[test]
    fn a_quoted_stdin_is_not_the_name_of_the_file() {
        let told = "<stdin>:2:27: error: illegal start of expression\r\n  String s = \"<stdin>\" + ;\r\n<stdin>:4:2: error: reached end of file while parsing";
        let path = "/repo/A.java";
        assert_eq!(
            super::placed(told, path),
            "/repo/A.java:2:27: error: illegal start of expression\r\n  String s = \"<stdin>\" + ;\r\n/repo/A.java:4:2: error: reached end of file while parsing"
        );
    }

    #[test]
    fn batch_errors_are_attributed_to_their_files() {
        let relative = [
            "a/Two.java".to_owned(),
            "a/b/Bad.java".to_owned(),
            "a/Good.java".to_owned(),
        ];
        let stderr = "a/Two.java:1:33: error: ';' expected\nclass Two { int y = 2 }\n                     ^\na/b/Bad.java:2:11: error: illegal start of expression\n  int x = ;\n          ^\na/b/Bad.java:4:2: error: reached end of file while parsing\n}\n ^\n";
        let errors = attribute(stderr, &relative).unwrap();
        assert_eq!(errors.len(), 2);
        assert_eq!(
            errors.get(&0).map(String::as_str),
            Some(
                "<stdin>:1:33: error: ';' expected\nclass Two { int y = 2 }\n                     ^"
            )
        );
        assert_eq!(
            errors.get(&1).map(String::as_str),
            Some(
                "<stdin>:2:11: error: illegal start of expression\n  int x = ;\n          ^\n<stdin>:4:2: error: reached end of file while parsing\n}\n ^"
            )
        );
        let windows = stderr.replace('\n', "\r\n");
        let errors = attribute(&windows, &relative).unwrap();
        assert_eq!(
            errors.get(&0).map(String::as_str),
            Some(
                "<stdin>:1:33: error: ';' expected\r\nclass Two { int y = 2 }\r\n                     ^"
            )
        );
        assert!(attribute("Exception in thread main\n", &relative).is_none());
        assert!(attribute("", &relative).is_none());
    }
}
