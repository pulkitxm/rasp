mod annotated_types;
mod annotations;
mod api_docs;
mod bindings;
mod bool_parameters;
mod code;
mod commas;
mod comments;
mod constructors;
mod creations;
mod declarations;
mod deprecations;
mod fix;
mod fixes;
mod hierarchy;
mod ignore;
mod imports;
mod index;
mod inheritance;
mod initializers;
mod layout;
mod libraries;
mod locals;
mod members;
mod methods;
mod names;
mod null_types;
mod overrides;
mod parentheses;
mod privacy;
mod quotes;
mod references;
mod regexps;
mod rename;
mod rules;
mod scope;
pub(crate) mod sets;
pub(crate) mod settings;
mod strings;
mod structure;
mod style;
mod text;
mod types;
mod uris;
mod values;

pub(crate) use ignore::on_line;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::ast::{Ast, Node, NodeId};
use crate::config::Settings;
use crate::options::{Options, Version};
use crate::project::{normal, plain};
use crate::token::TokenId;
use crate::{Result, parse};

pub use fix::fix;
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
    start: u32,
    end: u32,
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
    imported: RefCell<HashMap<(&'static str, Option<&'a str>), libraries::Answer>>,
    prefixes: OnceCell<libraries::Prefixes>,
    own_prefixes: OnceCell<libraries::Prefixes>,
    type_steps: Cell<u32>,
    names: OnceCell<scope::Names<'a>>,
    bindings: OnceCell<bindings::Bindings>,
    index: OnceCell<index::Index<'a>>,
    inheritance: inheritance::Inheritance<'a>,
    hierarchy: OnceCell<hierarchy::Hierarchy>,
    aliases: RefCell<HashMap<NodeId, (NodeId, bool)>>,
    promoted: RefCell<HashMap<TokenId, bool>>,
    constructors: RefCell<HashMap<NodeId, (usize, bool)>>,
    changed_patterns: RefCell<HashMap<NodeId, bool>>,
    promotions: OnceCell<HashMap<(NodeId, &'a str), u32>>,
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
            start,
            end,
        });
    }

    fn report_token(&mut self, rule: &'static str, token: TokenId, message: impl Into<String>) {
        let token = *self.ast.token(token);
        self.report(rule, token.offset, token.end, message);
    }

    fn start(&self, node: NodeId) -> u32 {
        let start = self.ast.offset(node);
        let is_parameter = matches!(
            self.ast.node(node),
            Node::RegularFormalParameter(_)
                | Node::FieldFormalParameter(_)
                | Node::SuperFormalParameter(_)
        );
        if !is_parameter {
            return start;
        }
        comments::find(self.ast, self.ast.begin(node))
            .and_then(|doc| doc.comments.first().map(|comment| comment.offset))
            .unwrap_or(start)
    }

    fn report_node(&mut self, rule: &'static str, node: NodeId, message: impl Into<String>) {
        let start = self.start(node);
        self.report(rule, start, self.ast.end_offset(node), message);
    }
}

fn check<T: Send>(
    source: &str,
    path: &Path,
    options: &Options,
    settings: &Settings,
    libraries: &Libraries,
    finish: impl FnOnce(&Linter<'_>, Linted) -> T + Send,
) -> Result<T> {
    let path = &std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let path = &normal(plain(path));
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
            imported: RefCell::new(HashMap::new()),
            prefixes: OnceCell::new(),
            own_prefixes: OnceCell::new(),
            type_steps: Cell::new(0),
            names: OnceCell::new(),
            bindings: OnceCell::new(),
            index: OnceCell::new(),
            inheritance: inheritance::Inheritance::default(),
            hierarchy: OnceCell::new(),
            aliases: RefCell::new(HashMap::new()),
            promoted: RefCell::new(HashMap::new()),
            constructors: RefCell::new(HashMap::new()),
            changed_patterns: RefCell::new(HashMap::new()),
            promotions: OnceCell::new(),
        };
        linter.run()?;
        linter.check_time()?;
        let ignored = ignore::Ignored::new(&ast);
        let mut findings = std::mem::take(&mut linter.findings);
        findings.retain(|finding| !ignored.contains(finding.rule, finding.line));
        findings.sort();
        findings.dedup();
        let uncertain = linter
            .uncertain
            .iter()
            .filter(|(rule, line)| !ignored.contains(rule, *line))
            .map(|(rule, _)| *rule)
            .collect();
        let linted = Linted {
            findings,
            uncertain,
        };
        Ok(finish(&linter, linted))
    })
}

pub fn lint(
    source: &str,
    path: &Path,
    options: &Options,
    settings: &Settings,
    libraries: &Libraries,
) -> Result<Linted> {
    check(source, path, options, settings, libraries, |_, linted| {
        linted
    })
}
