use std::ffi::OsString;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use clap::parser::ValueSource;
use clap::{CommandFactory, FromArgMatches};
use ruff::args::Args;
use serde::{Deserialize, Serialize};

use rayon::prelude::*;
use ruff_workspace::resolver::{ResolvedFile, Resolver, match_exclusion, project_files_in_path};

use crate::cache::{Computed, ResultCache};
use crate::config::Config;
use crate::fmt::depth;
use crate::ruff_capture::CHILD;

static SOURCE_PREFIX: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#""file": "[^"]*?ruff_linter-[0-9.]+(/|\\\\)"#).ok()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Check,
    Format,
}

impl Mode {
    const fn subcommand(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Format => "format",
        }
    }

    const fn rasp_command(self) -> &'static str {
        match self {
            Self::Check => "rasp lint",
            Self::Format => "rasp fmt",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Invocation {
    args: Args,
    mode: Mode,
    pub(crate) user_args: Vec<OsString>,
    notebook_stdout: bool,
    writes: bool,
    selection: Vec<OsString>,
    overrides: Vec<String>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) stdin: bool,
    pub(crate) range: Option<String>,
}

pub(crate) fn is_python(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext, "py" | "pyi" | "ipynb"))
}

pub(crate) fn overrides(config: &Config) -> Vec<String> {
    let mut notes = Vec::new();
    let mut python = crate::fmt::Options::from_rasp(&config.fmt.options, &mut notes);
    python.layer(&crate::fmt::Options::from_rasp(
        &config.fmt.python,
        &mut notes,
    ));
    let top = [
        ("line-length", python.print_width.map(i64::from)),
        ("indent-width", python.tab_width.map(i64::from)),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_owned(), toml::Value::Integer(value?))));
    let format: toml::Table = [
        (
            "indent-style",
            python
                .use_tabs
                .map(|tabs| if tabs { "tab" } else { "space" }),
        ),
        (
            "quote-style",
            python
                .single_quote
                .map(|single| if single { "single" } else { "double" }),
        ),
        (
            "line-ending",
            python.end_of_line.and_then(|ending| match ending {
                crate::fmt::EndOfLine::Lf => Some("lf"),
                crate::fmt::EndOfLine::Crlf => Some("cr-lf"),
                crate::fmt::EndOfLine::Auto => Some("auto"),
                crate::fmt::EndOfLine::Cr => None,
            }),
        ),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_owned(), toml::Value::String(value?.to_owned()))))
    .collect();
    let mut table: toml::Table = top.collect();
    if !format.is_empty() {
        table.extend([("format".to_owned(), toml::Value::Table(format))]);
    }
    let mut values: Vec<String> = Vec::new();
    if !table.is_empty() {
        values.push(table.to_string());
    }
    if !config.lint.python.is_empty() {
        values.push(ruff_sections(&config.lint.python).to_string());
    }
    values
}

const RUFF_TOP_LEVEL: &[&str] = &[
    "analyze",
    "builtins",
    "cache-dir",
    "exclude",
    "extend",
    "extend-exclude",
    "extend-include",
    "extension",
    "fix",
    "fix-only",
    "force-exclude",
    "format",
    "include",
    "indent-width",
    "line-length",
    "lint",
    "namespace-packages",
    "output-format",
    "output-prefer-rule-codes",
    "per-file-target-version",
    "preview",
    "required-version",
    "respect-gitignore",
    "show-fixes",
    "src",
    "target-version",
    "unsafe-fixes",
];

fn ruff_sections(python: &toml::Table) -> toml::Table {
    let (mut table, mut lint): (toml::Table, toml::Table) = python
        .clone()
        .into_iter()
        .partition(|(key, _)| RUFF_TOP_LEVEL.contains(&key.as_str()));
    if lint.is_empty() {
        return table;
    }
    if let Some(toml::Value::Table(explicit)) = table.remove("lint") {
        lint.extend(explicit);
    }
    table.extend([("lint".to_owned(), toml::Value::Table(lint))]);
    table
}

