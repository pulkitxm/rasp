use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use rasp_infra::tflint;

use super::Found;
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TerraformLint {
    config: Option<String>,
}

pub(crate) fn is_terraform(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "tf" | "tfvars"))
        || name.ends_with(".tftest.hcl")
}

pub(crate) fn is_linted(name: &str) -> bool {
    is_terraform(name) || name.ends_with(".tf.json")
}

pub(crate) fn format(text: &str) -> Result<String> {
    Ok(rasp_infra::hcl::format(text)?)
}

fn config_file(root: &Path, options: &TerraformLint) -> Result<Option<PathBuf>> {
    if let Some(value) = &options.config {
        let path = root.join(value);
        if !path.is_file() {
            bail!("tflint config {} does not exist", path.display());
        }
        return Ok(Some(path));
    }
    let default = root.join(".tflint.hcl");
    Ok(default.is_file().then_some(default))
}

fn in_hidden_dir(file: &str) -> bool {
    file.rsplit_once('/')
        .is_some_and(|(dir, _)| dir.split('/').any(|part| part.starts_with('.')))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &TerraformLint) -> Result<Vec<Found>> {
    let config = config_file(root, options)?;
    let text = config
        .as_deref()
        .map(|path| {
            std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
        })
        .transpose()?;
    let selected: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .filter(|file| !in_hidden_dir(file))
        .collect();
    let modules: BTreeSet<PathBuf> = selected
        .iter()
        .filter_map(|file| Path::new(file).parent().map(Path::to_path_buf))
        .collect();
    let modules: Vec<PathBuf> = modules.into_iter().collect();
    let report = tflint::lint(root, &modules, config.as_deref().zip(text.as_deref()))
        .with_context(|| {
            config
                .as_ref()
                .map_or_default(|path| path.display().to_string())
        })?;
    super::notes(&report.notices);
    let config = config.map_or_default(|path| crate::engine::relative(root, &path));
    let mut seen = HashSet::new();
    Ok(report
        .findings
        .into_iter()
        .map(|finding| {
            if finding.path.is_empty() {
                tflint::Finding {
                    path: config.clone(),
                    ..finding
                }
            } else {
                finding
            }
        })
        .filter(|finding| {
            finding.path == config
                || selected.contains(&finding.path)
                || !root.join(&finding.path).exists()
        })
        .filter(|finding| {
            seen.insert((
                finding.path.clone(),
                finding.line,
                finding.column,
                finding.rule,
                finding.message.clone(),
            ))
        })
        .map(|finding| Found {
            rule: format!("tflint/{}", finding.rule),
            severity: match finding.severity {
                tflint::Severity::Error => Severity::Error,
                tflint::Severity::Warning | tflint::Severity::Notice => Severity::Warn,
            },
            path: finding.path,
            line: finding.line,
            column: finding.column,
            end_line: finding.end_line,
            end_column: finding.end_column,
            message: finding.message,
            fixes: Vec::new(),
        })
        .collect())
}
