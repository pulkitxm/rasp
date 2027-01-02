use std::borrow::Cow;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{ExitCode, Termination};
use std::sync::{Arc, OnceLock};

use anyhow::{Context as _, Result};
use oxlint::cli::{
    CliRunResult, CliRunner, LeftOut, LintCommand, OwnConfigs, init_tracing, lint_command,
    on_run_options_of_a_folder, read_own_configs_with, skip_files_with, skip_folders_with,
    skip_walked_files_with,
};

use crate::diagnostic::{Fix, Severity};
use crate::fmt::depth;
use crate::lsp::details::{self, Repair};
use crate::rules::chosen;
use crate::style::{Painted, plural};
use oxc_linter::{FixKind, PossibleFixes};

mod config;
mod named;

#[derive(Debug)]
pub(crate) struct Invocation {
    command: LintCommand,
    args: Vec<OsString>,
}

const FIX_PASSES: usize = 10;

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

fn mark(at: usize) -> OsString {
    format!("\0above{at}").into()
}

fn without_folders_above(args: &[OsString]) -> Cow<'_, [OsString]> {
    let goes_up = |arg: &OsString| {
        let mut parts = Path::new(arg).components();
        parts.any(|part| part == Component::ParentDir)
    };
    let end = args.iter().position(|arg| arg == "--");
    let is_option = |at: usize, arg: &OsString| {
        end.is_none_or(|end| at < end) && arg.as_encoded_bytes().starts_with(b"-")
    };
    let mut marked = args.to_vec();
    let mut has_one = false;
    for (at, arg) in marked.iter_mut().enumerate() {
        if goes_up(arg) && !is_option(at, arg) {
            *arg = mark(at);
            has_one = true;
        }
    }
    if !has_one {
        return Cow::Borrowed(args);
    }
    let Some(command) = parse_shortened(&marked).or_else(|| parse_whole(&marked).ok()) else {
        return Cow::Borrowed(args);
    };
    let paths: HashSet<&OsStr> = command.paths.iter().map(|path| path.as_os_str()).collect();
    args.iter()
        .enumerate()
        .map(|(at, arg)| {
            if paths.contains(&*mark(at)) {
                crate::canonical::without_parents(Path::new(arg)).into_os_string()
            } else {
                arg.clone()
            }
        })
        .collect()
}

pub(crate) fn invocation(args: &[OsString]) -> Result<Invocation, Rejected> {
    parse(&without_folders_above(args))
}

fn parse(args: &[OsString]) -> Result<Invocation, Rejected> {
    let command = match parse_shortened(args) {
        Some(command) => command,
        None => parse_whole(args).map_err(Rejected)?,
    };
    Ok(Invocation {
        command,
        args: args.to_vec(),
    })
}

fn parse_whole(args: &[OsString]) -> Result<LintCommand, bpaf::ParseFailure> {
    lint_command().run_inner(bpaf::Args::from(args).set_name("rasp lint"))
}

