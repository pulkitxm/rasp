use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use super::batches;
use super::kotlin_tokens::{accessor_semicolons, empty_else_branches};
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::mirror::Mirror;
use super::{Corrected, Crashed, Fixed, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;

const KTLINT_URL: &str = "https://github.com/pinterest/ktlint/releases/download/2.0.0/ktlint";
const KTLINT_SHA256: &str = "863fb449dff3d682a28eef9d00efec86e7da80228a413a11d235eda7472478e5";

pub(crate) static KTLINT: Tool = Tool {
    name: "ktlint",
    version: "2.0.0",
    env: "RASP_KTLINT",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: KTLINT_URL,
            sha256: KTLINT_SHA256,
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-aarch64",
            url: KTLINT_URL,
            sha256: KTLINT_SHA256,
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-x86_64",
            url: KTLINT_URL,
            sha256: KTLINT_SHA256,
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: KTLINT_URL,
            sha256: KTLINT_SHA256,
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: KTLINT_URL,
            sha256: KTLINT_SHA256,
            archive: Archive::Raw,
            member: "",
        },
    ],
};

pub(crate) fn is_kotlin(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext == "kt" || ext == "kts")
}

fn found_java() -> Option<&'static (PathBuf, Option<String>)> {
    static FOUND: OnceLock<Option<(PathBuf, Option<String>)>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let name = if cfg!(windows) { "java.exe" } else { "java" };
            if let Some(java) = crate::variables::path("RASP_JAVA") {
                let shown = java.display().to_string();
                let found = with_version(java);
                if found.is_none() {
                    super::install::say_once(&format!(
                        "RASP_JAVA is {shown}, which does not run as Java"
                    ));
                }
                return found;
            }
            let home = crate::variables::path("JAVA_HOME").map(|home| home.join("bin").join(name));
            let on_path: Vec<PathBuf> = std::env::var_os("PATH").map_or_default(|path| {
                std::env::split_paths(&path)
                    .map(|dir| dir.join(name))
                    .collect()
            });
            let installed = home
                .into_iter()
                .chain(on_path)
                .filter(|path| path.is_file());
            installed.into_iter().find_map(with_version)
        })
        .as_ref()
}

pub(crate) fn java() -> Option<&'static PathBuf> {
    found_java().map(|(path, _)| path)
}

pub(super) fn java_version() -> Option<&'static str> {
    found_java().and_then(|(_, version)| version.as_deref())
}

fn with_version(java: PathBuf) -> Option<(PathBuf, Option<String>)> {
    let mut command = Command::new(&java);
    _ = command.arg("-version");
    let version = match crate::child::output(&mut command, None, Limits::per_file(1)) {
        Ok(output) if output.status.success() => {
            Some(without_logs(&String::from_utf8_lossy(&output.stderr)))
        }
        Err(error) if error.is::<crate::child::Stopped>() => None,
        _ => return None,
    };
    Some((java, version))
}

fn without_logs(text: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with('['))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn java_locale() -> Option<String> {
    let mut command = Command::new(java()?);
    _ = command.args(["-XshowSettings:locale", "-version"]);
    let output = crate::child::output(&mut command, None, Limits::per_file(1))
        .ok()
        .filter(|output| output.status.success())?;
    Some(default_locale(&String::from_utf8_lossy(&output.stderr)))
}

