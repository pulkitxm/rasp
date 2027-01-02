#![allow(clippy::print_stdout)]

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufWriter, Write, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use clap::CommandFactory;
use log::error;

use args::GlobalConfigArgs;
use logging::set_up_logging;
use ruff_command_line::TerminalColor;
use ruff_db::diagnostic::{Diagnostic, Severity};
use ruff_linter::logging::LogLevel;
use ruff_linter::settings::flags::FixMode;
use ruff_linter::{SuppressionKind, fs, warn_user, warn_user_once};
use ruff_workspace::Settings;

use crate::args::{
    AnalyzeCommand, AnalyzeGraphCommand, Args, CheckCommand, Command, FormatCommand,
};
pub use crate::careful::fix_carefully;
pub use crate::discover::{
    Listing, dead_config, expect_files, may_configure, once_let_go, walkers,
};
pub use crate::findings::{Finding, Findings, Packed, Position, Repair, Replacement};
pub use crate::linked::rehearse;
pub use crate::logging::repeatable_warnings;
use crate::poll::{ChangeKind, Poll};
use crate::printer::{Flags as PrinterFlags, Printer};
pub use crate::reach::Reach;
pub use crate::session::{DepthLimit, Formatted, Found, Project};
pub use ruff_diagnostics::Applicability;

pub use crate::diagnostics::refuse_sources_with;

pub mod args;
mod cache;
mod careful;
pub mod chosen;
mod commands;
mod diagnostics;
mod diffs;
mod discover;
mod findings;
mod importers;
pub mod kept;
mod linked;
mod logging;
pub mod notebook;
pub use diagnostics::{has_unread, unread};
mod poll;
mod printer;
mod reach;
mod recall;
pub mod removed;
mod render;
mod repairs;
pub mod resolve;
mod session;
mod spread;
pub mod stdin;
mod tokens;
mod unchanged;
pub mod undone;
mod version;

pub use commands::check::{folders_read, linted_files, named_read};

pub fn place_panic_hook() {
    if !rasp_crash::panics_are_final() {
        drop(ruff_db::panic::catch_unwind(|| ()));
    }
}

#[derive(Copy, Clone, Debug)]
pub enum ExitStatus {
    /// Linting was successful and there were no linting errors.
    Success,
    /// Linting was successful but there were linting errors.
    Failure,
    /// Linting failed.
    Error,
}

impl From<ExitStatus> for ExitCode {
    fn from(status: ExitStatus) -> Self {
        match status {
            ExitStatus::Success => ExitCode::from(0),
            ExitStatus::Failure => ExitCode::from(1),
            ExitStatus::Error => ExitCode::from(2),
        }
    }
}

/// Returns true if the command should read from standard input.
fn is_stdin(files: &[PathBuf], stdin_filename: Option<&Path>) -> bool {
    // If the user provided a `--stdin-filename`, always read from standard input.
    if stdin_filename.is_some() {
        if let Some(file) = files.iter().find(|file| file.as_path() != Path::new("-")) {
            warn_user_once!(
                "Ignoring file {} in favor of standard input.",
                file.display()
            );
        }
        return true;
    }

    let [file] = files else {
        return false;
    };
    // If the user provided exactly `-`, read from standard input.
    file == Path::new("-")
}

/// Returns the default set of files if none are provided, otherwise returns provided files.
fn resolve_default_files(files: Vec<PathBuf>, is_stdin: bool) -> Vec<PathBuf> {
    if files.is_empty() {
        if is_stdin {
            vec![Path::new("-").to_path_buf()]
        } else {
            vec![Path::new(".").to_path_buf()]
        }
    } else {
        files
    }
}

pub fn warm_up() {
    std::sync::LazyLock::force(&ruff_linter::settings::DUMMY_VARIABLE_RGX);
    std::sync::LazyLock::force(&ruff_linter::rules::flake8_copyright::settings::COPYRIGHT);
}

pub fn run(args: Args) -> Result<ExitStatus> {
    set_up(&args)?;
    run_command(args)
}

