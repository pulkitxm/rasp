use std::io::Write;
use std::path::Path;

use anyhow::Result;
use log::error;

use ruff_linter::source_kind::{SourceError, SourceKind};
use ruff_python_ast::SourceType;
use ruff_workspace::FormatterSettings;
use ruff_workspace::resolver::{Resolver, RootProject, match_exclusion, project_file_at_path};
use ruff_workspace::script::script;

use crate::ExitStatus;
use crate::args::{ConfigArguments, FormatArguments, FormatRange};
use crate::commands::format::{
    ENGINE, FormatCommandError, FormatMode, FormatResult, FormattedSource, format_source,
    warn_incompatible_formatter_settings, why_kept,
};
use crate::session::DepthLimit;
use crate::stdin::{parrot_stdin, read_from_stdin};

/// Run the formatter over a single file, read from `stdin`.
pub(crate) fn format_stdin(
    cli: &FormatArguments,
    config_arguments: &ConfigArguments,
    root_project: &RootProject,
) -> Result<ExitStatus> {
    let mut resolver = Resolver::new(root_project);
    warn_incompatible_formatter_settings(resolver.settings());

    let mode = FormatMode::from_cli(cli);

    if resolver.force_exclude() {
        if let Some(filename) = cli.stdin_filename.as_deref() {
            if !project_file_at_path(filename, &mut resolver, config_arguments)? {
                if mode.is_write() {
                    parrot_stdin()?;
                }
                return Ok(ExitStatus::Success);
            }

            if filename.file_name().is_some_and(|name| {
                match_exclusion(filename, name, &resolver.root_settings().formatter.exclude)
            }) {
                if mode.is_write() {
                    parrot_stdin()?;
                }
                return Ok(ExitStatus::Success);
            }
        }
    }

    let path = cli.stdin_filename.as_deref();
    let settings = &resolver.root_settings().formatter;

    let source_type = path.map_or_default(|path| settings.extension.get_source_type(path));
    if source_type.is_toml() {
        if mode.is_write() {
            parrot_stdin()?;
        }
        return Ok(ExitStatus::Success);
    }

    // Read the source from stdin.
    let source_code = match read_from_stdin() {
        Ok(source_code) => source_code,
        Err(err) => {
            let err = FormatCommandError::Read(path.map(Path::to_path_buf), err.into());
            error!("{err}");
            return Ok(ExitStatus::Error);
        }
    };
    if crate::TOO_DEEP
        .get()
        .is_some_and(|is_too_deep| is_too_deep(&source_code))
    {
        let path = path.unwrap_or_else(|| Path::new("-"));
        error!(
            "Failed to format {}: nested too deeply to format",
            path.display()
        );
        return Ok(ExitStatus::Error);
    }
    let project = &root_project.project;
    let script = match script(
        project,
        config_arguments,
        config_arguments.script_configuration(),
        path,
        source_type,
        &source_code,
    ) {
        Ok(script) => script,
        Err(err) => {
            let path = path.unwrap_or_else(|| Path::new("-"));
            let err = FormatCommandError::Configuration(path.to_owned(), err);
            error!("{err}");
            return Ok(ExitStatus::Error);
        }
    };
    if let Some(script) = &script {
        warn_incompatible_formatter_settings(std::iter::once(script.settings(&project.settings)));
    }
    let settings = match &script {
        Some(script) => &script.settings(&project.settings).formatter,
        None => &project.settings.formatter,
    };
    // Format the file.
    match format_source_code(path, cli.range, settings, source_type, source_code, mode) {
        Ok(result) => match mode {
            FormatMode::Write => Ok(ExitStatus::Success),
            FormatMode::Check | FormatMode::Diff => {
                if result.is_formatted() || result.is_kept() {
                    Ok(ExitStatus::Failure)
                } else {
                    Ok(ExitStatus::Success)
                }
            }
        },
        Err(err) => {
            error!("{err}");
            Ok(ExitStatus::Error)
        }
    }
}

/// Format source code read from `stdin`.
fn format_source_code(
    path: Option<&Path>,
    range: Option<FormatRange>,
    settings: &FormatterSettings,
    source_type: SourceType,
    source_code: String,
    mode: FormatMode,
) -> Result<FormatResult, FormatCommandError> {
    let source_kind = match SourceKind::from_source_code(source_code.clone(), source_type) {
        Ok(Some(source_kind)) => source_kind,
        Ok(None) => {
            if mode.is_write() {
                echo(&source_code, path)?;
            }
            return Ok(FormatResult::Unchanged);
        }
        Err(err) => {
            return Err(FormatCommandError::Read(path.map(Path::to_path_buf), err));
        }
    };

    // Format the source.
    let _working = rasp_crash::reading(ENGINE, path.unwrap_or_else(|| Path::new("-")));
    let mut kept = None;
    let formatted = match format_source(&source_kind, path, settings, range, &DepthLimit::none())? {
        FormattedSource::Formatted(formatted) => {
            kept = path.and_then(|path| why_kept(path, &source_kind, &formatted));
            match kept {
                Some(_) => FormattedSource::Unchanged,
                None => FormattedSource::Formatted(formatted),
            }
        }
        unformatted => unformatted,
    };

    match &formatted {
        FormattedSource::Formatted(formatted) => match mode {
            FormatMode::Write => {
                let mut writer = rasp_write::stdout().lock();
                formatted
                    .write(&mut writer)
                    .map_err(|err| FormatCommandError::Write(path.map(Path::to_path_buf), err))?;
            }
            FormatMode::Check => {}
            FormatMode::Diff => {
                write!(
                    &mut rasp_write::stdout().lock(),
                    "{}",
                    source_kind.diff(formatted, path).unwrap()
                )
                .map_err(|err| {
                    FormatCommandError::Write(path.map(Path::to_path_buf), SourceError::Io(err))
                })?;
            }
        },
        FormattedSource::Unchanged | FormattedSource::TooDeep => {
            // Write to stdout regardless of whether the source was formatted
            if mode.is_write() {
                echo(&source_code, path)?;
            }
        }
    }

    Ok(kept.map_or_else(|| FormatResult::from(formatted), FormatResult::Kept))
}

fn echo(source_code: &str, path: Option<&Path>) -> Result<(), FormatCommandError> {
    rasp_write::stdout()
        .lock()
        .write_all(source_code.as_bytes())
        .map_err(|err| FormatCommandError::Write(path.map(Path::to_path_buf), SourceError::Io(err)))
}