fn matches(
    mode: Mode,
    user_args: &[OsString],
    overrides: &[String],
) -> Result<clap::ArgMatches, clap::Error> {
    let mut command_line: Vec<OsString> = vec!["rasp".into(), mode.subcommand().into()];
    for value in overrides {
        command_line.push("--config".into());
        command_line.push(value.into());
    }
    command_line.extend(user_args.iter().cloned());
    command(mode).try_get_matches_from(command_line)
}

fn command(mode: Mode) -> clap::Command {
    let base = Args::command().bin_name("rasp");
    let base = if mode == Mode::Format {
        base
    } else {
        base.mut_subcommand("check", |check| {
            check
                .arg(
                    clap::Arg::new("rasp_explain")
                        .long("explain")
                        .value_name("RULE")
                        .help("Explain one rule, such as F401, and exit"),
                )
                .arg(
                    clap::Arg::new("rasp_online")
                        .long("online")
                        .action(clap::ArgAction::SetTrue)
                        .help("Also check that web links in Markdown resolve"),
                )
        })
    };
    with_rasp_usage(base, mode)
}

fn with_rasp_usage(command: clap::Command, mode: Mode) -> clap::Command {
    let mut built = command.clone();
    built.build();
    let Some(usage) = built
        .find_subcommand_mut(mode.subcommand())
        .map(|sub| sub.render_usage().ansi().to_string())
    else {
        return command;
    };
    let ruff_command = format!("rasp {}", mode.subcommand());
    let Some((before, after)) = usage.split_once(&ruff_command) else {
        return command;
    };
    let style = before.rsplit_once(' ').map_or(before, |(_, style)| style);
    let rasp_usage = format!("{style}{}{after}", mode.rasp_command());
    command.mut_subcommand(mode.subcommand(), |sub| {
        sub.override_usage(clap::builder::StyledStr::from(rasp_usage))
    })
}

pub(crate) struct Formattable {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) too_deep: Vec<PathBuf>,
    pub(crate) not_utf8: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Verdict {
    Fine,
    TooDeep,
    NotUtf8,
}

fn verdict(path: &Path, bytes: Option<Vec<u8>>) -> Computed<Verdict> {
    let Some(bytes) = bytes else {
        return Computed::skip(Verdict::Fine);
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Computed::keep(if has_extension(path, &["md"]) {
            Verdict::NotUtf8
        } else {
            Verdict::Fine
        });
    };
    let deep = has_extension(path, &["py", "pyi"])
        && depth::nesting(text, depth::Syntax::Python) > depth::MAX_NESTING;
    Computed::keep(if deep {
        Verdict::TooDeep
    } else {
        Verdict::Fine
    })
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| extensions.contains(&ext))
}

fn discover<T>(
    format_args: &[OsString],
    overrides: &[String],
    pick: impl FnOnce(&[ResolvedFile], &Resolver<'_>) -> T,
) -> Result<T> {
    let matches = matches(Mode::Format, format_args, overrides)?;
    let global = ruff::args::GlobalConfigArgs::from_arg_matches(&matches)?;
    let sub = matches
        .subcommand_matches(Mode::Format.subcommand())
        .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::MissingSubcommand))?;
    let (cli, config) = ruff::args::FormatCommand::from_arg_matches(sub)?.partition(global)?;
    let root = ruff::resolve::resolve(&config, None)?;
    let roots = if cli.files.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        cli.files
    };
    let (paths, resolver) = project_files_in_path(&roots, &root, &config)?;
    let files: Vec<ResolvedFile> = paths.into_iter().flatten().collect();
    Ok(pick(&files, &resolver))
}

