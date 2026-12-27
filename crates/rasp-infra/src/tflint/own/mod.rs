mod calls;
mod kinds;
mod names;
mod outline;
mod places;
mod project;
mod references;
mod unused;

use std::path::Path;

pub use outline::{Outline, is_helper};
pub use project::{Project, called_outside};
pub(super) use unused::cuts;

use super::module::{Loaded, Module};
use super::{Finding, Severity};
use crate::text::Span;

pub(super) const UNKNOWN_ARGUMENT: &str = "terraform/unknown-argument";
pub(super) const MISSING_ARGUMENT: &str = "terraform/missing-argument";
pub(super) const ARGUMENT_TYPE: &str = "terraform/argument-type";
pub(super) const UNKNOWN_REFERENCE: &str = "terraform/unknown-reference";
pub(super) const UNKNOWN_ATTRIBUTE: &str = "terraform/unknown-attribute";
pub const UNUSED_OUTPUT: &str = "terraform/unused-output";
pub const UNUSED_MODULE: &str = "terraform/unused-module";

struct Report<'r, 'm, 'a> {
    module: &'r Module<'m, 'a>,
    findings: Vec<Finding>,
    severity: Severity,
}

impl Report<'_, '_, '_> {
    fn add(&mut self, rule: &'static str, file: usize, span: Span, message: String) {
        if let Some(file) = self.module.files.get(file) {
            self.findings
                .push(file.source.finding(rule, self.severity, span, message));
        }
    }
}

pub(super) fn run<'m, 'a>(
    project: &Project,
    module: &Module<'m, 'a>,
    dir: &Path,
    loaded: &Loaded<'_, 'm, 'a>,
) -> Vec<Finding> {
    let calls = calls::local(module, dir, loaded);
    let mut report = Report {
        module,
        findings: Vec::new(),
        severity: Severity::Error,
    };
    let scope = module.open_scope();
    calls::check(&mut report, &calls, &scope);
    if module.whole {
        references::check(&mut report, &calls, &scope, (project, dir));
    }
    report.findings
}
