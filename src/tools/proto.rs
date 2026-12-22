use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use rasp_infra::buf;

use super::Found;
use crate::diagnostic::Severity;

pub(crate) fn is_proto(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "proto")
}

pub(crate) fn format(text: &str) -> Result<String> {
    Ok(rasp_infra::proto::format(text)?)
}

fn module(root: &Path, file: &Path) -> PathBuf {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("buf.yaml").is_file() || dir.join("buf.work.yaml").is_file())
        .unwrap_or(root)
        .to_path_buf()
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Vec<Found>> {
    let mut modules: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for file in files {
        let wanted = modules.entry(module(root, file)).or_default();
        let _ = wanted.insert(crate::engine::relative(root, file));
    }
    let mut found = Vec::new();
    for (dir, wanted) in modules {
        let report = buf::lint(&buf::Disk::new(&dir), ".")
            .map_err(|error| anyhow!("{}: {error}", dir.display()))?;
        let relative = |path: &str| crate::engine::relative(root, &dir.join(path));
        let notices: Vec<String> = report
            .notices
            .iter()
            .map(|notice| format!("{}: {}", relative(&notice.path), notice.message))
            .collect();
        super::notes(&notices);
        found.extend(report.findings.into_iter().filter_map(|finding| {
            let path = relative(&finding.path);
            wanted.contains(&path).then(|| Found {
                rule: format!("buf/{}", finding.rule),
                severity: Severity::Error,
                path,
                line: finding.range.start_line.max(1),
                column: finding.range.start_column.max(1),
                end_line: finding.range.end_line.max(1),
                end_column: finding.range.end_column.max(1),
                message: finding.message,
                fixes: Vec::new(),
            })
        }));
    }
    Ok(found)
}
