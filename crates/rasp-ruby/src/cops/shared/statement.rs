use std::collections::BTreeSet;

use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::kind::Kind;
use crate::meaning::fingerprint;
use crate::parse::{Parsed, parse};
use crate::rewriter::Corrector;
use crate::source::{Range, Source};

#[derive(Debug, Clone, Copy)]
pub struct Statement<'a> {
    pub node: Node<'a>,
    pub range: Range<'a>,
    is_in_method: bool,
}

#[derive(Debug)]
pub struct Surroundings {
    before: String,
    after: &'static str,
}

fn is_sequence(node: Node<'_>) -> bool {
    node.is(Kind::Begin) && node.loc_begin().is_none() && node.child_count() > 1
}

fn child_around<'a>(sequence: Node<'a>, range: Range<'_>) -> Option<Node<'a>> {
    let (mut low, mut high) = (0, sequence.child_count());
    while low < high {
        let middle = usize::midpoint(low, high);
        if sequence.node(middle)?.expr()?.end_pos() < range.end_pos() {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    sequence.node(low)
}

fn contains(node: Node<'_>, range: Range<'_>) -> bool {
    node.expr().is_some_and(|expr| {
        expr.begin_pos() <= range.begin_pos() && range.end_pos() <= expr.end_pos()
    })
}

fn with_heredocs<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    let range = node.range();
    let last = node
        .each_node()
        .filter_map(|child| child.loc(LocKey::HeredocEnd))
        .map(Range::end_pos)
        .max()
        .filter(|&end| end > range.end_pos());
    let line_end = cx.src.line_end(range.last_line());
    match last {
        Some(end) if cx.src.slice(range.end_pos(), line_end).trim().is_empty() => {
            range.with_end(end)
        }
        _ => range,
    }
}

impl<'a> Statement<'a> {
    #[must_use]
    pub fn around(cx: &Cx<'a>, range: Range<'_>) -> Option<Self> {
        let mut node = cx.root.filter(|root| contains(*root, range))?;
        let (mut found, mut is_in_method) = (None, false);
        loop {
            let child = if is_sequence(node) {
                let child = child_around(node, range).filter(|child| contains(*child, range));
                if let Some(child) = child {
                    found = Some((child, is_in_method));
                }
                child
            } else {
                node.child_nodes().find(|child| contains(*child, range))
            };
            let Some(child) = child else { break };
            match child.kind() {
                Kind::Def | Kind::Defs => is_in_method = true,
                Kind::Class | Kind::Module | Kind::Sclass => is_in_method = false,
                _ => {}
            }
            node = child;
        }
        found.map(|(node, is_in_method)| Self {
            node,
            range: with_heredocs(cx, node),
            is_in_method,
        })
    }

    #[must_use]
    pub fn surroundings(&self) -> Surroundings {
        let names: BTreeSet<_> = self
            .node
            .each_node()
            .filter(|node| node.is(Kind::Lvar))
            .filter_map(|node| node.sym(0))
            .filter(|name| *name != "it" && !name.starts_with('_'))
            .collect();
        let mut before = if self.is_in_method { "def a\n" } else { "" }.to_owned();
        for name in names {
            before.push_str(name);
            before.push_str(" = ");
        }
        before.push_str("nil\n");
        let after = if self.is_in_method {
            "\nnil\nend\n"
        } else {
            "\nnil\n"
        };
        Surroundings { before, after }
    }
}

impl Surroundings {
    #[must_use]
    pub fn source(&self, cx: &Cx<'_>, text: &str) -> Source {
        Source::new(cx.path(), format!("{}{text}{}", self.before, self.after))
    }

    #[must_use]
    pub fn start(&self) -> usize {
        self.before.chars().count()
    }

    fn sequence<'t>(parsed: &'t Parsed<'t>) -> Option<Node<'t>> {
        let root = parsed.tree.root().filter(|_| parsed.is_valid())?;
        let body = if root.is(Kind::Def) {
            root.body()?
        } else {
            root
        };
        is_sequence(body).then_some(body)
    }

    #[must_use]
    pub fn statement<'t>(&self, parsed: &'t Parsed<'t>) -> Option<Node<'t>> {
        Self::sequence(parsed)
            .filter(|body| body.child_count() == 3)
            .and_then(|body| body.node(1))
    }

    #[must_use]
    pub fn is_split(&self, parsed: &Parsed<'_>) -> bool {
        Self::sequence(parsed).is_some_and(|body| body.child_count() > 3)
    }
}

#[must_use]
pub fn check_alone<'a>(
    cx: &Cx<'a>,
    corrector: &Corrector<'a>,
    is_kept: impl FnOnce(Node<'_>, Node<'a>, &dyn Fn(usize) -> usize) -> bool,
) -> Option<bool> {
    let edits = corrector.edits();
    let begin = edits.iter().map(|edit| edit.0).min()?;
    let end = edits.iter().map(|edit| edit.1).max()?;
    let statement = Statement::around(cx, cx.src.range(begin, end))?;
    let around = statement.surroundings();
    let original = around.source(cx, statement.range.source());
    let original = parse(&original, cx.ruby);
    if fingerprint(Some(around.statement(&original)?)) != fingerprint(Some(statement.node)) {
        return None;
    }
    let corrected = around.source(cx, &corrector.process_within(statement.range));
    let corrected = parse(&corrected, cx.ruby);
    if !corrected.is_valid() {
        return Some(false);
    }
    let start = around.start();
    let moved = |at: usize| (at + start).saturating_sub(statement.range.begin_pos());
    Some(is_kept(
        around.statement(&corrected)?,
        statement.node,
        &moved,
    ))
}
