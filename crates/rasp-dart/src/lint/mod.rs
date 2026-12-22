mod code;
mod comments;
mod ignore;
mod names;
mod privacy;
mod references;
mod rules;
mod scope;
pub(crate) mod settings;
mod strings;
mod structure;

use std::collections::BTreeSet;
use std::path::Path;

use crate::ast::{Ast, NodeId};
use crate::config::Settings;
use crate::options::{Options, Version};
use crate::token::TokenId;
use crate::{Result, parse};

pub use rules::RULES;
pub use settings::{Rules, Severity};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    pub end_line: usize,
    pub end_column: usize,
    pub message: String,
}

struct Linter<'a> {
    ast: &'a Ast,
    path: &'a Path,
    options: &'a Options,
    language_version: Version,
    enabled: &'a BTreeSet<String>,
    findings: Vec<Finding>,
}

impl<'a> Linter<'a> {
    fn report(&mut self, rule: &'static str, start: u32, end: u32, message: impl Into<String>) {
        if !self.enabled.contains(rule) {
            return;
        }
        self.findings.push(Finding {
            line: self.ast.line(start),
            column: self.ast.column(start),
            rule,
            end_line: self.ast.line(end),
            end_column: self.ast.column(end),
            message: message.into(),
        });
    }

    fn report_token(&mut self, rule: &'static str, token: TokenId, message: impl Into<String>) {
        let token = *self.ast.token(token);
        self.report(rule, token.offset, token.end, message);
    }

    fn report_node(&mut self, rule: &'static str, node: NodeId, message: impl Into<String>) {
        self.report(
            rule,
            self.ast.offset(node),
            self.ast.end_offset(node),
            message,
        );
    }
}

pub fn lint(
    source: &str,
    path: &Path,
    settings: &Settings,
    enabled: &BTreeSet<String>,
) -> Result<Vec<Finding>> {
    crate::on_large_stack(|| {
        let ast = parse(source, &settings.options)?;
        let mut linter = Linter {
            ast: &ast,
            path,
            options: &settings.options,
            language_version: ast
                .language_version
                .map_or(settings.options.language_version, |found| {
                    Version::new(found.major, found.minor)
                }),
            enabled,
            findings: Vec::new(),
        };
        linter.run();
        let ignored = ignore::Ignored::new(&ast);
        let mut findings = linter.findings;
        findings.retain(|finding| !ignored.contains(finding.rule, finding.line));
        findings.sort();
        findings.dedup();
        Ok(findings)
    })
}