pub struct Hooks<'a> {
    pub findings: Option<&'a mut Option<Findings>>,
    pub reach: Option<&'a mut Option<Reach>>,
    pub shown: fn(&str) -> Cow<'_, str>,
    pub escaped: fn(&str) -> Cow<'_, str>,
}

pub fn run_with(args: Args, hooks: Hooks<'_>) -> Result<ExitStatus> {
    set_up(&args)?;
    importers::forget();
    repairs::forget();
    match args.command {
        Command::Check(command) => check_with(command, args.global_options, hooks),
        command => run_command(Args { command, ..args }),
    }
}

static TOO_DEEP: std::sync::OnceLock<fn(&str) -> bool> = std::sync::OnceLock::new();

pub fn refuse_standard_input(is_too_deep: fn(&str) -> bool) {
    _ = TOO_DEEP.set(is_too_deep);
}

pub fn set_up(args: &Args) -> Result<()> {
    static DONE: AtomicBool = AtomicBool::new(false);
    // Set color before so all outputs are properly colored
    let color = TerminalColor::resolve(args.global_options.color);
    colored::control::set_override(color.should_colorize(&io::stdout()));
    if DONE.swap(true, Ordering::Relaxed) {
        return Ok(());
    }

    ruff_db::set_program_version(crate::version::version().to_string()).unwrap();

    set_up_logging(args.global_options.log_level())?;
    Ok(())
}

/// Run a CLI command without reinstalling the process-wide logger and panic hook.
pub fn run_command(
    Args {
        command,
        global_options,
    }: Args,
) -> Result<ExitStatus> {
    match command {
        Command::Version { output_format } => {
            commands::version::version(output_format)?;
            Ok(ExitStatus::Success)
        }
        Command::Rule {
            rule,
            all,
            output_format,
        } => {
            if all {
                commands::rule::rules(output_format)?;
            }
            if let Some(rule) = rule {
                commands::rule::rule(rule, output_format)?;
            }
            Ok(ExitStatus::Success)
        }
        Command::Config {
            option,
            output_format,
        } => {
            commands::config::config(option.as_deref(), output_format)?;
            Ok(ExitStatus::Success)
        }
        Command::Linter { output_format } => {
            commands::linter::linter(output_format)?;
            Ok(ExitStatus::Success)
        }
        Command::Clean => {
            commands::clean::clean(global_options.log_level())?;
            Ok(ExitStatus::Success)
        }
        Command::GenerateShellCompletion { shell } => {
            shell.generate(&mut Args::command(), &mut stdout());
            Ok(ExitStatus::Success)
        }
        Command::Check(args) => check(args, global_options),
        Command::Format(args) => format(args, global_options),
        Command::Analyze(AnalyzeCommand::Graph(args)) => analyze_graph(args, global_options),
    }
}

fn format(args: FormatCommand, global_options: GlobalConfigArgs) -> Result<ExitStatus> {
    let (cli, config_arguments) = args.partition(global_options)?;
    let root_project = resolve::resolve(&config_arguments, cli.stdin_filename.as_deref())?;
    if is_stdin(&cli.files, cli.stdin_filename.as_deref()) {
        commands::format_stdin::format_stdin(&cli, &config_arguments, &root_project)
    } else {
        let project = Project::new(cli, config_arguments, root_project);
        let formatted = project.find()?.format(&DepthLimit::none(), &mut stdout())?;
        Ok(formatted.status)
    }
}

fn analyze_graph(
    args: AnalyzeGraphCommand,
    global_options: GlobalConfigArgs,
) -> Result<ExitStatus> {
    let (cli, config_arguments) = args.partition(global_options)?;

    commands::analyze_graph::analyze_graph(cli, &config_arguments)
}

pub fn check(args: CheckCommand, global_options: GlobalConfigArgs) -> Result<ExitStatus> {
    let hooks = Hooks {
        findings: None,
        reach: None,
        shown: |text| Cow::Borrowed(text),
        escaped: |text| Cow::Borrowed(text),
    };
    check_with(args, global_options, hooks)
}

