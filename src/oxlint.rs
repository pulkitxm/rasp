use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Termination};
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use oxlint::cli::{
    CliRunResult, CliRunner, LeftOut, LintCommand, init_tracing, lint_command, skip_files_with,
    skip_folders_with,
};

use crate::style::plural;

mod config;

#[derive(Debug)]
pub(crate) struct Invocation {
    command: LintCommand,
    args: Vec<OsString>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Finished {
    Linted(u8),
    Broken,
}

#[derive(Debug)]
pub(crate) struct Rejected(bpaf::ParseFailure);

impl Rejected {
    pub(crate) fn report(self) -> ExitCode {
        self.0.print_message(100);
        let code = self.0.exit_code();
        ExitCode::from(u8::try_from(code).unwrap_or(2))
    }
}

pub(crate) fn parse(args: &[OsString]) -> Result<Invocation, Rejected> {
    lint_command()
        .run_inner(bpaf::Args::from(args).set_name("rasp lint"))
        .map(|command| Invocation {
            command,
            args: args.to_vec(),
        })
        .map_err(Rejected)
}

fn paths_in(args: &[&str]) -> Option<Vec<PathBuf>> {
    lint_command()
        .run_inner(bpaf::Args::from(args))
        .map(|command| command.paths)
        .ok()
}

fn wants_a_value(reason: &str) -> bool {
    reason.contains(" requires an argument ")
}

pub(crate) fn flag_takes_value(flag: &str) -> Option<bool> {
    let args = [flag];
    match lint_command().run_inner(bpaf::Args::from(args.as_slice())) {
        Ok(_) => return Some(false),
        Err(bpaf::ParseFailure::Stderr(reason)) if wants_a_value(&reason.to_string()) => {}
        Err(_) => return None,
    }
    let probe = "rasp-flag-probe";
    paths_in(&[flag, probe]).map_or_else(
        || {
            let takes = |value: &&str| paths_in(&[flag, value]).is_some();
            ["1", "warn", "json", "timings"]
                .iter()
                .any(takes)
                .then_some(true)
        },
        |paths| Some(!paths.iter().any(|path| path == Path::new(probe))),
    )
}

fn is_long(option: &str) -> bool {
    let name = option.strip_prefix("--");
    name.is_some_and(|name| name.starts_with(|c: char| c.is_ascii_alphabetic()))
}

pub(crate) fn is_name(text: &str) -> bool {
    text != "-"
        && !is_long(text)
        && paths_in(&[text]).is_some_and(|paths| paths.iter().any(|path| path == Path::new(text)))
}

impl Invocation {
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.command.paths
    }

    pub(crate) const fn standalone(&self) -> bool {
        let command = &self.command;
        command.list_rules
            || command.lsp
            || command.misc_options.print_config
            || command.basic_options.init
    }

    pub(crate) fn replace_paths(&mut self, paths: Vec<PathBuf>) {
        self.command.paths = paths;
    }

    pub(crate) fn as_json(&self, args: &[OsString]) -> Result<Self> {
        let mut json = parse(args).map_err(|rejected| {
            anyhow::anyhow!("oxlint rejected its arguments: {:?}", rejected.0)
        })?;
        json.command.paths.clone_from(&self.command.paths);
        json.command
            .ignore_options
            .ignore_pattern
            .clone_from(&self.command.ignore_options.ignore_pattern);
        json.accept_no_files();
        Ok(json)
    }

    pub(crate) fn accept_no_files(&mut self) {
        self.command.misc_options.no_error_on_unmatched_pattern |=
            self.command.paths.iter().all(|path| path.exists());
    }

    pub(crate) fn args(&self) -> &[OsString] {
        &self.args
    }
}

pub(crate) fn is_lintable(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| oxc_linter::loader::LINTABLE_EXTENSIONS.contains(&ext))
}

pub(crate) fn run(invocation: Invocation) -> Result<Finished> {
    let command = invocation.command;
    init_tracing();
    if command.lsp {
        tokio::runtime::Runtime::new()?.block_on(oxlint::lsp::run_lsp(None));
        return Ok(Finished::Linted(0));
    }
    command.handle_threads();
    let mut stdout = BufWriter::new(rasp_write::stdout());
    let mut stderr = BufWriter::new(rasp_write::stderr());
    let left_out = Arc::default();
    let result = lenient(command, &left_out).run(&mut stdout, &mut stderr);
    stdout.flush()?;
    if let Some(left_out) = left_out.get() {
        writeln!(stderr, "rasp: {}", incomplete(left_out))?;
    }
    stderr.flush()?;
    Ok(if left_out.get().is_some() {
        _ = result.report();
        Finished::Broken
    } else {
        finished(result)
    })
}

