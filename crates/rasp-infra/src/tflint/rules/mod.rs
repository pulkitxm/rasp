mod declarations;
mod expressions;
mod modules;
mod naming;
mod providers;
mod structure;
mod versions;

use super::config::Config;
use super::eval::Scope;
use super::module::Module;
use super::{Finding, Severity};
use crate::text::Span;

pub(super) use versions::is_constraint;

type Check = fn(&mut Report<'_, '_, '_>);

pub(super) struct Rule {
    pub(super) name: &'static str,
    recommended: bool,
    severity: Severity,
    check: Check,
}

const fn rule(name: &'static str, recommended: bool, check: Check) -> Rule {
    Rule {
        name,
        recommended,
        severity: Severity::Warning,
        check,
    }
}

const fn notice(name: &'static str, check: Check) -> Rule {
    Rule {
        name,
        recommended: false,
        severity: Severity::Notice,
        check,
    }
}

pub(super) const RULES: &[Rule] = &[
    rule("terraform_comment_syntax", false, structure::comments),
    rule("terraform_deprecated_index", true, expressions::index),
    rule(
        "terraform_deprecated_interpolation",
        true,
        expressions::interpolation,
    ),
    rule("terraform_deprecated_lookup", true, expressions::lookup),
    notice(
        "terraform_documented_outputs",
        declarations::documented_outputs,
    ),
    notice(
        "terraform_documented_variables",
        declarations::documented_variables,
    ),
    rule(
        "terraform_empty_list_equality",
        true,
        expressions::empty_list,
    ),
    rule("terraform_json_syntax", true, structure::json),
    rule(
        "terraform_map_duplicate_keys",
        true,
        expressions::duplicate_keys,
    ),
    rule(
        "terraform_module_pinned_source",
        true,
        modules::pinned_source,
    ),
    rule(
        "terraform_module_shallow_clone",
        false,
        modules::shallow_clone,
    ),
    rule("terraform_module_version", true, modules::version),
    notice("terraform_naming_convention", naming::check),
    rule("terraform_required_providers", true, providers::required),
    rule("terraform_required_version", true, versions::required),
    rule(
        "terraform_standard_module_structure",
        false,
        structure::standard,
    ),
    rule("terraform_typed_variables", true, declarations::typed),
    rule("terraform_unused_declarations", true, declarations::unused),
    rule(
        "terraform_unused_required_providers",
        false,
        providers::unused,
    ),
    rule("terraform_workspace_remote", true, versions::workspace),
];

pub(super) struct Report<'r, 'm, 'a> {
    module: &'r Module<'m, 'a>,
    config: &'r Config,
    scope: &'r Scope<'m, 'a>,
    directory: &'r str,
    name: &'static str,
    severity: Severity,
    findings: Vec<Finding>,
}

impl Report<'_, '_, '_> {
    fn add(&mut self, file: usize, span: Span, message: impl Into<String>) {
        if let Some(file) = self.module.files.get(file) {
            self.findings.push(
                file.source
                    .finding(self.name, self.severity, span, message.into()),
            );
        }
    }

    fn missing(&mut self, file: &str, message: impl Into<String>) {
        let path = if self.directory.is_empty() {
            file.to_owned()
        } else {
            format!("{}/{file}", self.directory)
        };
        self.findings.push(Finding {
            path,
            rule: self.name,
            severity: self.severity,
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: message.into(),
        });
    }

    fn flag(&self, name: &str, default: bool) -> bool {
        self.config.flag(self.name, name, default)
    }
}

pub(super) fn run<'m, 'a>(
    module: &Module<'m, 'a>,
    config: &Config,
    scope: &Scope<'m, 'a>,
    directory: &str,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for rule in RULES {
        if !config.is_enabled(rule.name, rule.recommended) {
            continue;
        }
        let mut report = Report {
            module,
            config,
            scope,
            directory,
            name: rule.name,
            severity: rule.severity,
            findings: Vec::new(),
        };
        (rule.check)(&mut report);
        findings.append(&mut report.findings);
    }
    findings
}

pub(super) fn check(config: &Config) -> Result<(), String> {
    naming::read(config, "terraform_naming_convention").map(|_| ())
}
