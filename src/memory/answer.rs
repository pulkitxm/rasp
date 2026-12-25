use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cli::Scan;
use crate::diagnostic::{Diagnostic, Severity};
use crate::output::Others;
use crate::python;
use crate::ruff_capture::Captured;

#[derive(Debug, Serialize, Deserialize)]
struct Finding {
    rule: String,
    path: String,
    start: (usize, usize),
    end: (usize, usize),
    message: String,
    fixable: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Linted {
    pub(crate) code: u8,
    found: Vec<Finding>,
    pub(crate) external: Vec<PathBuf>,
    pub(crate) checked: usize,
    pub(crate) python_files: usize,
    pub(crate) script_files: usize,
    pub(crate) scripts: bool,
    pub(crate) said: Vec<String>,
}

impl Linted {
    pub(crate) fn new(
        code: u8,
        found: &[Diagnostic],
        scan: &Scan,
        scripts: bool,
        said: Vec<String>,
    ) -> Option<Self> {
        let plain = |found: &Diagnostic| {
            (found.severity == Severity::Error && found.source.is_none()).then(|| Finding {
                rule: found.rule.clone(),
                path: found.path.clone(),
                start: (found.line, found.column),
                end: (found.end_line, found.end_column),
                message: found.message.clone(),
                fixable: found.fixable,
            })
        };
        Some(Self {
            code,
            found: found.iter().map(plain).collect::<Option<_>>()?,
            external: scan.external.clone(),
            checked: scan.checked,
            python_files: scan.python,
            script_files: scan.scripts,
            scripts,
            said,
        })
    }

    pub(crate) fn take_findings(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.found)
            .into_iter()
            .map(|found| Diagnostic {
                rule: found.rule,
                severity: Severity::Error,
                path: found.path,
                line: found.start.0,
                column: found.start.1,
                end_line: found.end.0,
                end_column: found.end.1,
                message: found.message,
                source: None,
                fixable: found.fixable,
            })
            .collect()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Formatted {
    pub(crate) said: Vec<String>,
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) overrides: Vec<String>,
    pub(crate) captured: Option<Captured>,
    pub(crate) others: Option<Others>,
    pub(crate) selected: Vec<PathBuf>,
    pub(crate) blocks: python::BlockKeys,
}
