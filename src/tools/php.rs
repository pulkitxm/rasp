use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::{Result, anyhow, bail};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::batches::{self, Results, Source};
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::mirror::{Mirror, Probe};
use super::{Corrected, Crashed, FileFailure, Fixed, Found, run_tool};
use crate::diagnostic::Severity;
use crate::fmt::discover::ConfigError;

pub(crate) static MAGO: Tool = Tool {
    name: "mago",
    version: "1.66.3",
    env: "RASP_MAGO",
    assets: &[
        Asset {
            target: "linux-gnu-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-unknown-linux-gnu.tar.gz",
            sha256: "47cb86b2f31a8503580bd0228b409aee09c269378019a0979fab2987225033c8",
            archive: Archive::TarGz,
            member: "mago-1.66.3-x86_64-unknown-linux-gnu/mago",
        },
        Asset {
            target: "linux-gnu-aarch64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-aarch64-unknown-linux-gnu.tar.gz",
            sha256: "94361da0f3e572a487ed59964168b9131d1c3028e6bfaa915b632655c71a0c2f",
            archive: Archive::TarGz,
            member: "mago-1.66.3-aarch64-unknown-linux-gnu/mago",
        },
        Asset {
            target: "linux-musl-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-unknown-linux-musl.tar.gz",
            sha256: "c70669d844e53373ced08bcfac72a029c630c7beaa9a851bb528c943adc75552",
            archive: Archive::TarGz,
            member: "mago-1.66.3-x86_64-unknown-linux-musl/mago",
        },
        Asset {
            target: "linux-musl-aarch64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-aarch64-unknown-linux-musl.tar.gz",
            sha256: "addd585ecb47770f9922485638484752b7fc783cf43d6688b3a781d41b0d13c1",
            archive: Archive::TarGz,
            member: "mago-1.66.3-aarch64-unknown-linux-musl/mago",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-apple-darwin.tar.gz",
            sha256: "59580a1267bcbcbeca6e5559d1f3ec93c7b762d39a148f9df9ea252e913c7b02",
            archive: Archive::TarGz,
            member: "mago-1.66.3-x86_64-apple-darwin/mago",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-aarch64-apple-darwin.tar.gz",
            sha256: "df0f2a1c655227de7180c3b4d32d6d76552e39fe168976ca5c8d0b3e0dddb7ce",
            archive: Archive::TarGz,
            member: "mago-1.66.3-aarch64-apple-darwin/mago",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-pc-windows-msvc.zip",
            sha256: "1ed2f9ff0eb15a6bf9b35868a9d8a6d45b97c6093e45cafebf57066d3aaf0c02",
            archive: Archive::Zip,
            member: "mago-1.66.3-x86_64-pc-windows-msvc/mago.exe",
        },
    ],
};

pub(crate) fn is_php(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "php")
}

pub(crate) const CONFIG_NAMES: [&str; 8] = [
    "mago.toml",
    "mago.yaml",
    "mago.yml",
    "mago.json",
    "mago.dist.toml",
    "mago.dist.yaml",
    "mago.dist.yml",
    "mago.dist.json",
];

const OLDEST_PHP: &str = "7.4";