fn default_locale(settings: &str) -> String {
    settings
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("default ") && line.contains("locale"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn available() -> bool {
    java().is_some()
}

const JVM_LOGS_TO_STDERR: [&str; 2] = ["-Xlog:disable", "-Xlog:all=warning:stderr"];

const SAME_EVERYWHERE: [&str; 4] = [
    "-Duser.language=en",
    "-Dfile.encoding=UTF-8",
    "-Dstdout.encoding=UTF-8",
    "-Dstderr.encoding=UTF-8",
];

const UTF_8_LOCALE: &str = "/usr/lib/locale/C.utf8";

pub(crate) const JVM_OPTIONS: [&str; 3] =
    ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"];

const FILES_IN_A_SHORT_RUN: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compiler {
    Quick,
    Full,
}

fn flags_for(
    compiler: Compiler,
    options: impl IntoIterator<Item = std::ffi::OsString>,
) -> Vec<&'static str> {
    let options: Vec<_> = options
        .into_iter()
        .map(|options| options.to_string_lossy().into_owned())
        .collect();
    let elsewhere = ["@", "Flags=", "VMOptionsFile"];
    if options
        .iter()
        .any(|options| elsewhere.iter().any(|file| options.contains(file)))
    {
        return Vec::new();
    }
    let mut flags = vec!["-XX:+UseSerialGC", "-Xss4m"];
    if compiler == Compiler::Quick {
        flags.push("-XX:TieredStopAtLevel=1");
    }
    for options in options {
        flags.retain(|flag| match *flag {
            "-XX:+UseSerialGC" => !options.contains("GC"),
            "-Xss4m" => !["-Xss", "ThreadStackSize"]
                .iter()
                .any(|stack| options.contains(stack)),
            _ => !options.contains("Tiered"),
        });
    }
    flags
}

pub(crate) fn jvm(java: &Path, compiler: Compiler) -> Command {
    let options = JVM_OPTIONS.iter().filter_map(std::env::var_os);
    let mut command = Command::new(java);
    _ = command
        .args(JVM_LOGS_TO_STDERR)
        .args(SAME_EVERYWHERE)
        .args(flags_for(compiler, options));
    if let Some(mut options) = std::env::var_os("_JAVA_OPTIONS") {
        options.push(" ");
        options.push(SAME_EVERYWHERE.join(" "));
        _ = command.env("_JAVA_OPTIONS", options);
    }
    if cfg!(target_os = "linux") && (Path::new(UTF_8_LOCALE).is_dir() || !names_utf8_locale()) {
        _ = command.env("LC_ALL", "C.UTF-8");
    }
    command
}

fn names_utf8_locale() -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(std::env::var_os)
        .find(|value| !value.is_empty())
        .is_some_and(|value| {
            let name = value.to_string_lossy().to_ascii_lowercase();
            name.contains("utf-8") || name.contains("utf8")
        })
}

fn ktlint(args: &[String], stdin: Option<&str>, dir: &Path, limits: Limits) -> Result<Output> {
    let java = java().context("ktlint needs Java; install a JDK or set JAVA_HOME or RASP_JAVA")?;
    let jar = KTLINT.binary()?;
    let files = args.iter().filter(|arg| !arg.starts_with('-')).count();
    let compiler = if files > FILES_IN_A_SHORT_RUN {
        Compiler::Full
    } else {
        Compiler::Quick
    };
    let mut command = jvm(java, compiler);
    _ = command.arg("-jar").arg(&jar).args(args).current_dir(dir);
    crate::child::output(&mut command, stdin, limits)
        .map_err(|error| crate::child::blame(error, "ktlint", java))
}

fn failure(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| !line.contains(" INFO ") && !line.contains(" WARN "))
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        super::reason(output)
    } else {
        super::message::message(&text)
    }
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    super::project_formatter::kotlin_by_ktlint(path)?;
    if COMMENT_BEFORE_HANDLER.is_match(text) {
        return format_alone(path, text);
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let args = [
        "--stdin".to_owned(),
        "--format".to_owned(),
        format!("--stdin-path={}", path.display()),
        "--log-level=error".to_owned(),
    ];
    let output = ktlint(&args, Some(text), dir, Limits::per_file(1))?;
    if output.stdout.is_empty() && !output.status.success() {
        bail!("ktlint failed on {}: {}", path.display(), failure(&output));
    }
    let formatted = without_split_semicolons(path, text, &String::from_utf8(output.stdout)?)?;
    if keeps_bars(text, &formatted) {
        return Ok(formatted);
    }
    format_alone(path, text)
}

fn format_alone(path: &Path, text: &str) -> Result<String> {
    format_all(&[(path, text)])?
        .pop()
        .context("ktlint formatted no file")?
}

fn keeps_bars(before: &str, after: &str) -> bool {
    before.matches('|').count() == after.matches('|').count()
}

fn without_split_semicolons(path: &Path, before: &str, after: &str) -> Result<String> {
    if !before.contains(';') {
        return Ok(after.to_owned());
    }
    if empty_else_branches(before) != empty_else_branches(after) {
        bail!(
            "ktlint would remove the `;` that ends an empty `else` in {}",
            path.display()
        );
    }
    let written = accessor_semicolons(before);
    if written.iter().all(|semicolon| semicolon.split) {
        return Ok(after.to_owned());
    }
    if written.iter().any(|semicolon| semicolon.split) {
        bail!("ktlint would break an accessor in {}", path.display());
    }
    let mut kept = String::with_capacity(after.len());
    let mut copied = 0;
    for semicolon in accessor_semicolons(after) {
        if semicolon.split {
            let code = after.get(copied..semicolon.start).unwrap_or_default();
            kept.push_str(code.trim_end_matches([' ', '\t']));
            copied = semicolon.start + 1;
        }
    }
    kept.push_str(after.get(copied..).unwrap_or_default());
    Ok(kept)
}