pub(crate) fn formattable(
    root: &Path,
    user_args: &[OsString],
    overrides: &[String],
) -> Result<Formattable> {
    let candidates: Vec<PathBuf> = discover(user_args, overrides, |files, resolver| {
        files
            .iter()
            .filter(|file| {
                let settings = resolver.resolve(file.path());
                let excluded = (settings.file_resolver.force_exclude || !file.is_root())
                    && match_exclusion(file.path(), file.file_name(), &settings.formatter.exclude);
                !excluded && file.path().extension().is_none_or(|ext| ext != "toml")
            })
            .map(|file| file.path().to_path_buf())
            .collect()
    })?;
    let results = ResultCache::open(
        root,
        "python-files",
        crate::cache::namespace("python-files", &[&depth::MAX_NESTING.to_string()]),
    );
    let verdicts = crate::fmt::on_large_stacks(|| {
        candidates
            .par_iter()
            .map(|path| {
                if !has_extension(path, &["py", "pyi", "md"]) {
                    return Verdict::Fine;
                }
                let rel = crate::engine::relative(root, path);
                results
                    .get_or_compute(path, &rel, |bytes| Some(verdict(path, bytes)))
                    .unwrap_or(Verdict::Fine)
            })
            .collect::<Vec<Verdict>>()
    })?;
    let mut found = Formattable {
        files: Vec::new(),
        too_deep: Vec::new(),
        not_utf8: Vec::new(),
    };
    for (path, verdict) in candidates.into_iter().zip(verdicts) {
        match verdict {
            Verdict::Fine => found.files.push(path),
            Verdict::TooDeep => found.too_deep.push(path),
            Verdict::NotUtf8 => found.not_utf8.push(path),
        }
    }
    Ok(found)
}

pub(crate) fn parse(
    mode: Mode,
    user_args: &[OsString],
    overrides: &[String],
) -> Result<Invocation, clap::Error> {
    let matches = matches(mode, user_args, overrides)?;
    let args = Args::from_arg_matches(&matches)?;
    let sub = matches
        .subcommand_matches(mode.subcommand())
        .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::MissingSubcommand))?;
    let files: Vec<PathBuf> = sub
        .get_many::<PathBuf>("files")
        .map_or_default(|values| values.cloned().collect());
    let stdin = sub.get_one::<PathBuf>("stdin_filename").is_some()
        || files.iter().any(|file| file.as_os_str() == "-");
    let explicit = |id: &str| {
        matches!(
            sub.value_source(id),
            Some(ValueSource::CommandLine | ValueSource::EnvVariable)
        )
    };
    let flag = |id: &str| explicit(id) && sub.get_flag(id);
    let fix = mode == Mode::Check && (flag("fix") || flag("fix_only"));
    let check = mode == Mode::Format && flag("check");
    let diff = flag("diff");
    let range = (mode == Mode::Format && explicit("range")).then(String::new);
    let writes = !stdin
        && !diff
        && match mode {
            Mode::Check => !flag("no_fix"),
            Mode::Format => !check,
        };
    let selection = match mode {
        Mode::Format => user_args.to_vec(),
        Mode::Check => selection_args(sub, &files),
    };
    let notebook_stdout = sub
        .get_one::<PathBuf>("stdin_filename")
        .is_some_and(|name| name.extension().is_some_and(|ext| ext == "ipynb"))
        && !diff
        && match mode {
            Mode::Check => fix,
            Mode::Format => !check,
        };
    Ok(Invocation {
        args,
        mode,
        user_args: user_args.to_vec(),
        notebook_stdout,
        writes,
        selection,
        overrides: overrides.to_vec(),
        files,
        stdin,
        range,
    })
}

const SELECTION_VALUES: &[(&str, &str)] = &[
    ("exclude", "--exclude"),
    ("extend_exclude", "--extend-exclude"),
    ("extension", "--extension"),
];

const SELECTION_FLAGS: &[(&str, &str)] = &[
    ("respect_gitignore", "--respect-gitignore"),
    ("no_respect_gitignore", "--no-respect-gitignore"),
    ("force_exclude", "--force-exclude"),
    ("no_force_exclude", "--no-force-exclude"),
];

fn selection_args(sub: &clap::ArgMatches, files: &[PathBuf]) -> Vec<OsString> {
    let explicit = |id: &str| {
        matches!(
            sub.value_source(id),
            Some(ValueSource::CommandLine | ValueSource::EnvVariable)
        )
    };
    let mut args: Vec<OsString> = Vec::new();
    for (id, flag) in SELECTION_VALUES {
        if explicit(id)
            && let Some(values) = sub.get_raw(id)
        {
            for value in values {
                args.push((*flag).into());
                args.push(value.to_owned());
            }
        }
    }
    for (id, flag) in SELECTION_FLAGS {
        if explicit(id) && sub.get_flag(id) {
            args.push((*flag).into());
        }
    }
    args.extend(files.iter().map(|file| file.as_os_str().to_owned()));
    args
}