fn parse_shortened(args: &[OsString]) -> Option<LintCommand> {
    let shortened = named::Shortened::of(args);
    if shortened.is_whole() {
        return None;
    }
    let mut command = parse_whole(&shortened.args).ok()?;
    command.paths = shortened.restore(std::mem::take(&mut command.paths))?;
    Some(command)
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
    let command = lint_command();
    let run = |args: &[&str]| command.run_inner(bpaf::Args::from(args));
    match run(&[flag]) {
        Ok(_) => return Some(false),
        Err(bpaf::ParseFailure::Stderr(reason)) if wants_a_value(&reason.to_string()) => {}
        Err(_) => return None,
    }
    let paths = |args: &[&str]| run(args).ok().map(|command| command.paths);
    let probe = "rasp-flag-probe";
    paths(&[flag, probe]).map_or_else(
        || {
            let takes = |value: &&str| paths(&[flag, value]).is_some();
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

    pub(crate) fn start_threads(&self) -> Result<()> {
        rasp_write::expect(rasp_write::Work::Lint);
        if let Some(threads) = self.command.asked_threads() {
            crate::fmt::use_threads(threads);
        }
        self.command.handle_threads().map_err(anyhow::Error::msg)
    }

    pub(crate) fn replace_paths(&mut self, paths: Vec<PathBuf>) {
        self.command.paths = paths;
    }

    pub(crate) fn inside(mut self, root: &Path) -> Self {
        for path in &mut self.command.paths {
            *path = crate::canonical::inside(root, std::mem::take(path));
        }
        self
    }

    pub(crate) fn as_json(&self, args: &[OsString]) -> Result<Self> {
        let mut json = invocation(args).map_err(|rejected| {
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
        self.command.misc_options.no_error_on_unmatched_pattern |= self
            .command
            .paths
            .iter()
            .all(|path| crate::look::exists(path));
    }

    pub(crate) fn args(&self) -> &[OsString] {
        &self.args
    }
}

pub(crate) fn is_lintable(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(oxc_linter::loader::is_lintable)
        || crate::script::of_file(path) == Some(crate::script::ScriptKind::JavaScript)
}

pub(crate) fn run(invocation: Invocation) -> Result<Finished> {
    let command = invocation.command;
    init_tracing();
    guard();
    if command.lsp {
        crate::crash::may_restart(false);
        rasp_write::can_start(cores()).context("cannot start the threads of the server")?;
        tokio::runtime::Runtime::new()?.block_on(oxlint::lsp::run_lsp(None));
        return Ok(Finished::Linted(0));
    }
    oxc_linter::fix_as_oxlint();
    let mut stdout = Painted(BufWriter::new(rasp_write::stdout()));
    let mut stderr = Painted(BufWriter::new(rasp_write::stderr()));
    let left_out = Arc::default();
    let result = lenient(command, &left_out).run(&mut stdout, &mut stderr);
    stdout.flush()?;
    if let Some(left_out) = left_out.get() {
        let left_out = incomplete(left_out);
        writeln!(
            stderr,
            "rasp: {}",
            crate::style::visible_but_colored(&left_out)
        )?;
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
    let mut parts = match left_out.names.len() {
        0 => Vec::new(),
        rules => vec![plural(rules, "type-aware rule")],
    };
    if left_out.type_check {
        parts.push("the type check".to_owned());
    }
    if left_out.unused_directives {
        parts.push("the report of unused disable comments".to_owned());
    }
    if left_out.types_are_off {
        return format!(
            "oxlint left out {} that `rasp.toml` turns on: `type_aware` is off. Every other rule ran. For {}, set `type_aware = true` in [lint.javascript], or `typeAware` under `options` in the config of oxlint, and add `oxlint-tsgolint` to the devDependencies.",
            parts.join(" and "),
            needing_types(&left_out.names)
        );
    }
    format!(
        "oxlint left out {}: the project's `oxlint-tsgolint` or `tsrs` package is not installed. Every other rule ran. For {}, add `oxlint-tsgolint` to the devDependencies, install it and run `rasp lint` again.",
        parts.join(" and "),
        needing_types(&left_out.names)
    )
}

fn needing_types(names: &[String]) -> String {
    match names {
        [] => "a complete run".to_owned(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [first, second, rest @ ..] => {
            format!("{first}, {second} and {} more", rest.len())
        }
    }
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
            | CliRunResult::ThreadNotStarted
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

pub(crate) fn register_barrier_before_threads() {
    drop(seize::Collector::new());
}

pub(crate) fn run_into(invocation: Invocation, out: &mut Vec<u8>) -> Result<Ran> {
    let command = invocation.command;
    init_tracing();
    crate::child::watch_signals();
    let mut stdout = Vec::new();
    let mut stderr = BufWriter::new(rasp_write::stderr());
    let left_out: Arc<OnceLock<LeftOut>> = Arc::default();
    let result = until_settled(&command, &left_out, &mut stdout, &mut stderr)?;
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

fn until_settled(
    command: &LintCommand,
    left_out: &Arc<OnceLock<LeftOut>>,
    stdout: &mut Vec<u8>,
    stderr: &mut dyn Write,
) -> std::io::Result<CliRunResult> {
    let mut noted = Vec::new();
    let mut fixed = fixes_so_far();
    let mut passes = 0;
    _ = oxc_linter::may_fix_more();
    let result = loop {
        passes += 1;
        stdout.clear();
        noted.clear();
        let result = lenient(command.clone(), left_out).run(stdout, &mut noted);
        let now = fixes_so_far();
        let may_fix_more = oxc_linter::may_fix_more() && now != fixed;
        let is_settled = !command.fix_options.is_enabled() || !may_fix_more;
        if is_settled || passes == FIX_PASSES || could_not_run(&result) {
            break result;
        }
        fixed = now;
    };
    stderr.write_all(&noted)?;
    Ok(result)
}

fn fixes_so_far() -> usize {
    rasp_write::fixed_so_far().values().sum()
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

fn too_deep(script: &[u8], jsx: bool) -> Option<String> {
    crate::nesting::script_too_deep_to_lint(script, jsx)
        .map(|reason| format!("{reason}, too deep to lint"))
}

fn guard() {
    read_own_configs_with(OwnConfigs {
        find: crate::lint_javascript::file_in,
        read: crate::lint_javascript::read,
    });
    oxc_linter::choose_rules_with(oxc_linter::ChosenRules {
        of_file: |path| chosen::of(path)?.scripts(),
        everywhere: || chosen::everywhere()?.scripts(),
        turned_on: |files| chosen::turned_on(files)?.scripts(),
    });
    skip_files_with(crate::skipped::too_large);
    if details::wanted() {
        oxc_linter::see_messages_with(see);
    }
    oxc_linter::leave_out_unread_files_with(crate::skipped::leaves_out_video);
    oxc_linter::leave_files_with(|path, text| {
        depth::is_page_too_deep(path, text).then(|| {
            let most = depth::MOST_NESTED;
            format!("nested more than {most} levels deep, too deep to lint")
        })
    });
    oxc_linter::refuse_scripts_with(too_deep);
    on_run_options_of_a_folder(|path, options, is_stricter| {
        let text = format!(
            "`{}` only {}{}",
            options.join("`, `"),
            if options.len() == 1 {
                "counts"
            } else {
                "count"
            },
            crate::skipped::IN_ITS_FOLDER,
        );
        if is_stricter {
            crate::skipped::unchecked(path, &text);
        } else {
            crate::skipped::warn(path, &format!("{}: {text}", crate::skipped::shown(path)));
        }
    });
    oxc_linter::on_template_tags(|path, scripts| {
        let text = format!(
            "{}: {} with template tags such as `{{{{ }}}}` not checked",
            crate::slash::path(path),
            plural(scripts, "script"),
        );
        crate::skipped::warn(path, &text);
    });
}

pub(crate) fn can_read_types(root: &Path) -> bool {
    oxc_linter::try_find_tsgolint_executable(root).is_ok()
}

pub(crate) fn read_html() {
    oxc_linter::loader::read_scripts_of_html();
}

fn runner(command: LintCommand) -> CliRunner {
    guard();
    oxc_linter::on_unread_file(|path, reason| crate::skipped::unchecked(path, &reason));
    CliRunner::new(command, None)
}

fn see(messages: &[oxc_linter::Message]) {
    details::see(messages.iter().map(|message| {
        let error = &message.error;
        let (offset, length) = error
            .labels
            .first()
            .map_or((0, 0), |label| (label.offset(), label.len()));
        let help = error.help.as_deref();
        let fixes: &[oxc_linter::Fix] = match &message.fixes {
            PossibleFixes::None => &[],
            PossibleFixes::Single(fix) => std::slice::from_ref(fix),
            PossibleFixes::Multiple(fixes) => fixes,
        };
        details::Seen {
            offset: offset as usize,
            length: length as usize,
            message: help.map_or_else(
                || error.message.to_string(),
                |help| format!("{}: {help}", error.message),
            ),
            repairs: fixes
                .iter()
                .map(|fix| Repair {
                    title: fix.message.as_deref().or(help).map(str::to_owned),
                    safe: FixKind::SafeFix.can_apply(fix.kind),
                    edits: vec![Fix {
                        start: fix.span.start as usize,
                        end: fix.span.end as usize,
                        replacement: fix.content.to_string(),
                    }],
                })
                .collect(),
        }
    }));
}

fn lenient(command: LintCommand, left_out: &Arc<OnceLock<LeftOut>>) -> CliRunner {
    let may_miss_types = std::env::var_os("OXLINT_TSGOLINT_PATH").is_none();
    runner(command)
        .with_config_loader(Some(config::loader()))
        .telling_what_is_left_out(Arc::clone(left_out), may_miss_types)
}

pub(crate) fn leave_out(vendored: bool) {
    skip_walked_files_with(crate::skipped::is_excluded_by_config);
    skip_folders_with(if vendored {
        crate::engine::is_installed
    } else {
        crate::engine::is_not_linted
    });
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

pub(crate) fn page_of_rule(plugin: &str, rule: &str) -> String {
    oxc_linter::page_of_rule(plugin, rule)
}

pub(crate) type Chosen = Arc<[(oxc_linter::rules::RuleEnum, oxc_linter::AllowWarnDeny)]>;

fn name_of(rule: &oxc_linter::rules::RuleEnum) -> String {
    format!("{}/{}", rule.plugin_name(), rule.name())
}

pub(crate) fn printed(name: &str) -> Option<String> {
    let name = match name.split_once('/') {
        Some(("next", name)) => Cow::Owned(format!("nextjs/{name}")),
        Some(("react-hooks", name)) => Cow::Owned(format!("react/{name}")),
        _ => Cow::Borrowed(name),
    };
    let canonical = oxc_linter::normalize_rule_name(&name);
    oxc_linter::rules::RULES
        .iter()
        .map(name_of)
        .find(|full| oxc_linter::normalize_rule_name(full) == canonical)
}

pub(crate) fn rules() -> Vec<String> {
    oxc_linter::rules::RULES.iter().map(name_of).collect()
}

pub(crate) fn chosen(levels: &[(&str, Severity)]) -> Option<Chosen> {
    let chosen: Chosen = oxc_linter::rules::RULES
        .iter()
        .filter_map(|rule| {
            let name = name_of(rule);
            let (_, level) = levels.iter().find(|(named, _)| *named == name)?;
            let level = match level {
                Severity::Off => oxc_linter::AllowWarnDeny::Allow,
                Severity::Warn => oxc_linter::AllowWarnDeny::Warn,
                Severity::Error => oxc_linter::AllowWarnDeny::Deny,
            };
            Some((rule.clone(), level))
        })
        .collect();
    (!chosen.is_empty()).then_some(chosen)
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
    let name = canonical
        .strip_prefix("next/")
        .map(|name| format!("nextjs/{name}"));
    Some((name.unwrap_or(canonical), plugin))
}

pub(crate) fn takes(name: &str, options: &[serde_json::Value]) -> Result<(), String> {
    let canonical = oxc_linter::normalize_rule_name(name);
    let found = oxc_linter::rules::RULES.iter().find(|rule| {
        let full = format!("{}/{}", rule.plugin_name(), rule.name());
        oxc_linter::normalize_rule_name(&full) == canonical
    });
    let Some(rule) = found.filter(|_| !options.is_empty()) else {
        return Ok(());
    };
    if !rule.has_config() {
        return Err("oxlint's rule takes no options".to_owned());
    }
    rule.from_configuration(serde_json::Value::Array(options.to_vec()))
        .map(drop)
        .map_err(|error| format!("oxlint cannot read them, {error}"))
}

fn known_rules() -> Vec<String> {
    oxc_linter::rules::RULES
        .iter()
        .map(|rule| match rule.plugin_name() {
            "eslint" => rule.name().to_owned(),
            plugin => format!("{}/{}", self::plugin(plugin).unwrap_or(plugin), rule.name()),
        })
        .collect()
}

pub(crate) fn check_own<'n>(
    config: &serde_json::Value,
    mut rules: impl Iterator<Item = &'n String>,
) -> Result<()> {
    if let Some(name) = rules.find(|name| rule(name).is_none()) {
        let known = known_rules();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let hint = crate::rules::closest(name, &known);
        anyhow::bail!("unknown rule `{name}` in [lint.javascript]{hint}");
    }
    oxc_linter::Oxlintrc::from_json_value(config)
        .map(drop)
        .map_err(|error| anyhow::anyhow!("{error} in [lint.javascript]"))
}

pub(crate) fn validate(config: &serde_json::Value) -> Result<()> {
    serde_json::from_value::<oxc_linter::Oxlintrc>(config.clone())
        .map(drop)
        .map_err(|error| anyhow::anyhow!("the generated .oxlintrc.json is invalid: {error}"))
}

pub(crate) fn capture(root: &Path, args: &[OsString]) -> Result<Vec<u8>> {
    let command = invocation(args)
        .map_err(|rejected| anyhow::anyhow!("oxlint rejected its arguments: {:?}", rejected.0))?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let result = runner(command.command)
        .with_cwd(root.to_path_buf())
        .run(&mut stdout, &mut stderr);
    if could_not_run(&result) || stdout.is_empty() && !stderr.is_empty() {
        let said = [stdout, stderr].concat();
        anyhow::bail!("oxlint failed: {}", String::from_utf8_lossy(&said).trim());
    }
    Ok(stdout)
}

pub(crate) fn report(root: &Path) -> Result<Vec<u8>> {
    leave_out(false);
    let args = ["--format", "json"].map(OsString::from);
    let command = invocation(&args)
        .map_err(|rejected| anyhow::anyhow!("oxlint rejected its arguments: {:?}", rejected.0))?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let result = lenient(command.command, &Arc::default())
        .with_cwd(root.to_path_buf())
        .run(&mut stdout, &mut stderr);
    let found_nothing = matches!(result, CliRunResult::LintNoFilesFound);
    if found_nothing && !stdout.starts_with(b"{") {
        return Ok(b"{}".to_vec());
    }
    if could_not_run(&result) || stdout.is_empty() {
        let said = [stdout, stderr].concat();
        let said = crate::cli::without_colors(&String::from_utf8_lossy(&said));
        anyhow::bail!("{}", said.trim());
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_running_thread_pool_is_reused() {
        rayon::join(|| (), || ());
        super::parse(&[]).unwrap().command.handle_threads().unwrap();
    }

    fn args(given: &[&str]) -> Vec<std::ffi::OsString> {
        let files = (0..20).map(|at| format!("src/{at}.ts"));
        given
            .iter()
            .flat_map(|arg| match *arg {
                "FILES" => files.clone().collect(),
                arg => vec![arg.to_owned()],
            })
            .map(Into::into)
            .collect()
    }

    #[test]
    fn a_long_list_of_files_is_read_like_a_short_one() {
        for given in [
            &["FILES"][..],
            &["-D", "FILES"],
            &["--fix", "FILES", "--quiet"],
            &["--format", "json", "FILES", "-A", "no-debugger", "FILES"],
            &["--ignore-pattern", "FILES", "--ignore-pattern=x", "FILES"],
            &["FILES", "", "FILES"],
            &["-", "FILES"],
            &["FILES", "--", "FILES"],
            &["FILES", "--", "-x", "--fix", "FILES"],
            &["--", "FILES", "--", "FILES"],
            &["a b", "\u{e9}", "FILES"],
        ] {
            let args = args(given);
            let expected = super::parse_whole(&args);
            let short = super::parse_shortened(&args);
            match expected {
                Ok(expected) => {
                    let short = short.unwrap_or_else(|| panic!("{given:?} is not shortened"));
                    assert_eq!(format!("{short:?}"), format!("{expected:?}"), "{given:?}");
                }
                Err(_) => assert!(short.is_none(), "{given:?}"),
            }
        }
    }

    #[test]
    fn a_long_list_that_oxlint_rejects_is_still_rejected() {
        for given in [
            &["FILES", "../x.ts"][..],
            &["FILES", "../x.ts", "FILES"],
            &["FILES", "--no-such-flag", "FILES"],
            &["FILES", "--threads"],
            &["--threads", "FILES"],
        ] {
            let args = args(given);
            let expected = super::parse_whole(&args).unwrap_err();
            assert!(super::parse_shortened(&args).is_none(), "{given:?}");
            let rejected = super::parse(&args).unwrap_err();
            assert_eq!(format!("{:?}", rejected.0), format!("{expected:?}"));
        }
    }

    #[test]
    fn a_path_above_the_folder_is_named_in_full_and_an_option_keeps_its_value() {
        for count in [1, 30] {
            let mut given = vec!["--config".into(), "../ox.json".into(), "src/a.js".into()];
            given.extend((0..count).map(|at| format!("../{at}.js").into()));
            given.extend(["--".into(), "../-x.js".into()]);
            let invocation = super::invocation(&given).unwrap();
            let config = invocation.command.basic_options.config.clone();
            assert_eq!(config, Some("../ox.json".into()));
            let paths = invocation.paths();
            assert_eq!(paths.len(), count + 2);
            assert_eq!(paths[0], Path::new("src/a.js"));
            let is_plain = |path: &std::path::PathBuf| {
                let mut parts = path.components();
                parts.all(|part| part != std::path::Component::ParentDir)
            };
            assert!(paths.iter().all(is_plain), "{paths:?}");
            let last = paths.last().unwrap();
            assert_eq!(last.file_name(), Some("-x.js".as_ref()));
            assert!(last.is_absolute());
        }
    }

    #[test]
    fn a_few_files_are_not_shortened() {
        let few: Vec<_> = args(&["FILES"]).into_iter().take(4).collect();
        assert!(super::parse_shortened(&few).is_none());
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
