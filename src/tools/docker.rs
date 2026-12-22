use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use rasp_ci::docker::{Analysis, Config, Environment, Locations, analyse};
use rasp_ci::shell::Script;

use super::Found;
use super::lint_cache::Linted;
use super::shell_scripts::Shellcheck;
use crate::diagnostic::Severity;
use crate::lang::Lang;

pub(crate) fn is_dockerfile(name: &str) -> bool {
    Lang::detect(name) == Lang::Dockerfile
}

pub(crate) fn may_be_image(name: &str) -> bool {
    name.starts_with("Dockerfile.") || name.starts_with("Containerfile.")
}

pub(crate) fn is_image(path: &Path, text: &str) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(may_be_image)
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

pub(crate) fn config_file(root: &Path) -> Option<PathBuf> {
    let config_home = if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "XDG_CONFIG_HOME"
    };
    let locations = Locations {
        config_home: std::env::var_os(config_home).map(PathBuf::from),
        home: std::env::home_dir(),
    };
    Config::find(root, &locations)
}

fn config(root: &Path) -> Result<Config> {
    let config = match config_file(root) {
        Some(path) => std::fs::read_to_string(&path)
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
    let analyses = files
        .iter()
        .map(|file| {
            let source =
                std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
            Ok(analyse(&String::from_utf8_lossy(&source), &config))
        })
        .collect::<Result<Vec<Analysis>>>()?;
    let scripts: Vec<&[Script]> = analyses.iter().map(Analysis::scripts).collect();
    let shellcheck = Shellcheck {
        linter: "hadolint",
        root,
        follow_sources: false,
    };
    let paths: Vec<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let checked = shellcheck.check_files(&paths, &scripts);
    let mut found = Vec::new();
    for ((path, analysis), issues) in paths.iter().zip(analyses).zip(checked.issues) {
        found.extend(analysis.finish(&issues).into_iter().map(|finding| Found {
            rule: format!("hadolint/{}", finding.rule),
            severity: match finding.severity {
                rasp_ci::Severity::Error | rasp_ci::Severity::Warning => Severity::Error,
                rasp_ci::Severity::Info | rasp_ci::Severity::Style => Severity::Warn,
            },
            path: path.clone(),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.end_column,
            message: finding.message,
            fixes: Vec::new(),
        }));
    }
    Ok(Linted {
        found,
        failed: checked.failed,
        unchecked: checked.unchecked,
        ..Linted::default()
    })
}