fn oldest_allowed(constraint: &str) -> Option<(u32, u32)> {
    let version = Regex::new(r"(<=?|!=)?\s*v?(\d+)(?:\.(\d+))?[\d.*x]*").ok()?;
    constraint
        .split('|')
        .filter(|range| !range.trim().is_empty())
        .map(|range| {
            let found = version
                .captures_iter(range)
                .find(|found| found.get(1).is_none())?;
            let minor = found.get(3).map_or(Ok(0), |minor| minor.as_str().parse());
            Some((found[2].parse().ok()?, minor.ok()?))
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .min()
}

fn project_php(dir: &Path) -> Option<String> {
    dir.ancestors().find_map(|dir| {
        let text = std::fs::read(dir.join("composer.json")).ok()?;
        let manifest: serde_json::Value = serde_json::from_slice(&text).ok()?;
        let (major, minor) = oldest_allowed(manifest.pointer("/require/php")?.as_str()?)?;
        Some(format!("{major}.{minor}"))
    })
}

fn version_args(dir: &Path, fallback: Option<&str>) -> Vec<String> {
    let configured = std::env::var_os("MAGO_PHP_VERSION").is_some()
        || dir
            .ancestors()
            .any(|dir| CONFIG_NAMES.iter().any(|name| dir.join(name).is_file()));
    if configured {
        return Vec::new();
    }
    project_php(dir)
        .or_else(|| fallback.map(str::to_owned))
        .map_or_default(|version| {
            vec![
                format!("--php-version={version}"),
                "--allow-unsupported-php-version".to_owned(),
            ]
        })
}

fn workspace(root: &Path, file: &Path) -> PathBuf {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("mago.toml").is_file() || dir.join("composer.json").is_file())
        .unwrap_or(root)
        .to_path_buf()
}

pub(crate) fn format_identity(files: &[PathBuf]) -> String {
    super::project_formatter::identity(files, |path| {
        format!("{:?}", super::other_setups::php_by_mago(path))
    })
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    super::other_setups::php_by_mago(path)?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let root = dir
        .ancestors()
        .find(|d| d.join("mago.toml").is_file())
        .unwrap_or(dir);
    let mut args = version_args(&std::path::absolute(dir)?, Some(OLDEST_PHP));
    args.extend([
        "fmt".to_owned(),
        "--stdin-input".to_owned(),
        format!("--stdin-filepath={}", path.display()),
    ]);
    let output = run_tool(
        &MAGO,
        &args,
        Some(text),
        Some(root),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        if let Some(error) = config_in(root).and_then(|config| refusal(&output, config)) {
            return Err(error.into());
        }
        bail!("{}", super::reason_from(&output, "ERROR"));
    }
    Ok(String::from_utf8(output.stdout)?)
}

const BAD_CONFIG: i32 = 2;

fn refusal(output: &Output, config: PathBuf) -> Option<ConfigError> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let about_a_file = stderr.lines().any(|line| {
        line.split_once("Failed to parse ")
            .is_some_and(|(_, rest)| !rest.starts_with("configuration file `"))
    });
    (output.status.code() == Some(BAD_CONFIG) && !about_a_file)
        .then(|| ConfigError::new(config, super::reason_from(output, "ERROR")))
}

fn config_in(dir: &Path) -> Option<PathBuf> {
    CONFIG_NAMES
        .iter()
        .map(|name| dir.join(name))
        .find(|config| config.is_file())
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Settings {
    folder: Option<PathBuf>,
    config: Option<PathBuf>,
    version: Vec<String>,
    shared: bool,
}

fn is_same_for_named_files(exclude: &str) -> bool {
    if let Some(name) = exclude.strip_prefix("**/*") {
        return is_php(name) && !name.contains(['/', '\\', '*', '?', '[', '{']);
    }
    exclude.contains('*')
        && exclude.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !exclude.contains([':', '\\'])
        && !exclude.contains("/.")
}

fn allows_shared_runs(config: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(config) else {
        return false;
    };
    if ["workspace", "extends", "extension-hosts", "includes", "\\"]
        .iter()
        .any(|key| text.contains(key))
    {
        return false;
    }
    if !text.contains("excludes") {
        return true;
    }
    let Ok(table) = text.parse::<toml::Table>() else {
        return false;
    };
    let plain = |section: &str| {
        let excludes = table
            .get(section)
            .and_then(|section| section.get("excludes"));
        excludes.is_none_or(|excludes| {
            excludes.as_array().is_some_and(|excludes| {
                excludes
                    .iter()
                    .all(|exclude| exclude.as_str().is_some_and(is_same_for_named_files))
            })
        })
    };
    plain("source") && plain("formatter")
}

const HARMLESS: [&str; 7] = [
    "MAGO_PHP_VERSION",
    "MAGO_ALLOW_UNSUPPORTED_PHP_VERSION",
    "MAGO_NO_VERSION_CHECK",
    "MAGO_EDITOR_URL",
    "MAGO_THREADS",
    "MAGO_STACK_SIZE",
    "MAGO_LOG",
];

fn is_set_up_by_the_environment() -> bool {
    std::env::vars_os().any(|(name, _)| {
        name.to_str()
            .is_some_and(|name| name.starts_with("MAGO_") && !HARMLESS.contains(&name))
    })
}

pub(crate) fn has_a_base(config: &Path, text: &[u8]) -> bool {
    config
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| CONFIG_NAMES.contains(&name))
        && memchr::memmem::find(text, b"extends").is_some()
}