fn check_with(
    args: CheckCommand,
    global_options: GlobalConfigArgs,
    hooks: Hooks<'_>,
) -> Result<ExitStatus> {
    let (cli, config_arguments) = args.partition(global_options)?;

    // Construct the "default" settings. These are used when no `pyproject.toml`
    // files are present, or files are injected from outside of the hierarchy.
    let root_project = resolve::resolve(&config_arguments, cli.stdin_filename.as_deref())?;

    let mut writer: Box<dyn Write> = match cli.output_file {
        _ if linked::is_rehearsing() => Box::new(io::sink()),
        Some(path) if !cli.watch => {
            colored::control::set_override(false);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let file = File::create(path)?;
            Box::new(BufWriter::new(file))
        }
        _ => Box::new(BufWriter::new(rasp_write::stdout())),
    };
    if hooks.findings.is_some() {
        colored::control::set_override(false);
    }
    let stderr_writer = Box::new(BufWriter::new(rasp_write::stderr()));

    let is_stdin = is_stdin(&cli.files, cli.stdin_filename.as_deref());
    let files = resolve_default_files(cli.files, is_stdin);

    if cli.show_settings {
        commands::show_settings::show_settings(
            &files,
            &root_project,
            &config_arguments,
            &mut writer,
        )?;
        return Ok(ExitStatus::Success);
    }
    if cli.show_files {
        commands::show_files::show_files(&files, &root_project, &config_arguments, &mut writer)?;
        return Ok(ExitStatus::Success);
    }

    // Extract options that are included in `Settings`, but only apply at the top
    // level.
    let Settings {
        fix,
        fix_only,
        unsafe_fixes,
        output_format,
        show_fixes,
        ..
    } = root_project.project.settings;

    // Fix rules are as follows:
    // - By default, generate all fixes, but don't apply them to the filesystem.
    // - If `--fix` or `--fix-only` is set, apply applicable fixes to the filesystem (or
    //   print them to stdout, if we're reading from stdin).
    // - If `--diff` or `--fix-only` are set, don't print any violations (only applicable fixes)
    // - By default, applicable fixes only include [`Applicability::Automatic`], but if
    //   `--unsafe-fixes` is set, then [`Applicability::Suggested`] fixes are included.

    let fix_mode = if cli.diff {
        FixMode::Diff
    } else if fix || fix_only {
        FixMode::Apply
    } else {
        FixMode::Generate
    };

    let cache = !cli.no_cache;
    let noqa = !cli.ignore_noqa;
    let mut printer_flags = PrinterFlags::empty();
    if !(cli.diff || fix_only) {
        printer_flags |= PrinterFlags::SHOW_VIOLATIONS;
    }
    if show_fixes {
        printer_flags |= PrinterFlags::SHOW_FIX_SUMMARY;
    }

    #[cfg(debug_assertions)]
    if cache {
        // `--no-cache` doesn't respect code changes, and so is often confusing during
        // development.
        warn_user!("Detected debug build without --no-cache.");
    }

    let suppression = cli
        .add_noqa
        .as_ref()
        .map(|reason| (reason, SuppressionKind::Noqa, "--add-noqa"))
        .or_else(|| {
            cli.add_ignore
                .as_ref()
                .map(|reason| (reason, SuppressionKind::Ignore, "--add-ignore"))
        });

    if let Some((reason, suppression_kind, flag)) = suppression {
        if !fix_mode.is_generate() {
            warn_user!("--fix is incompatible with {flag}.");
        }
        if reason.contains(['\n', '\r']) {
            return Err(anyhow::anyhow!(
                "{flag} <reason> cannot contain newline characters"
            ));
        }

        let reason_opt = (!reason.is_empty()).then_some(reason.as_str());

        let modifications = commands::add_noqa::add_noqa(
            &files,
            &root_project,
            &config_arguments,
            reason_opt,
            suppression_kind,
        )?;
        let is_too_deep = diagnostics::report_too_deep();
        if modifications > 0
            && config_arguments.log_level >= LogLevel::Default
            && !linked::is_rehearsing()
        {
            let s = if modifications == 1 { "" } else { "s" };
            let suppression = match suppression_kind {
                SuppressionKind::Noqa => "noqa directive",
                SuppressionKind::Ignore => "ignore comment",
            };
            writeln!(
                rasp_write::stderr().lock(),
                "Added {modifications} {suppression}{s}."
            )?;
        }
        if diagnostics::has_unread() {
            if config_arguments.log_level == LogLevel::Quiet {
                for (path, reason) in diagnostics::unread() {
                    writeln!(
                        rasp_write::stderr().lock(),
                        "error: Failed to lint {}: {reason}",
                        path.display()
                    )?;
                }
            }
            return Ok(ExitStatus::Error);
        }
        if diagnostics::has_refused() && !cli.exit_zero {
            return Ok(ExitStatus::Failure);
        }
        return Ok(if is_too_deep {
            ExitStatus::Failure
        } else {
            ExitStatus::Success
        });
    }

    let printer = Printer::new(
        output_format,
        config_arguments.log_level,
        fix_mode,
        unsafe_fixes,
        printer_flags,
    );

    // the settings should already be combined with the CLI overrides at this point
    // TODO: this should reference the global preview mode once https://github.com/astral-sh/ruff/issues/8232
    //   is resolved.
    let preview = root_project.project.settings.linter.preview;
    let prefer_rule_codes = root_project.project.settings.output_prefer_rule_codes;

    if cli.watch {
        // Configure the file watcher.
        let mut watched = files.clone();
        watched.extend(root_project.project.config_path().map(Path::to_path_buf));
        let mut poll = Poll::start(watched)?;

        // Perform an initial run instantly.
        Printer::clear_screen()?;
        printer.write_to_user("Starting linter in watch mode...\n");

        let diagnostics = commands::check::check(
            &files,
            &root_project,
            &config_arguments,
            cache.into(),
            noqa.into(),
            fix_mode,
            unsafe_fixes,
            false,
        )?;
        printer.write_continuously(&mut writer, &diagnostics, preview, prefer_rule_codes)?;

        // In watch mode, we may need to re-resolve the configuration.
        // TODO(charlie): Re-compute other derivative values, like the `printer`.
        let mut root_project = root_project;

        loop {
            let change_kind = poll.next_change();

            if matches!(change_kind, ChangeKind::Configuration) {
                root_project = resolve::resolve(&config_arguments, cli.stdin_filename.as_deref())?;
            }
            Printer::clear_screen()?;
            printer.write_to_user("File change detected...\n");

            let diagnostics = commands::check::check(
                &files,
                &root_project,
                &config_arguments,
                cache.into(),
                noqa.into(),
                fix_mode,
                unsafe_fixes,
                false,
            )?;
            printer.write_continuously(&mut writer, &diagnostics, preview, prefer_rule_codes)?;
        }
    }
    // Generate lint violations.
    let mut diagnostics = if is_stdin {
        commands::check_stdin::check_stdin(
            cli.stdin_filename.map(fs::normalize_path).as_deref(),
            &root_project,
            &config_arguments,
            noqa.into(),
            fix_mode,
        )?
    } else {
        commands::check::check(
            &files,
            &root_project,
            &config_arguments,
            cache.into(),
            noqa.into(),
            fix_mode,
            unsafe_fixes,
            hooks.findings.is_some(),
        )?
    };

    // Always try to print violations (though the printer itself may suppress output)
    // If we're writing fixes via stdin, the transformed source code goes to the writer
    // so send the summary to stderr instead
    let mut summary_writer = if is_stdin && matches!(fix_mode, FixMode::Apply | FixMode::Diff) {
        stderr_writer
    } else {
        writer
    };
    if let Some(reach) = hooks.reach {
        *reach = diagnostics.reach.take();
    }
    let clean = (diagnostics.inner.is_empty() && diagnostics.recalled.is_empty())
        || chosen::only_warnings(&diagnostics);
    if let Some(findings) = hooks.findings {
        if printer_flags.intersects(PrinterFlags::SHOW_VIOLATIONS) {
            let indexes = &diagnostics.notebook_indexes;
            let mut found = std::mem::take(&mut diagnostics.recalled);
            found.push(findings::pack(&diagnostics.inner, indexes, preview));
            *findings = Some(Findings {
                files: found,
                applied: unsafe_fixes.required_applicability(),
            });
        }
    } else if cli.statistics {
        printer.write_statistics(&diagnostics, &mut summary_writer)?;
    } else if is_stdin {
        let mut text = Vec::new();
        printer.write_once(&diagnostics, &mut text, preview, prefer_rule_codes)?;
        let text = String::from_utf8_lossy(&text);
        summary_writer.write_all((hooks.shown)(&text).as_bytes())?;
        summary_writer.flush()?;
    } else {
        let mut text = Vec::new();
        printer.write_once(&diagnostics, &mut text, preview, prefer_rule_codes)?;
        let text = String::from_utf8_lossy(&text);
        summary_writer.write_all((hooks.escaped)(&text).as_bytes())?;
        summary_writer.flush()?;
    }

    let is_unreported = fix_only || cli.diff;
    if is_unreported || cli.exit_zero {
        for diagnostic in &diagnostics.inner {
            let span = diagnostic.primary_span();
            let file = span.as_ref().and_then(|span| span.as_ruff_file());
            let name = file.map_or("-", |file| file.name());
            if diagnostic.name() == "io-error"
                || diagnostic.is_invalid_syntax() && diagnostics::is_unparsed(name)
            {
                diagnostics::mark_unread();
                if is_unreported && config_arguments.log_level > LogLevel::Silent {
                    let range = span.as_ref().and_then(ruff_db::diagnostic::Span::range);
                    let place = file
                        .zip(range)
                        .filter(|_| !name.ends_with(".ipynb"))
                        .map(|(file, range)| file.to_source_code().line_column(range.start()))
                        .map(|start| format!(":{}:{}", start.line, start.column));
                    writeln!(
                        rasp_write::stderr().lock(),
                        "error: Failed to lint {name}{}: {}",
                        place.unwrap_or_default(),
                        diagnostic.concise_message()
                    )?;
                }
            }
        }
    }
    let is_too_deep = is_unreported && diagnostics::report_too_deep();
    if diagnostics::has_unread() {
        return Ok(ExitStatus::Error);
    }

    if !cli.exit_zero {
        let max_severity = diagnostics
            .inner
            .iter()
            .map(Diagnostic::severity)
            .max()
            .unwrap_or(Severity::Info);
        if max_severity.is_fatal() {
            // When a panic/fatal error is reported, prompt the user to open an issue on github.
            // Printing the message here instead of attaching it to the diagnostic ensures that we
            // only print it once instead of repeating it for each diagnostic. Prints to stderr to
            // prevent the message from being captured by tools parsing the normal output.
            let message = "Panic during linting indicates a bug in Ruff. If you could open an issue at:

https://github.com/astral-sh/ruff/issues/new?title=%5BLinter%20panic%5D

...with the relevant file contents, the `pyproject.toml` settings, and the stack trace above, we'd be very appreciative!
";
            error!("{message}");
            return Ok(ExitStatus::Error);
        }
        if cli.diff {
            // If we're printing a diff, we always want to exit non-zero if there are
            // any fixable violations (since we've printed the diff, but not applied the
            // fixes).
            if !diagnostics.fixed.is_empty() || is_too_deep || diagnostics::has_refused() {
                return Ok(ExitStatus::Failure);
            }
        } else if is_too_deep || fix_only && diagnostics::has_refused() {
            return Ok(ExitStatus::Failure);
        } else if fix_only {
            // If we're only fixing, we want to exit zero (since we've fixed all fixable
            // violations), unless we're explicitly asked to exit non-zero on fix.
            if cli.exit_non_zero_on_fix {
                if !diagnostics.fixed.is_empty() {
                    return Ok(ExitStatus::Failure);
                }
            }
        } else {
            // If we're running the linter (not just fixing), we want to exit non-zero if
            // there are any violations, unless we're explicitly asked to exit zero on
            // fix.
            if cli.exit_non_zero_on_fix {
                if !diagnostics.fixed.is_empty() || !clean {
                    return Ok(ExitStatus::Failure);
                }
            } else {
                if !clean {
                    return Ok(ExitStatus::Failure);
                }
            }
        }
    }
    Ok(ExitStatus::Success)
}
