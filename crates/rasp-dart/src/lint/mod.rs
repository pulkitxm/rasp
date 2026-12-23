mod code;
mod comments;
mod ignore;
mod libraries;
mod names;
mod privacy;
mod references;
mod rules;
mod scope;
pub(crate) mod sets;
pub(crate) mod settings;
mod strings;
mod structure;
mod types;

use std::cell::{Cell, OnceCell};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::ast::{Ast, NodeId};
use crate::config::Settings;
use crate::options::{Options, Version};
use crate::project::normal;
use crate::token::TokenId;
use crate::{Result, parse};

pub use libraries::{CoreNames, Libraries};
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

#[derive(Debug)]
pub struct Linted {
    pub findings: Vec<Finding>,
    pub uncertain: BTreeSet<&'static str>,
}

struct Linter<'a> {
    ast: &'a Ast,
    path: &'a Path,
    options: &'a Options,
    settings: &'a Settings,
    libraries: &'a Libraries,
    language_version: Version,
    findings: Vec<Finding>,
    uncertain: BTreeSet<(&'static str, usize)>,
    imported: HashMap<&'static str, libraries::Answer>,
    type_steps: Cell<u32>,
    names: OnceCell<scope::Names<'a>>,
    members: scope::Members<'a>,
}

impl<'a> Linter<'a> {
    fn is_enabled(&self, rule: &str) -> bool {
        self.settings.rules.is_enabled(rule)
    }

    fn report(&mut self, rule: &'static str, start: u32, end: u32, message: impl Into<String>) {
        if !self.is_enabled(rule) {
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
    options: &Options,
    settings: &Settings,
    libraries: &Libraries,
) -> Result<Linted> {
    let path = &normal(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    crate::on_large_stack(|| {
        let ast = parse(source, options)?;
        let mut linter = Linter {
            ast: &ast,
            path,
            options,
            settings,
            libraries,
            language_version: ast
                .language_version
                .map_or(options.language_version, |found| {
                    Version::new(found.major, found.minor)
                }),
            findings: Vec::new(),
            uncertain: BTreeSet::new(),
            imported: HashMap::new(),
            type_steps: Cell::new(0),
            names: OnceCell::new(),
            members: scope::Members::default(),
        };
        linter.run()?;
        let ignored = ignore::Ignored::new(&ast);
        let mut findings = linter.findings;
        findings.retain(|finding| !ignored.contains(finding.rule, finding.line));
        findings.sort();
        findings.dedup();
        Ok(Linted {
            findings,
            uncertain: linter
                .uncertain
                .into_iter()
                .filter(|(rule, line)| !ignored.contains(rule, *line))
                .map(|(rule, _)| rule)
                .collect(),
        })
    })
}