pub(crate) fn user_configs() -> Vec<PathBuf> {
    let home = std::env::home_dir();
    let folders = [
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        home.as_ref().map(|home| home.join(".config")),
        home,
    ];
    folders
        .iter()
        .flatten()
        .filter_map(|dir| config_in(dir))
        .collect()
}

fn settings(dir: &Path, users: &[PathBuf]) -> Result<Settings> {
    let dir = std::path::absolute(dir)?;
    let root = dir
        .ancestors()
        .find(|dir| dir.join("mago.toml").is_file())
        .unwrap_or(&dir);
    let config = config_in(root);
    let per_folder = config.is_some() || !users.is_empty();
    Ok(Settings {
        folder: per_folder.then(|| root.to_path_buf()),
        shared: !is_set_up_by_the_environment()
            && config
                .iter()
                .chain(users)
                .all(|config| allows_shared_runs(config)),
        config,
        version: version_args(&dir, Some(OLDEST_PHP)),
    })
}

const MOST_SOURCES: usize = if cfg!(windows) { 128 } else { 256 };

pub(crate) fn format_all(files: &[Source<'_>]) -> Result<Results> {
    let users = user_configs();
    let mut folders: HashMap<&Path, usize> = HashMap::new();
    let mut groups: BTreeMap<Settings, usize> = BTreeMap::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut results: Results = files
        .iter()
        .map(|(path, text)| {
            if !text.is_empty() {
                super::other_setups::php_by_mago(path)?;
            }
            Ok((*text).to_owned())
        })
        .collect();
    let wanted: Vec<bool> = files
        .iter()
        .zip(&results)
        .map(|((_, text), result)| !text.is_empty() && result.is_ok())
        .collect();
    let wanted = files.iter().enumerate().zip(wanted);
    for (index, (path, _)) in wanted.filter_map(|(file, is_wanted)| is_wanted.then_some(file)) {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let group = if let Some(group) = folders.get(dir) {
            *group
        } else {
            let next = members.len();
            let group = *groups.entry(settings(dir, &users)?).or_insert(next);
            if group == next {
                members.push(Vec::new());
            }
            _ = folders.insert(dir, group);
            group
        };
        if let Some(group) = members.get_mut(group) {
            group.push(index);
        }
    }
    let groups: Vec<(Settings, usize)> = groups.into_iter().collect();
    let formatted: Vec<(usize, Result<String>)> = groups
        .par_iter()
        .filter_map(|(settings, group)| Some((settings, members.get(*group)?)))
        .flat_map_iter(|(settings, members)| {
            let sources: Vec<Source<'_>> = members
                .iter()
                .filter_map(|index| files.get(*index).copied())
                .collect();
            let formatted = batches::format(
                &sources,
                if settings.shared { MOST_SOURCES } else { 1 },
                &|files| format_together(files, settings),
                &format,
            );
            members.iter().copied().zip(formatted)
        })
        .collect();
    for (index, result) in formatted {
        if let Some(slot) = results.get_mut(index) {
            *slot = result;
        }
    }
    Ok(results)
}

fn format_together(files: &[Source<'_>], settings: &Settings) -> Result<Option<Results>> {
    let mirror = Mirror::new(files)?;
    let workspace = match &settings.folder {
        Some(folder) => mirror.place(folder)?,
        None => mirror.cwd(),
    };
    let mut names = Vec::with_capacity(files.len());
    for target in &mirror.targets {
        let target = mirror.root().join(target);
        let Some(name) = target.strip_prefix(&workspace)?.to_str() else {
            return Ok(None);
        };
        names.push(name.to_owned());
    }
    let mut args = settings.version.clone();
    args.push(format!("--workspace={}", workspace.display()));
    if let Some(config) = &settings.config {
        args.push(format!("--config={}", config.display()));
    }
    args.push("fmt".to_owned());
    args.extend(names.iter().map(|name| format!("./{name}")));
    let probe = Probe::new(&workspace, "rasp-probe.php", "<?php\necho   1;\n")?;
    args.push("./rasp-probe.php".to_owned());
    let limits = crate::child::Limits::per_batch(files.len());
    let output = run_tool(&MAGO, &args, None, Some(&workspace), limits)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if let Some(config) = &settings.config
        && let Some(error) = refusal(&output, config.clone())
    {
        return Ok(Some(
            files.iter().map(|_| Err(error.clone().into())).collect(),
        ));
    }
    let Some(failed) = failures(&stderr).filter(|_| probe.was_formatted()) else {
        return Ok(None);
    };
    if output.status.success() != failed.is_empty() {
        return Ok(None);
    }
    let failed: HashMap<String, &str> = failed.into_iter().collect();
    let names: Vec<String> = names.iter().map(|name| name.replace('\\', "/")).collect();
    if names
        .iter()
        .filter(|name| failed.contains_key(*name))
        .count()
        != failed.len()
    {
        return Ok(None);
    }
    let results = files
        .par_iter()
        .zip(&names)
        .zip(&mirror.targets)
        .map(|(((path, _), name), target)| {
            failed.get(name).map_or_else(
                || mirror.read(target),
                |reason| {
                    let shown = settings
                        .folder
                        .as_deref()
                        .and_then(|folder| path.strip_prefix(folder).ok())
                        .or_else(|| path.file_name().map(Path::new))
                        .unwrap_or(path);
                    Err(anyhow!(
                        "ERROR Failed to parse {}: {reason}",
                        shown.display()
                    ))
                },
            )
        })
        .collect();
    Ok(Some(results))
}

const UNPARSED: &str = "Failed to parse file '";

fn failures(stderr: &str) -> Option<Vec<(String, &str)>> {
    stderr
        .lines()
        .filter(|line| line.contains("ERROR") || line.contains("will be skipped"))
        .map(|line| {
            let (name, reason) = line.split_once(UNPARSED)?.1.split_once("': ")?;
            Some((name.replace('\\', "/"), reason))
        })
        .collect()
}

#[derive(Deserialize)]
struct Report {
    issues: Vec<Issue>,
}

#[derive(Deserialize)]
struct Issue {
    level: String,
    code: String,
    message: String,
    annotations: Vec<Annotation>,
}

impl Issue {
    fn needs_newer_php(&self) -> bool {
        self.code == "semantics" && self.message.contains("available in PHP")
    }
}

#[derive(Deserialize)]
struct Annotation {
    kind: String,
    span: Span,
}

#[derive(Deserialize)]
struct Span {
    file_id: FileId,
    start: Position,
    end: Position,
}

#[derive(Deserialize)]
struct FileId {
    path: PathBuf,
}

#[derive(Deserialize)]
struct Position {
    line: usize,
    column: usize,
}

fn grouped(root: &Path, files: &[PathBuf]) -> BTreeMap<PathBuf, Vec<String>> {
    let mut groups: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for file in files {
        let dir = workspace(root, file);
        let rel = crate::engine::relative(&dir, file);
        groups.entry(dir).or_default().push(rel);
    }
    groups
}

#[derive(Deserialize)]
struct Rule {
    code: String,
}

const SAFE_FIXES: [&str; 20] = [
    "array-style",
    "braced-string-interpolation",
    "combine-consecutive-issets",
    "deprecated-cast",
    "deprecated-switch-semicolon",
    "explicit-nullable-param",
    "explicit-octal",
    "lowercase-type-hint",
    "no-hash-emoji",
    "no-noop",
    "no-redundant-binary-string-prefix",
    "no-redundant-final",
    "no-redundant-isset",
    "no-redundant-parentheses",
    "no-redundant-readonly",
    "no-redundant-use",
    "no-self-assignment",
    "no-trailing-space",
    "readable-literal",
    "sensitive-parameter",
];

fn fixed_rules(dir: &Path, version: &[String]) -> Result<Vec<String>> {
    let mut args = version.to_vec();
    args.extend(["lint", "--list-rules", "--json"].map(str::to_owned));
    let output = run_tool(
        &MAGO,
        &args,
        None,
        Some(dir),
        crate::child::Limits::per_file(1),
    )?;
    let Ok(rules) = serde_json::from_slice::<Vec<Rule>>(&output.stdout) else {
        bail!("mago lint --list-rules failed: {}", super::reason(&output));
    };
    Ok(rules
        .into_iter()
        .map(|rule| rule.code)
        .filter(|code| SAFE_FIXES.contains(&code.as_str()))
        .collect())
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut fixed = Fixed::default();
    for (dir, paths) in grouped(root, files) {
        if let Err(error) = fix_group(&dir, &paths, &mut fixed) {
            fixed.fail(error);
        }
    }
    fixed
}

type Texts = BTreeMap<PathBuf, (PathBuf, Vec<u8>)>;

fn fix_group(dir: &Path, paths: &[String], fixed: &mut Fixed) -> Result<()> {
    let version = version_args(&std::path::absolute(dir)?, Some(OLDEST_PHP));
    let rules = fixed_rules(dir, &version)?;
    if rules.is_empty() {
        return Ok(());
    }
    for chunk in paths.chunks(256) {
        let mut args = version.clone();
        args.extend([
            "lint".to_owned(),
            "--reporting-format".to_owned(),
            "json".to_owned(),
            "--only".to_owned(),
            rules.join(","),
        ]);
        args.extend(chunk.iter().map(|rel| super::argument(rel)));
        let texts: Texts = chunk
            .iter()
            .filter_map(|file| {
                let path = dir.join(file);
                let text = std::fs::read(&path).ok()?;
                Some((std::fs::canonicalize(&path).ok()?, (path, text)))
            })
            .collect();
        let limits = crate::child::Limits::per_file(chunk.len());
        let output = run_tool(&MAGO, &args, None, Some(dir), limits)?;
        if output.status.success() && output.stdout.trim_ascii().is_empty() {
            continue;
        }
        let Ok(offered) = serde_json::from_slice(&output.stdout) else {
            bail!("mago lint failed: {}", super::reason(&output));
        };
        let offers = corrected(offered, texts);
        let broken = unparsed(&offers)?;
        let mut sound = Vec::with_capacity(offers.len());
        for (index, fix) in offers.into_iter().enumerate() {
            if broken.contains(&index) {
                let path = crate::engine::relative(dir, &fix.path);
                fixed.fail(anyhow::anyhow!(
                    "the fixes of mago would break {path}, so it was left alone"
                ));
            } else {
                sound.push(fix);
            }
        }
        fixed.save(sound);
    }
    Ok(())
}

fn unparsed(offers: &[Corrected]) -> Result<BTreeSet<usize>> {
    if offers.is_empty() {
        return Ok(BTreeSet::new());
    }
    let dir = crate::child::private_temp_folder()?;
    for (index, fix) in offers.iter().enumerate() {
        std::fs::write(dir.path().join(format!("{index}.php")), &fix.after)?;
    }
    let args = ["lint", "--semantics", "--reporting-format", "json", "."].map(str::to_owned);
    let limits = crate::child::Limits::per_file(offers.len());
    let output = run_tool(&MAGO, &args, None, Some(dir.path()), limits)?;
    if output.status.success() && output.stdout.trim_ascii().is_empty() {
        return Ok(BTreeSet::new());
    }
    let Ok(report) = serde_json::from_slice::<Report>(&output.stdout) else {
        bail!("mago lint failed: {}", super::reason(&output));
    };
    Ok(report
        .issues
        .iter()
        .filter(|issue| UNREADABLE.contains(&issue.code.as_str()))
        .flat_map(|issue| &issue.annotations)
        .filter_map(|found| found.span.file_id.path.file_stem()?.to_str()?.parse().ok())
        .collect())
}

const UNREADABLE: [&str; 2] = ["parse", "syntax"];

#[derive(Deserialize)]
struct Offered {
    issues: Vec<OfferedFix>,
}

#[derive(Deserialize)]
struct OfferedFix {
    #[serde(default)]
    code: String,
    #[serde(default)]
    annotations: Vec<Annotation>,
    #[serde(default)]
    edits: Vec<(EditedFile, Vec<Edit>)>,
}

#[derive(Deserialize)]
struct EditedFile {
    path: PathBuf,
    size: usize,
}

#[derive(Deserialize)]
struct Edit {
    range: std::ops::Range<usize>,
    new_text: Vec<u8>,
    safety: String,
}

const fn collide(one: &std::ops::Range<usize>, other: &std::ops::Range<usize>) -> bool {
    let overlap = one.start < other.end && other.start < one.end;
    let same_place = one.start == other.start && one.end == one.start && other.end == other.start;
    overlap || same_place
}

fn accept(chosen: &mut Vec<Edit>, text: &[u8], offered: Vec<Edit>) {
    let free = |(index, edit): (usize, &Edit)| {
        edit.safety == "safe"
            && text.get(edit.range.clone()).is_some()
            && !chosen
                .iter()
                .chain(offered.iter().take(index))
                .any(|other| collide(&edit.range, &other.range))
    };
    if offered.iter().enumerate().all(free) {
        chosen.extend(offered);
    }
}

fn corrected(offered: Offered, texts: Texts) -> Vec<Corrected> {
    let unparsed: BTreeSet<PathBuf> = offered
        .issues
        .iter()
        .filter(|issue| UNREADABLE.contains(&issue.code.as_str()))
        .flat_map(|issue| &issue.annotations)
        .filter_map(|found| std::fs::canonicalize(&found.span.file_id.path).ok())
        .collect();
    let mut chosen: HashMap<PathBuf, Vec<Edit>> = HashMap::new();
    for (source, edits) in offered.issues.into_iter().flat_map(|issue| issue.edits) {
        let Ok(path) = std::fs::canonicalize(&source.path) else {
            continue;
        };
        if let Some((_, text)) = texts.get(&path).filter(|_| !unparsed.contains(&path))
            && text.len() == source.size
        {
            accept(chosen.entry(path).or_default(), text, edits);
        }
    }
    texts
        .into_iter()
        .filter_map(|(found, (path, before))| {
            let mut edits = chosen.remove(&found)?;
            edits.sort_by_key(|edit| std::cmp::Reverse((edit.range.start, edit.range.end)));
            let mut after = before.clone();
            for edit in edits {
                drop(after.splice(edit.range, edit.new_text));
            }
            Some(Corrected {
                path,
                before,
                after,
            })
        })
        .collect()
}

const MOST_LINTED: usize = 2048;

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let runs: Vec<(PathBuf, Vec<String>, Result<Linted>)> = grouped(root, files)
        .into_par_iter()
        .map(|(dir, names)| {
            let linted = lint_folder(root, &dir, names.clone());
            (dir, names, linted)
        })
        .collect();
    let is_only_one = runs.len() == 1;
    let mut linted = Linted::default();
    for (dir, names, run) in runs {
        match run {
            Ok(run) => {
                linted.found.extend(run.found);
                linted.failed.extend(run.failed);
            }
            Err(error) if is_only_one || error.is::<super::managed::NotInstalled>() => {
                return Err(error);
            }
            Err(error) => {
                let folder = crate::engine::relative(root, &dir);
                let files = names
                    .iter()
                    .map(|name| crate::engine::relative(root, &dir.join(name)));
                linted.unlinted.extend(files);
                linted.failed.push(FileFailure {
                    tool: MAGO.name,
                    path: if folder.is_empty() {
                        "the project".to_owned()
                    } else {
                        folder
                    },
                    reason: format!("{error:#}"),
                });
            }
        }
    }
    Ok(linted)
}

fn lint_folder(root: &Path, dir: &Path, names: Vec<String>) -> Result<Linted> {
    let version = version_args(&std::path::absolute(dir)?, None);
    let chunks = batches::within_args(names, MOST_LINTED);
    let mut linted = super::lint_chunks(MAGO.name, 1, chunks, |names| {
        check(root, dir, &version, names)
    })?;
    for failed in &mut linted.failed {
        failed.path = crate::engine::relative(root, &dir.join(&failed.path));
    }
    Ok(linted)
}

fn check(root: &Path, dir: &Path, version: &[String], names: &[String]) -> Result<Vec<Found>> {
    let mut args = version.to_vec();
    args.extend(["lint", "--reporting-format", "json"].map(str::to_owned));
    args.extend(names.iter().map(|name| super::argument(name)));
    let limits = crate::child::Limits::per_batch(names.len());
    let output = run_tool(&MAGO, &args, None, Some(dir), limits)?;
    if output.status.code().is_none() {
        return Err(Crashed(super::reason(&output)).into());
    }
    if output.status.success() && output.stdout.trim_ascii().is_empty() {
        return Ok(Vec::new());
    }
    let report: Report = super::report("mago lint", &output)?;
    let mut found = Vec::new();
    for issue in report.issues {
        if !version.is_empty() && issue.needs_newer_php() {
            continue;
        }
        let Some(annotation) = issue
            .annotations
            .iter()
            .find(|a| a.kind == "Primary")
            .or_else(|| issue.annotations.first())
        else {
            continue;
        };
        let span = &annotation.span;
        found.push(Found {
            rule: format!("mago/{}", issue.code),
            severity: if matches!(issue.level.as_str(), "Error" | "Warning") {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: crate::engine::relative(
                root,
                &crate::engine::without_parents(&dir.join(&span.file_id.path))
                    .components()
                    .collect::<PathBuf>(),
            ),
            line: span.start.line,
            column: span.start.column,
            end_line: span.end.line,
            end_column: span.end.column,
            message: issue.message,
            fixes: Vec::new(),
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{Edit, accept, is_same_for_named_files, oldest_allowed};

    #[test]
    fn only_globs_that_mean_the_same_for_a_named_file_allow_shared_runs() {
        for shared in ["cache/**", "lib/*.php", "**/*Test.php", "a/**/b/*", "g*"] {
            assert!(is_same_for_named_files(shared), "{shared}");
        }
        for alone in [
            "gen",
            "gen/",
            "gen/a.php",
            "./gen/**",
            "/srv/gen/**",
            "C:/gen/**",
            "**/tmp/**",
            "**/*",
            "**/t*",
            "**/.*",
            "*/tmp/*",
            "src/../gen/*",
            "**/project/gen/*.php",
            "**/gen",
            "../gen/**",
            "**",
            "*.php",
            "**/**",
        ] {
            assert!(!is_same_for_named_files(alone), "{alone}");
        }
    }

    fn fix(start: usize, end: usize) -> Edit {
        Edit {
            range: start..end,
            new_text: b"x".to_vec(),
            safety: "safe".to_owned(),
        }
    }

    #[test]
    fn a_fix_is_taken_whole_or_not_at_all() {
        let text = b"a \xe9 texts";
        let mut chosen = Vec::new();
        accept(&mut chosen, text, vec![fix(0, 1), fix(5, 7)]);
        assert_eq!(chosen.len(), 2);
        for refused in [
            vec![fix(8, 9), fix(6, 8)],
            vec![Edit {
                safety: "potentiallyunsafe".to_owned(),
                ..fix(1, 2)
            }],
            vec![fix(1, 2), fix(8, 90)],
            vec![fix(8, 9), fix(8, 9)],
        ] {
            accept(&mut chosen, text, refused);
            assert_eq!(chosen.len(), 2);
        }
        accept(&mut chosen, text, vec![fix(1, 1), fix(7, 8)]);
        assert_eq!(chosen.len(), 4);
        accept(&mut chosen, text, vec![fix(1, 1)]);
        assert_eq!(chosen.len(), 4);
    }

    #[test]
    fn composer_constraints_give_the_oldest_php() {
        for (constraint, oldest) in [
            ("^8.1", Some((8, 1))),
            (">=7.4", Some((7, 4))),
            (">= 7.2.5", Some((7, 2))),
            ("~8.3.0", Some((8, 3))),
            ("8.*", Some((8, 0))),
            ("8.4.*", Some((8, 4))),
            ("^8", Some((8, 0))),
            ("^8.0 || ^7.4", Some((7, 4))),
            ("^5.6|^7.0", Some((5, 6))),
            ("<8.5.1, >=8.2", Some((8, 2))),
            ("!=8.0.2 >=8.0", Some((8, 0))),
            ("7.3 - 8.4", Some((7, 3))),
            ("<9", None),
            ("*", None),
            ("^8.2 || *", None),
        ] {
            assert_eq!(oldest_allowed(constraint), oldest, "{constraint}");
        }
    }
}