pub(crate) fn exclude(
    invocation: Invocation,
    files: &[PathBuf],
    cwd: &Path,
    overrides: &[String],
) -> Result<Invocation, clap::Error> {
    let patterns: Vec<String> = files
        .iter()
        .filter_map(|file| exclude_pattern(file, cwd))
        .collect();
    if patterns.is_empty() {
        return Ok(invocation);
    }
    let mut args = invocation.user_args;
    for pattern in patterns {
        args.push("--extend-exclude".into());
        args.push(pattern.into());
    }
    parse(invocation.mode, &args, overrides)
}

fn exclude_pattern(file: &Path, cwd: &Path) -> Option<String> {
    let parts: Vec<String> = relative_to(file, cwd)?
        .components()
        .map(|part| globset::escape(&part.as_os_str().to_string_lossy()))
        .collect();
    (!parts.is_empty()).then(|| format!("./{}", parts.join("/")))
}

fn relative_to(file: &Path, cwd: &Path) -> Option<PathBuf> {
    if let Ok(relative) = dunce::simplified(file).strip_prefix(dunce::simplified(cwd))
        && relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Some(relative.to_path_buf());
    }
    let file = dunce::canonicalize(file).ok()?;
    let cwd = dunce::canonicalize(cwd).ok()?;
    file.strip_prefix(cwd).ok().map(Path::to_path_buf)
}

pub(crate) fn run(invocation: Invocation) -> Result<u8> {
    if invocation.notebook_stdout && std::env::var_os(CHILD).is_none() {
        return relay(invocation.mode, &invocation.user_args);
    }
    let before = notebooks(&invocation)?;
    let status = code(match invocation.mode {
        Mode::Format => crate::fmt::on_large_stacks(|| ruff::run(invocation.args))??,
        Mode::Check => ruff::run(invocation.args)?,
    });
    for (path, digest) in before {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if hash(&bytes) != digest
            && let Some(sorted) = sort_notebook(&bytes)
            && sorted != bytes
        {
            std::fs::write(&path, sorted)?;
        }
    }
    Ok(status)
}

fn relay(mode: Mode, user_args: &[OsString]) -> Result<u8> {
    let command = match mode {
        Mode::Check => "lint",
        Mode::Format => "fmt",
    };
    let output = std::process::Command::new(std::env::current_exe()?)
        .arg(command)
        .args(user_args)
        .env(CHILD, "1")
        .stdin(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .output()?;
    let stdout = sort_notebook(&output.stdout).unwrap_or(output.stdout);
    std::io::stdout().lock().write_all(&stdout)?;
    Ok(output
        .status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(2))
}

fn hash(bytes: &[u8]) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn notebooks(invocation: &Invocation) -> Result<Vec<(PathBuf, u64)>> {
    if !invocation.writes {
        return Ok(Vec::new());
    }
    let paths: Vec<PathBuf> =
        discover(&invocation.selection, &invocation.overrides, |files, _| {
            files
                .iter()
                .map(ResolvedFile::path)
                .filter(|path| path.extension().is_some_and(|ext| ext == "ipynb"))
                .map(Path::to_path_buf)
                .collect()
        })?;
    Ok(paths
        .into_iter()
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            Some((path, hash(&bytes)))
        })
        .collect())
}

fn sorted(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            serde_json::Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, sorted(value)))
                    .collect(),
            )
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(sorted).collect())
        }
        other => other,
    }
}

fn sort_notebook(bytes: &[u8]) -> Option<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if !value.get("cells").is_some_and(serde_json::Value::is_array) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    sorted(value).serialize(&mut serializer).ok()?;
    if bytes.ends_with(b"\n") {
        out.push(b'\n');
    }
    Some(out)
}