const FILES_PER_RUN: std::ops::RangeInclusive<usize> = 32..=256;

const FILES_IN_THE_ONLY_RUN: usize = 256;

fn files_per_run(files: usize, at_once: usize) -> usize {
    if at_once < 2 {
        return FILES_IN_THE_ONLY_RUN;
    }
    files
        .div_ceil(at_once)
        .clamp(*FILES_PER_RUN.start(), *FILES_PER_RUN.end())
}

fn runs_at_once() -> usize {
    std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(crate::child::fitting_at_once("java"))
}

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Result<Vec<Result<String>>> {
    super::format_groups(
        files,
        files_per_run(files.len(), runs_at_once()),
        |path| Ok(super::project_formatter::kotlin_by_ktlint(path)?),
        |files, ()| format_all_with_ktlint(files),
    )
}

static COMMENT_BEFORE_HANDLER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is a constant")]
    regex::Regex::new(r"(?://[^\n]*\n|\*/)\s*(?:catch|finally)\b").expect("the pattern compiles")
});

const WHEN_BRACES: &str = "when-entry-bracing";

const TRY_SPACING: &str = "try-catch-finally-spacing";

fn format_all_with_ktlint(files: &[(&Path, &str)]) -> Result<Vec<Result<String>>> {
    let (commented, plain): (Vec<_>, Vec<_>) = files
        .iter()
        .copied()
        .enumerate()
        .partition(|(_, (_, text))| COMMENT_BEFORE_HANDLER.is_match(text));
    let mut results = Vec::with_capacity(files.len());
    for (members, disabled) in [(plain, &[][..]), (commented, &[TRY_SPACING][..])] {
        if members.is_empty() {
            continue;
        }
        let (places, sources): (Vec<usize>, Vec<(&Path, &str)>) = members.into_iter().unzip();
        results.extend(
            places
                .into_iter()
                .zip(format_keeping_bars(&sources, disabled)?),
        );
    }
    results.sort_unstable_by_key(|(place, _)| *place);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

fn format_keeping_bars(files: &[(&Path, &str)], disabled: &[&str]) -> Result<Vec<Result<String>>> {
    let mut results = format_mirrored(files, disabled)?;
    let damaged: Vec<usize> = files
        .iter()
        .zip(&results)
        .enumerate()
        .filter(|(_, ((_, text), result))| {
            result
                .as_ref()
                .is_ok_and(|formatted| !keeps_bars(text, formatted))
        })
        .map(|(index, _)| index)
        .collect();
    if damaged.is_empty() {
        return Ok(results);
    }
    let sources: Vec<_> = damaged
        .iter()
        .filter_map(|index| files.get(*index).copied())
        .collect();
    let unbraced = format_mirrored(&sources, &[disabled, &[WHEN_BRACES]].concat())?;
    let retried: Vec<_> = sources
        .iter()
        .zip(&unbraced)
        .map(|((path, text), result)| (*path, result.as_deref().unwrap_or(text)))
        .collect();
    let braced = format_mirrored(&retried, disabled)?;
    for (((index, (path, text)), unbraced), braced) in
        damaged.into_iter().zip(sources).zip(unbraced).zip(braced)
    {
        if let Some(slot) = results.get_mut(index) {
            *slot = unbraced.and_then(|unbraced| {
                if !keeps_bars(text, &unbraced) {
                    bail!("ktlint would remove text from {}", path.display());
                }
                Ok(braced
                    .ok()
                    .filter(|braced| keeps_bars(text, braced))
                    .unwrap_or(unbraced))
            });
        }
    }
    Ok(results)
}

fn format_mirrored(files: &[(&Path, &str)], disabled: &[&str]) -> Result<Vec<Result<String>>> {
    let mirror = Mirror::new(files)?;
    mirror.editorconfigs(files)?;
    if !disabled.is_empty() {
        let rules: String = disabled
            .iter()
            .flat_map(|rule| ["ktlint_standard_", rule, " = disabled\n"])
            .collect();
        let settings = format!("\n[*.{{kt,kts}}]\n{rules}");
        let folders: BTreeSet<_> = mirror.targets.iter().filter_map(|t| t.parent()).collect();
        for folder in folders {
            mirror.append(&folder.join(".editorconfig"), &settings)?;
        }
    }
    let cwd = mirror.cwd();
    let reports = mirror
        .batches()
        .into_iter()
        .map(|range| format_chunk(&cwd, mirror.relative.get(range).unwrap_or_default()))
        .collect::<Result<Vec<_>>>()?;
    let roots = [mirror.root().to_path_buf(), mirror.root().canonicalize()?];
    let mut invalid = HashMap::new();
    for report in reports.into_iter().flatten() {
        let reported = Path::new(&report.file);
        let target = roots
            .iter()
            .find_map(|root| reported.strip_prefix(root).ok())
            .map_or_else(|| mirror.common.join(reported), Path::to_path_buf);
        if let Some(error) = report
            .errors
            .into_iter()
            .find(|error| error.rule.is_empty())
        {
            drop(invalid.insert(target, error));
        }
    }
    Ok(files
        .iter()
        .zip(&mirror.targets)
        .map(|((path, text), target)| {
            if let Some(error) = invalid.get(target) {
                bail!(
                    "ktlint failed on {}: {}:{}: {}",
                    path.display(),
                    error.line,
                    error.column,
                    error.message
                );
            }
            without_split_semicolons(path, text, &mirror.read(target)?)
        })
        .collect())
}

fn format_chunk(cwd: &Path, chunk: &[String]) -> Result<Vec<Report>> {
    let mut args = vec!["--format".to_owned()];
    args.extend(chunk.iter().cloned());
    lint_reports(args, cwd, Limits::per_batch(chunk.len()))
}

fn lint_reports(rest: Vec<String>, cwd: &Path, limits: Limits) -> Result<Vec<Report>> {
    let dir = tempfile::tempdir()?;
    let report = dir.path().join("ktlint.json");
    let mut args = vec![
        format!("--reporter=json,output={}", report.display()),
        "--log-level=error".to_owned(),
    ];
    args.extend(rest);
    let output = ktlint(&args, None, cwd, limits)?;
    let out_of_memory = String::from_utf8_lossy(&output.stderr).contains("OutOfMemoryError");
    if out_of_memory || output.status.code().is_none() {
        return Err(Crashed(failure(&output)).into());
    }
    let text = std::fs::read_to_string(&report).unwrap_or_default();
    if text.trim().is_empty() {
        if output.status.success() {
            bail!("ktlint failed: it printed no report");
        }
        bail!("ktlint failed: {}", failure(&output));
    }
    let mut reports: Vec<Report> =
        serde_json::from_str(&text).context("ktlint failed: its report cannot be read")?;
    let is_silent = reports.iter().all(|report| report.errors.is_empty());
    if is_silent && !output.status.success() && !args.iter().any(|arg| arg == "--format") {
        bail!("ktlint failed: {}", failure(&output));
    }
    let errors = reports.iter_mut().flat_map(|report| &mut report.errors);
    for error in errors.filter(|error| error.rule.is_empty()) {
        error.message = super::message::message(&error.message);
    }
    Ok(reports)
}

#[derive(Debug, Deserialize)]
struct Report {
    file: String,
    errors: Vec<Error>,
}

#[derive(Debug, Deserialize)]
struct Error {
    line: usize,
    column: usize,
    message: String,
    rule: String,
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    corrected(root, files).unwrap_or_else(Fixed::from)
}

fn correctable(root: &Path, files: &[PathBuf]) -> HashMap<String, usize> {
    let mut problems = HashMap::new();
    if files.is_empty() {
        return problems;
    }
    let found = lint(root, files).map_or_else(|_| Vec::new(), |linted| linted.found);
    for item in found.into_iter().filter(|item| item.has_fix) {
        *problems.entry(item.path).or_default() += 1;
    }
    problems
}

fn corrected(root: &Path, files: &[PathBuf]) -> Result<Fixed> {
    let mut fixed = Fixed::default();
    if !available() {
        return Ok(fixed);
    }
    let texts: Vec<_> = files
        .iter()
        .filter_map(|file| Some((file.as_path(), std::fs::read_to_string(file).ok()?)))
        .collect();
    let sources: Vec<_> = texts
        .iter()
        .map(|(file, text)| (*file, text.as_str()))
        .collect();
    let changed: Vec<_> = sources
        .iter()
        .zip(format_all(&sources)?)
        .filter_map(|((file, text), result)| {
            let formatted = result.ok().filter(|formatted| formatted != text)?;
            Some((*file, *text, formatted))
        })
        .collect();
    let written: Vec<_> = changed
        .iter()
        .map(|(file, _, after)| (*file, after.as_str()))
        .collect();
    let unfixed: Vec<PathBuf> = changed
        .iter()
        .map(|(file, ..)| file.to_path_buf())
        .collect();
    let (again, problems) = if runs_at_once() > 1 {
        rayon::join(|| format_all(&written), || correctable(root, &unfixed))
    } else {
        (format_all(&written), correctable(root, &unfixed))
    };
    for ((file, before, after), again) in changed.iter().zip(again?) {
        if again.is_ok() {
            fixed.save([Corrected {
                path: file.to_path_buf(),
                before: before.as_bytes().to_vec(),
                after: after.as_bytes().to_vec(),
                problems: problems
                    .get(&crate::engine::relative(root, file))
                    .copied()
                    .unwrap_or_default(),
            }]);
        }
    }
    Ok(fixed)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let names: Vec<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let at_once = runs_at_once();
    let most = files_per_run(names.len(), at_once);
    let chunks = batches::within_args(names, most);
    super::lint_chunks(KTLINT.name, at_once, chunks, |rels| {
        let limits = Limits::per_batch(rels.len());
        let mut largest_first = rels.to_vec();
        largest_first.sort_by_cached_key(|rel| {
            std::cmp::Reverse(std::fs::metadata(root.join(rel)).map_or(0, |meta| meta.len()))
        });
        let reports = lint_reports(largest_first, root, limits)?;
        Ok(reports
            .into_iter()
            .flat_map(|report| found(root, report))
            .collect())
    })
}

fn found(root: &Path, report: Report) -> impl Iterator<Item = Found> {
    let path = crate::engine::relative(root, &root.join(&report.file));
    report.errors.into_iter().map(move |error| Found {
        rule: format!("ktlint/{}", error.rule.replace(':', "/")),
        severity: Severity::Error,
        path: path.clone(),
        line: error.line,
        column: error.column,
        end_line: error.line,
        end_column: error.column,
        has_fix: error.message.ends_with("(can be auto-corrected)"),
        message: error.message,
        fixes: Vec::new(),
    })
}

#[cfg(test)]
mod run_tests {
    use super::{Compiler, files_per_run, flags_for};

    #[test]
    fn files_are_split_over_the_runs_that_fit_at_once() {
        for (files, at_once, wanted) in [
            (1000, 1, 256),
            (1000, 4, 250),
            (5000, 4, 256),
            (200, 4, 50),
            (20, 4, 32),
            (0, 4, 32),
        ] {
            assert_eq!(files_per_run(files, at_once), wanted, "{files} {at_once}");
        }
    }

    #[test]
    fn flags_never_contradict_what_the_user_set() {
        let flags = |options: &[&str]| flags_for(Compiler::Quick, options.iter().map(Into::into));
        assert_eq!(flags(&[]).len(), 3);
        assert_eq!(flags(&["-Dfile.encoding=UTF-8"]).len(), 3);
        for options in ["@file", "-XX:Flags=a", "-XX:VMOptionsFile=a"] {
            assert_eq!(flags(&["-Da=b", options]), [""; 0], "{options}");
        }
        assert_eq!(
            flags(&["-XX:+UseG1GC", "-Xss1m"]),
            ["-XX:TieredStopAtLevel=1"]
        );
        assert_eq!(
            flags(&["-XX:-TieredCompilation"]),
            ["-XX:+UseSerialGC", "-Xss4m"]
        );
        assert_eq!(
            flags_for(Compiler::Full, []),
            ["-XX:+UseSerialGC", "-Xss4m"]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{default_locale, without_logs};

    #[test]
    fn what_java_says_about_itself_is_the_same_on_every_run() {
        let text = "openjdk version \"21\"\n[0.003s][warning][gc] slow\nOpenJDK Server VM\n";
        assert_eq!(
            without_logs(text),
            "openjdk version \"21\"\nOpenJDK Server VM"
        );
        let settings = "Locale settings:\n    default locale = English\n    default display locale = Deutsch\n    default timezone = UTC\n    available locales = af\n";
        assert_eq!(
            default_locale(settings),
            "default locale = English\ndefault display locale = Deutsch"
        );
    }
}
