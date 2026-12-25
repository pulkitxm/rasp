#![allow(clippy::print_stdout)]

use std::fs::File;
use std::io::{self, BufWriter, Write, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::channel;

use anyhow::Result;
use clap::CommandFactory;
use colored::Colorize;
use log::error;
use notify::{RecursiveMode, Watcher, recommended_watcher};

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
pub use crate::findings::{Finding, Position};
pub use crate::logging::repeatable_warnings;
use crate::printer::{Flags as PrinterFlags, Printer};
pub use crate::reach::Reach;
pub use crate::session::{DepthLimit, Formatted, Found, Project};

pub mod args;
mod cache;
mod commands;
mod diagnostics;
mod findings;
mod logging;
pub mod notebook;
pub use diagnostics::{has_unread, unread};
mod printer;
mod reach;
mod recall;
pub mod resolve;
mod session;
mod stdin;
mod unchanged;
pub mod undone;
mod unsaved;
mod version;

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

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum ChangeKind {
    Configuration,
    SourceFile,
}

/// Return the [`ChangeKind`] based on the list of modified file paths.
///
/// Returns `None` if no relevant changes were detected.
fn change_detected(event: &notify::Event) -> Option<ChangeKind> {
    // If any `.toml` files were modified, return `ChangeKind::Configuration`. Otherwise, return
    // `ChangeKind::SourceFile` if any `.py`, `.pyi`, `.pyw`, or `.ipynb` files were modified.
    let mut source_file = false;

    // On queue overflow, inotify sends a rescan request as a pathless `Other` event.
    if event.need_rescan() {
        return Some(ChangeKind::Configuration);
    }

    if event.kind.is_access() || event.kind.is_other() {
        return None;
    }

    for path in &event.paths {
        if let Some(suffix) = path.extension() {
            match suffix.to_str() {
                Some("toml") => {
                    return Some(ChangeKind::Configuration);
                }
                Some("py" | "pyi" | "pyw" | "ipynb") => source_file = true,
                _ => {}
            }
        }
    }
    if source_file {
        return Some(ChangeKind::SourceFile);
    }
    None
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

pub fn run(args: Args) -> Result<ExitStatus> {
    set_up(&args)?;
    run_command(args)
}

pub struct Hooks<'a> {
    pub findings: Option<&'a mut Option<Vec<Finding>>>,
    pub reach: Option<&'a mut Option<Reach>>,
}

pub fn run_with(args: Args, hooks: Hooks<'_>) -> Result<ExitStatus> {
    match args.command {
        Command::Check(command) => check_with(command, args.global_options, hooks),
        command => run_command(Args { command, ..args }),
    }
}

pub fn set_up(args: &Args) -> Result<()> {
    // Set color before so all outputs are properly colored
    let color = TerminalColor::resolve(args.global_options.color);
    colored::control::set_override(color.should_colorize(&io::stdout()));

    {
        ruff_db::set_program_version(crate::version::version().to_string()).unwrap();
        let default_panic_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            writeln!(
                rasp_write::stderr().lock(),
                r#"
{}{} {} If you could open an issue at:

    https://github.com/astral-sh/ruff/issues/new?title=%5BPanic%5D

...quoting the executed command, along with the relevant file contents and `pyproject.toml` settings, we'd be very appreciative!
"#,
                "error".red().bold(),
                ":".bold(),
                "Ruff crashed.".bold(),
            ).ok();
            default_panic_hook(info);
        }));
    }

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
        if modifications > 0 && config_arguments.log_level >= LogLevel::Default {
            let s = if modifications == 1 { "" } else { "s" };
            let suppression = match suppression_kind {
                SuppressionKind::Noqa => "noqa directive",
                SuppressionKind::Ignore => "ignore comment",
            };
            #[expect(clippy::print_stderr)]
            {
                eprintln!("Added {modifications} {suppression}{s}.");
            }
        }
        if diagnostics::has_unread() {
            if config_arguments.log_level == LogLevel::Quiet {
                for (path, reason) in diagnostics::unread() {
                    #[expect(clippy::print_stderr)]
                    {
                        eprintln!("error: Failed to lint {}: {reason}", path.display());
                    }
                }
            }
            return Ok(ExitStatus::Error);
        }
        if diagnostics::has_refused() {
            return Ok(ExitStatus::Failure);
        }
        return Ok(ExitStatus::Success);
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
        let (tx, rx) = channel();
        let mut watcher = recommended_watcher(tx)?;
        for file in &files {
            watcher.watch(file, RecursiveMode::Recursive)?;
        }
        if let Some(file) = root_project.project.config_path() {
            watcher.watch(file, RecursiveMode::Recursive)?;
        }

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
            let Some(change_kind) = change_detected(&rx.recv()??) else {
                continue;
            };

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
    let clean = diagnostics.inner.is_empty() && diagnostics.recalled.is_empty();
    if let Some(findings) = hooks.findings {
        if config_arguments.log_level > LogLevel::Silent
            && printer_flags.intersects(PrinterFlags::SHOW_VIOLATIONS)
        {
            let mut found = findings::collect(&diagnostics, preview);
            found.append(&mut diagnostics.recalled);
            *findings = Some(found);
        }
    } else if cli.statistics {
        printer.write_statistics(&diagnostics, &mut summary_writer)?;
    } else {
        printer.write_once(
            &diagnostics,
            &mut summary_writer,
            preview,
            prefer_rule_codes,
        )?;
    }

    let unsaved = fix_only && unsaved::name(&diagnostics);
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
                    #[expect(clippy::print_stderr)]
                    {
                        eprintln!(
                            "error: Failed to lint {}: {}",
                            name,
                            diagnostic.concise_message()
                        );
                    }
                }
            }
        }
    }
    if diagnostics::has_unread() {
        return Ok(ExitStatus::Error);
    }

    if !cli.exit_zero {
        if unsaved {
            return Ok(ExitStatus::Failure);
        }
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
            if !diagnostics.fixed.is_empty() || diagnostics::has_refused() {
                return Ok(ExitStatus::Failure);
            }
        } else if fix_only && diagnostics::has_refused() {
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