const fn code(status: ruff::ExitStatus) -> u8 {
    match status {
        ruff::ExitStatus::Success => 0,
        ruff::ExitStatus::Failure => 1,
        ruff::ExitStatus::Error => 2,
    }
}

pub(crate) fn explain(rule: &str, rest: &[OsString]) -> Result<ExitCode> {
    let json = rest
        .windows(2)
        .any(|pair| matches!(pair, [flag, value] if flag == "--output-format" && value == "json"))
        || rest.iter().any(|arg| arg == "--output-format=json");
    if json && std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["lint", "--explain", rule])
            .args(rest)
            .env(CHILD, "1")
            .stderr(std::process::Stdio::inherit())
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let relative = SOURCE_PREFIX.as_ref().map_or_else(
            || text.to_string(),
            |pattern| {
                pattern
                    .replace_all(&text, |caps: &regex::Captures<'_>| {
                        let sep = caps.get(1).map_or("/", |m| m.as_str());
                        format!("\"file\": \"crates{sep}ruff_linter{sep}")
                    })
                    .into_owned()
            },
        );
        std::io::stdout().lock().write_all(relative.as_bytes())?;
        return Ok(ExitCode::from(
            output
                .status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(2),
        ));
    }
    let mut command_line: Vec<OsString> = vec!["rasp".into(), "rule".into(), rule.into()];
    command_line.extend(rest.iter().cloned());
    let parsed = Args::command()
        .bin_name("rasp")
        .try_get_matches_from(command_line)
        .and_then(|matches| Args::from_arg_matches(&matches))
        .unwrap_or_else(|error| error.exit());
    Ok(ExitCode::from(code(ruff::run(parsed)?)))
}

#[cfg(test)]
mod exclude_tests {
    use super::*;

    #[test]
    fn the_pattern_is_relative_to_the_cwd_with_forward_slashes_and_escaped_globs() {
        let cwd = Path::new("/work/repo");
        assert_eq!(
            exclude_pattern(&cwd.join("docs").join("[draft] notes?.md"), cwd).as_deref(),
            Some("./docs/[[]draft[]] notes[?].md")
        );
        assert_eq!(
            exclude_pattern(&cwd.join("README.md"), cwd).as_deref(),
            Some("./README.md")
        );
        assert_eq!(
            exclude_pattern(Path::new("/elsewhere/README.md"), cwd),
            None
        );
        assert_eq!(exclude_pattern(cwd, cwd), None);
    }

    #[test]
    fn differently_spelled_paths_to_the_same_file_give_the_same_pattern() {
        let dir = tempfile::tempdir().unwrap();
        let docs = dir.path().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        let file = docs.join("README.md");
        std::fs::write(&file, "x").unwrap();
        let canonical = std::fs::canonicalize(dir.path()).unwrap();
        let roundabout = docs.join("..");
        for (file, cwd) in [
            (file.clone(), canonical.clone()),
            (
                std::fs::canonicalize(&file).unwrap(),
                dir.path().to_path_buf(),
            ),
            (file, roundabout.clone()),
            (roundabout.join("docs").join("README.md"), canonical),
        ] {
            assert_eq!(
                exclude_pattern(&file, &cwd).as_deref(),
                Some("./docs/README.md"),
                "{} under {}",
                file.display(),
                cwd.display()
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_plain_windows_path_matches_a_verbatim_cwd() {
        let cwd = Path::new(r"\\?\C:\Users\runneradmin\AppData\Local\Temp\.tmpAb12");
        let file = Path::new(r"C:\Users\runneradmin\AppData\Local\Temp\.tmpAb12\docs\README.md");
        assert_eq!(
            exclude_pattern(file, cwd).as_deref(),
            Some("./docs/README.md")
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_verbatim_windows_path_becomes_a_relative_pattern() {
        let cwd = Path::new(r"\\?\C:\Users\runneradmin\AppData\Local\Temp\.tmpAb12");
        let file =
            Path::new(r"\\?\C:\Users\runneradmin\AppData\Local\Temp\.tmpAb12\docs\README.md");
        assert_eq!(
            exclude_pattern(file, cwd).as_deref(),
            Some("./docs/README.md")
        );
    }
}
