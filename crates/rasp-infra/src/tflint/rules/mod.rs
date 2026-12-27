mod declarations;
mod expressions;
mod modules;
mod naming;
mod providers;
mod structure;
mod versions;

use super::config::{Config, Level};
use super::eval::Scope;
use super::module::Module;
use super::value::Type;
use super::{Finding, Severity};
use crate::limit;
use crate::text::Span;

pub(super) use providers::check_sources;
pub(super) use versions::{allows, is_constraint};

type Check = fn(&mut Report<'_, '_, '_>);

pub(super) struct Rule {
    pub(super) name: &'static str,
    level: Level,
    severity: Severity,
    check: Check,
}

const fn rule(name: &'static str, level: Level, check: Check) -> Rule {
    Rule {
        name,
        level,
        severity: Severity::Warning,
        check,
    }
}

const fn notice(name: &'static str, check: Check) -> Rule {
    Rule {
        name,
        level: Level::All,
        severity: Severity::Notice,
        check,
    }
}

pub(super) const RULES: &[Rule] = &[
    rule("terraform_comment_syntax", Level::All, structure::comments),
    rule(
        "terraform_deprecated_index",
        Level::Recommended,
        expressions::index,
    ),
    rule(
        "terraform_deprecated_interpolation",
        Level::Recommended,
        expressions::interpolation,
    ),
    rule(
        "terraform_deprecated_lookup",
        Level::Recommended,
        expressions::lookup,
    ),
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
        Level::Recommended,
        expressions::empty_list,
    ),
    rule("terraform_json_syntax", Level::Recommended, structure::json),
    rule(
        "terraform_map_duplicate_keys",
        Level::Recommended,
        expressions::duplicate_keys,
    ),
    rule(
        "terraform_module_pinned_source",
        Level::Recommended,
        modules::pinned_source,
    ),
    rule(
        "terraform_module_shallow_clone",
        Level::Explicit,
        modules::shallow_clone,
    ),
    rule(
        "terraform_module_version",
        Level::Recommended,
        modules::version,
    ),
    notice("terraform_naming_convention", naming::check),
    rule(
        "terraform_required_providers",
        Level::Recommended,
        providers::required,
    ),
    rule(
        "terraform_required_version",
        Level::Recommended,
        versions::required,
    ),
    rule(
        "terraform_standard_module_structure",
        Level::All,
        structure::standard,
    ),
    rule(
        "terraform_typed_variables",
        Level::Recommended,
        declarations::typed,
    ),
    rule(
        "terraform_unused_declarations",
        Level::Recommended,
        declarations::unused,
    ),
    rule(
        "terraform_unused_required_providers",
        Level::All,
        providers::unused,
    ),
    rule(
        "terraform_workspace_remote",
        Level::Recommended,
        versions::workspace,
    ),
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
        if let Some(file) = self.module.files.get(file)
            && !limit::step()
        {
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
            cut: None,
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
        if limit::look() || !config.is_enabled(rule.name, rule.level) {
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

const NAMING: &str = "terraform_naming_convention";

pub(super) fn check(config: &Config) -> Result<(), String> {
    let list = Type::List(Box::new(Type::Text));
    config.check("terraform_module_version", &[("exact", Type::Bool)])?;
    config.check(
        "terraform_module_pinned_source",
        &[("style", Type::Text), ("default_branches", list)],
    )?;
    config.check(
        "terraform_required_providers",
        &[("source", Type::Bool), ("version", Type::Bool)],
    )?;
    if config.is_active(NAMING) {
        _ = naming::read(config, NAMING)?;
    }
    Ok(())
}
