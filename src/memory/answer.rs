use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cli::Scan;
use crate::diagnostic::rows::{Rows, Told};
use crate::diagnostic::{Diagnostic, Severity};
use crate::left_out::State;
use crate::output::Others;
use crate::python;
use crate::ruff_capture::Captured;
use crate::text::Text;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Linted {
    pub(crate) code: u8,
    found: Rows,
    pub(crate) external: Vec<PathBuf>,
    pub(crate) beside_python: usize,
    pub(crate) python_checked: usize,
    pub(crate) script_files: usize,
    pub(crate) scripts: bool,
    pub(crate) said: Vec<String>,
    pub(crate) left_out: State,
}

impl Linted {
    pub(crate) fn new(
        (code, found): (u8, &[Diagnostic]),
        scan: &Scan,
        scripts: bool,
        said: Vec<String>,
        python_checked: usize,
    ) -> Option<Self> {
        let is_plain =
            |found: &Diagnostic| found.severity == Severity::Error && found.source.is_none();
        if !found.iter().all(is_plain) {
            return None;
        }
        let told = |found: &Diagnostic| Told {
            rule: Text::clone(&found.rule),
            path: Text::clone(&found.path),
            message: Text::clone(&found.message),
            severity: found.severity,
            start: (found.line, found.column),
            end: (found.end_line, found.end_column),
            fixable: found.fixable,
            unsafe_fix: found.unsafe_fix,
        };
        Some(Self {
            code,
            found: found.iter().map(told).collect(),
            external: scan.external.clone(),
            beside_python: scan.beside_python,
            python_checked,
            script_files: scan.scripts,
            scripts,
            said,
            left_out: State::now(),
        })
    }

    pub(crate) fn size(&self) -> usize {
        self.found.size()
    }

    pub(crate) fn take_findings(&mut self) -> Vec<Diagnostic> {
        let rows = std::mem::take(&mut self.found);
        let mut found = Vec::with_capacity(rows.len());
        found.extend(rows.read().map(|told| Diagnostic {
            rule: told.rule,
            severity: told.severity,
            path: told.path,
            line: told.start.0,
            column: told.start.1,
            end_line: told.end.0,
            end_column: told.end.1,
            message: told.message,
            source: None,
            fixable: told.fixable,
            unsafe_fix: told.unsafe_fix,
        }));
        found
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
    pub(crate) passed_by: Vec<PathBuf>,
    pub(crate) blocks: python::BlockKeys,
}