pub(crate) struct Ran {
    pub(crate) code: u8,
    pub(crate) incomplete: Option<String>,
}

fn incomplete(left_out: &LeftOut) -> String {
    let mut parts = match left_out.rules {
        Some(0) => Vec::new(),
        Some(rules) => vec![plural(rules, "type-aware rule")],
        None => vec!["the type-aware rules".to_owned()],
    };
    if left_out.type_check {
        parts.push("the type check".to_owned());
    }
    if left_out.unused_directives {
        parts.push("the report of unused disable comments".to_owned());
    }
    format!(
        "oxlint left out {}: the project's `oxlint-tsgolint` or `tsrs` package is not installed. Every other rule ran.",
        parts.join(" and ")
    )
}

const fn could_not_run(result: &CliRunResult) -> bool {
    matches!(
        result,
        CliRunResult::JsPluginWorkspaceSetupFailed
            | CliRunResult::InvalidOptionConfig
            | CliRunResult::InvalidOptionTsConfig
            | CliRunResult::InvalidOptionTypeCheckWithoutTypeAware
            | CliRunResult::InvalidOptionTypeCheckOnlyWithFix
            | CliRunResult::InvalidOptionTypeCheckOnlyWithSuppressionUpdate
            | CliRunResult::InvalidOptionSeverityWithoutFilter
            | CliRunResult::InvalidOptionSeverityWithoutPluginName
            | CliRunResult::InvalidOptionSeverityWithoutRuleName
            | CliRunResult::ConfigFileInitFailed
            | CliRunResult::TsGoLintError
            | CliRunResult::SuppressionsNotSaved
    )
}

fn finished(result: CliRunResult) -> Finished {
    if could_not_run(&result) {
        _ = result.report();
        Finished::Broken
    } else {
        Finished::Linted(u8::from(result.report() != ExitCode::SUCCESS))
    }
}

pub(crate) fn run_into(invocation: Invocation, out: &mut Vec<u8>) -> Result<Ran> {
    let command = invocation.command;
    init_tracing();
    crate::child::watch_signals();
    command.handle_threads();
    let mut stdout = Vec::new();
    let mut stderr = BufWriter::new(rasp_write::stderr());
    let left_out: Arc<OnceLock<LeftOut>> = Arc::default();
    let result = lenient(command, &left_out).run(&mut stdout, &mut stderr);
    stderr.flush()?;
    if could_not_run(&result) {
        anyhow::bail!("oxlint failed: {}", String::from_utf8_lossy(&stdout).trim());
    }
    out.append(&mut stdout);
    Ok(Ran {
        code: u8::from(result.report() != ExitCode::SUCCESS),
        incomplete: left_out.get().map(incomplete),
    })
}

fn runner(command: LintCommand) -> CliRunner {
    skip_files_with(crate::skipped::too_large);
    oxc_linter::on_unread_file(|path, reason| crate::skipped::unchecked(path, &reason));
    CliRunner::new(command, None)
}

fn lenient(command: LintCommand, left_out: &Arc<OnceLock<LeftOut>>) -> CliRunner {
    let runner = runner(command).with_config_loader(Some(config::loader()));
    if std::env::var_os("OXLINT_TSGOLINT_PATH").is_some() {
        runner
    } else {
        runner.without_missing_type_aware(Arc::clone(left_out))
    }
}

pub(crate) fn skip_vendored() {
    skip_folders_with(crate::engine::is_vendored);
}

pub(crate) const VERSION: &str = oxlint::cli::VERSION;

pub(crate) fn plugin(name: &str) -> Option<&'static str> {
    let normalized = oxc_linter::normalize_plugin_name(name);
    let plugin = match normalized.as_ref() {
        "@next" | "@next/next" | "next" => oxc_linter::LintPlugins::NEXTJS,
        other => oxc_linter::LintPlugins::try_from(other).ok()?,
    };
    let shown: &'static str = plugin.into();
    (!shown.is_empty()).then_some(shown)
}

pub(crate) fn rule(name: &str) -> Option<(String, Option<&'static str>)> {
    let canonical = oxc_linter::normalize_rule_name(name);
    let found = oxc_linter::rules::RULES.iter().find(|rule| {
        let full = format!("{}/{}", rule.plugin_name(), rule.name());
        oxc_linter::normalize_rule_name(&full) == canonical
    })?;
    let plugin = match found.plugin_name() {
        "eslint" => None,
        other => plugin(other),
    };
    Some((canonical, plugin))
}

pub(crate) fn validate(config: &serde_json::Value) -> Result<()> {
    serde_json::from_value::<oxc_linter::Oxlintrc>(config.clone())
        .map(drop)
        .map_err(|error| anyhow::anyhow!("the generated .oxlintrc.json is invalid: {error}"))
}

