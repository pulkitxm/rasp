use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Result;
use rasp_ci::docker::{Analysis, Config, Environment, Locations, analyse};

use super::lint_cache::Linted;
use super::shell_scripts::{Embedded, Shellcheck};
use super::{FileFailure, Found, Linter, begin};
use crate::diagnostic::Severity;
use crate::lang::Lang;
use crate::text::Text;

pub(crate) fn is_dockerfile(name: &str) -> bool {
    Lang::detect(name) == Lang::Dockerfile
}

pub(crate) fn may_be_image(name: &str) -> bool {
    name.starts_with("Dockerfile.") || name.starts_with("Containerfile.")
}

pub(crate) fn is_image(path: &Path, text: &str) -> bool {
    path.file_name()
        .is_some_and(|name| may_be_image(&name.to_string_lossy()))
        && text
            .lines()
            .find(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .is_some_and(|line| {
                let mut words = line.split_whitespace();
                let starts = words.next().is_some_and(|word| {
                    ["FROM", "ARG"]
                        .iter()
                        .any(|start| word.eq_ignore_ascii_case(start))
                });
                starts && words.nth(1) != Some("import")
            })
}

pub(crate) fn holds_image(path: &Path) -> bool {
    rasp_write::is_there(path)
        && rasp_write::read(path).map_or_else(
            |error| error.kind() != ErrorKind::NotFound,
            |bytes| is_image(path, &String::from_utf8_lossy(&bytes)),
        )
}

fn locations() -> Locations {
    let config_home = if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "XDG_CONFIG_HOME"
    };
    Locations {
        config_home: std::env::var_os(config_home).map(PathBuf::from),
        home: std::env::home_dir(),
    }
}

pub(crate) fn config_places(root: &Path) -> Vec<PathBuf> {
    Config::places(root, &locations())
}

pub(crate) fn config_file(root: &Path) -> Option<PathBuf> {
    Config::find(root, &locations())
}

fn config(root: &Path) -> Result<Config> {
    let file = config_file(root);
    let _reading = file
        .as_deref()
        .map(|file| rasp_crash::reading(Linter::Hadolint.tool(), file));
    let config = match file {
        Some(path) => rasp_write::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| Config::parse(&text))
            .map_err(|reason| anyhow::anyhow!("hadolint failed: {}: {reason}", path.display()))?,
        None => Config::default(),
    };
    let variable = |name: &str| std::env::var(format!("HADOLINT_{name}")).ok();
    Ok(config.with_environment(&Environment {
        ignore: variable("IGNORE"),
        override_error: variable("OVERRIDE_ERROR"),
        override_warning: variable("OVERRIDE_WARNING"),
        override_info: variable("OVERRIDE_INFO"),
        override_style: variable("OVERRIDE_STYLE"),
        trusted_registries: variable("TRUSTED_REGISTRIES"),
        require_labels: variable("REQUIRE_LABELS"),
        strict_labels: variable("STRICT_LABELS"),
        disable_ignore_pragma: variable("DISABLE_IGNORE_PRAGMA"),
        no_fail: variable("NOFAIL"),
        failure_threshold: variable("FAILURE_THRESHOLD"),
    }))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let config = config(root)?;
    let mut failed = Vec::new();
    let mut checked: Vec<(&PathBuf, String, Analysis)> = Vec::new();
    for file in files {
        let _working = match begin(Linter::Hadolint.tool(), root, file) {
            Ok(working) => working,
            Err(failure) => {
                failed.push(failure);
                continue;
            }
        };
        let path = crate::engine::relative(root, file);
        match rasp_write::read(file) {
            Ok(source) => {
                let analysis = analyse(&String::from_utf8_lossy(&source), &config);
                checked.push((file, path, analysis));
            }
            Err(error) => failed.push(FileFailure {
                tool: Linter::Hadolint.tool(),
                path,
                reason: error.to_string(),
            }),
        }
    }
    let shellcheck = Shellcheck {
        root,
        follow_sources: false,
        reads_settings: false,
    };
    let scripts: Vec<Embedded<'_>> = checked
        .iter()
        .map(|(_, path, analysis)| Embedded {
            path,
            scripts: analysis.scripts(),
            lines: analysis.script_lines().collect(),
        })
        .collect();
    let results = shellcheck.check_files(&scripts);
    failed.extend(results.failed);
    let paths = checked.iter().map(|(_, path, _)| path.clone());
    let deps = paths.zip(results.sources).collect();
    let mut found = Vec::new();
    for ((file, path, analysis), issues) in checked.into_iter().zip(results.issues) {
        let _working = rasp_crash::working(Linter::Hadolint.tool(), file);
        let checked = analysis.finish(&issues);
        failed.extend(checked.unchecked.iter().map(|unchecked| FileFailure {
            tool: Linter::Hadolint.tool(),
            path: path.clone(),
            reason: unchecked.to_string(),
        }));
        found.extend(checked.findings.into_iter().map(|finding| Found {
            rule: format!("hadolint/{}", finding.rule).into(),
            severity: match finding.severity {
                rasp_ci::Severity::Error | rasp_ci::Severity::Warning => Severity::Error,
                rasp_ci::Severity::Info | rasp_ci::Severity::Style => Severity::Warn,
            },
            path: Text::from(&path),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.end_column,
            message: finding.message.into(),
            has_fix: false,
            fixes: Vec::new(),
        }));
    }
    Ok(Linted {
        found,
        deps,
        failed,
        ..Linted::default()
    })
}