pub(crate) fn capture(root: &Path, args: &[OsString]) -> Result<Vec<u8>> {
    let command = parse(args)
        .map_err(|rejected| anyhow::anyhow!("oxlint rejected its arguments: {:?}", rejected.0))?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    _ = runner(command.command)
        .with_cwd(root.to_path_buf())
        .run(&mut stdout, &mut stderr);
    if stdout.is_empty() && !stderr.is_empty() {
        anyhow::bail!("oxlint failed: {}", String::from_utf8_lossy(&stderr).trim());
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_running_thread_pool_is_reused() {
        rayon::join(|| (), || ());
        super::parse(&[]).unwrap().command.handle_threads();
    }

    #[test]
    fn maps_eslint_names_to_oxlint() {
        assert_eq!(super::plugin("@typescript-eslint"), Some("typescript"));
        assert_eq!(super::plugin("react-hooks"), Some("react"));
        assert_eq!(super::plugin("eslint-plugin-jsx-a11y"), Some("jsx-a11y"));
        assert_eq!(super::plugin("@next/next"), Some("nextjs"));
        assert_eq!(super::plugin("local-rules"), None);
        assert_eq!(
            super::rule("no-debugger"),
            Some(("no-debugger".to_owned(), None))
        );
        assert_eq!(
            super::rule("@typescript-eslint/no-explicit-any"),
            Some(("typescript/no-explicit-any".to_owned(), Some("typescript")))
        );
        assert_eq!(super::rule("no-restricted-syntax"), None);
    }

    #[test]
    fn every_option_says_whether_it_takes_a_value() {
        let help = super::lint_command()
            .run_inner(bpaf::Args::from(&["--help"]))
            .unwrap_err()
            .unwrap_stdout();
        let is_option = |word: &&str| word.starts_with("--");
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-';
        let options: Vec<&str> = help
            .lines()
            .filter(|line| line.starts_with("  "))
            .flat_map(str::split_whitespace)
            .filter(is_option)
            .map(|word| word.split(|c| !is_name(c)).next().unwrap_or_default())
            .collect();
        assert!(options.len() > 30, "{options:?}");
        let ends_the_run = ["--help", "--version"];
        for option in options.iter().filter(|name| !ends_the_run.contains(name)) {
            assert!(super::flag_takes_value(option).is_some(), "{option}");
        }
    }
    #[test]
    fn a_long_option_is_never_the_name_of_a_file() {
        let is_read_as_a_name = |text: &str| {
            let paths = super::paths_in(&[text]);
            paths.is_some_and(|paths| paths.iter().any(|path| path == Path::new(text)))
        };
        for option in [
            "--fix",
            "--no-fix",
            "--check",
            "--unknown",
            "--format=json",
            "--a",
            "--config",
            "--x=y",
        ] {
            assert!(
                super::is_long(option) && !is_read_as_a_name(option),
                "{option}"
            );
        }
        for text in [
            "-", "--", "--=x", "-xyz", "-D", "a.js", "--1", "-Dall", "-abc.js",
        ] {
            assert!(!super::is_long(text), "{text}");
            assert_eq!(
                super::is_name(text),
                text != "-" && is_read_as_a_name(text),
                "{text}"
            );
        }
    }

    #[test]
    fn one_parse_tells_whether_an_option_takes_a_value() {
        let by_probes = |flag: &str| {
            let probe = "rasp-flag-probe";
            if super::paths_in(&[flag]).is_some() {
                return Some(false);
            }
            super::paths_in(&[flag, probe]).map_or_else(
                || {
                    let takes = |value: &&str| super::paths_in(&[flag, value]).is_some();
                    let values = ["1", "warn", "json", "timings"];
                    values.iter().any(takes).then_some(true)
                },
                |paths| Some(!paths.iter().any(|path| path == Path::new(probe))),
            )
        };
        for flag in [
            "--fix",
            "--check",
            "--unknown",
            "--diff",
            "--select",
            "--quiet",
            "--threads",
            "--format",
            "--debug",
            "--max-warnings",
            "--deny",
            "--config",
            "--tsconfig",
            "--rules",
            "--init",
            "--lsp",
            "-c",
            "-f",
            "-D",
            "-A",
            "-W",
            "-x",
            "-q",
            "-xyz",
            "-DA",
            "--",
            "-",
            "--fi",
            "--stdin-filename",
            "--ignore-path",
            "--fix=1",
            "--threads=2",
            "--format=json",
        ] {
            assert_eq!(super::flag_takes_value(flag), by_probes(flag), "{flag}");
        }
    }
    #[test]
    fn no_parser_wants_a_value_after_check() {
        assert_ne!(super::flag_takes_value("--check"), Some(true));
        assert_ne!(crate::python::flag_takes_value("--check"), Some(true));
    }
}
