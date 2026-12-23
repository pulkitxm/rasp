use std::borrow::Cow;
use std::collections::HashMap;

use crate::ast::{Child, Node};
use crate::cop::Cx;
use crate::cops::shared::statement::{Statement, Surroundings, check_alone};
use crate::kind::Kind;
use crate::parse::{Parsed, parse};
use crate::rewriter::{Corrector, Ranged};
use crate::source::{Range, RubyStr, Source};

const MAX_VERIFIED_SIZE: usize = 64 * 1024;

#[derive(Debug, PartialEq)]
pub enum Tree<'t> {
    Node(Kind, Vec<Self>),
    Str(Cow<'t, [u8]>),
    Leaf(Child<'t>),
}

pub type Normalize = for<'t> fn(Kind, Vec<Tree<'t>>) -> Tree<'t>;

pub fn is_correction_valid<'a>(
    cx: &Cx<'a>,
    fix: impl FnOnce(&mut Corrector<'a>) -> Option<()>,
) -> bool {
    let mut corrector = Corrector::new(cx.src);
    fix(&mut corrector).is_some() && is_parsable(cx, &corrector)
}

pub fn is_correction<'a>(
    cx: &Cx<'a>,
    fix: impl FnOnce(&mut Corrector<'a>),
    is_kept: impl Fn(Node<'_>, Node<'a>, &dyn Fn(usize) -> usize) -> bool,
) -> bool {
    let mut corrector = Corrector::new(cx.src);
    fix(&mut corrector);
    if corrector.error().is_some() {
        return false;
    }
    if let Some(is_correction) = check_alone(cx, &corrector, &is_kept) {
        return is_correction;
    }
    let corrected = Source::new(cx.path(), corrector.process());
    let parsed = parse(&corrected, cx.ruby);
    parsed.is_valid()
        && parsed
            .tree
            .root()
            .zip(cx.root)
            .is_some_and(|(corrected, original)| is_kept(corrected, original, &|at| at))
}

#[derive(Debug)]
pub struct Reparse<'a> {
    preprocess: fn(&str) -> String,
    normalize: Normalize,
    originals: HashMap<Option<u32>, Tree<'a>>,
    statements: HashMap<u32, Option<(Surroundings, Tree<'a>)>>,
    max_size: usize,
}

impl<'a> Reparse<'a> {
    #[must_use]
    pub fn new(preprocess: fn(&str) -> String, normalize: Normalize) -> Self {
        Self {
            preprocess,
            normalize,
            originals: HashMap::new(),
            statements: HashMap::new(),
            max_size: MAX_VERIFIED_SIZE,
        }
    }

    #[must_use]
    pub fn of_any_size(self) -> Self {
        Self {
            max_size: usize::MAX,
            ..self
        }
    }

    fn tree<'t>(&self, node: Node<'t>) -> Tree<'t> {
        let children = node
            .children()
            .map(|child| match child {
                Child::Node(node) => self.tree(node),
                Child::Str(bytes) => Tree::Str(Cow::Borrowed(bytes)),
                leaf => Tree::Leaf(leaf),
            })
            .collect();
        (self.normalize)(node.kind(), children)
    }

    fn parsed_tree<'t>(&self, parsed: &'t Parsed<'t>) -> Option<Tree<'t>> {
        parsed.tree.root().map(|root| self.tree(root))
    }

    pub fn is_equivalent(
        &mut self,
        cx: &Cx<'a>,
        range: Range<'a>,
        fix: impl FnOnce(&mut Corrector<'a>),
    ) -> bool {
        let scope = cx.root.and_then(|root| innermost_scope(root, range));
        self.is_scope_equivalent(cx, scope, fix)
    }

    pub fn verified<T: Ranged<'a> + Copy>(
        &mut self,
        cx: &Cx<'a>,
        items: &[T],
        fix: impl Fn(&mut Corrector<'a>, T) + Copy,
    ) -> Vec<T> {
        let mut groups: Vec<(Option<Node<'a>>, Vec<T>)> = Vec::new();
        let mut indexes = HashMap::new();
        for &item in items {
            let range = item.as_range();
            let scope = cx.root.and_then(|root| innermost_scope(root, range));
            let statement = Statement::around(cx, range).map(|statement| statement.node.id());
            let index = *indexes
                .entry((scope.map(Node::id), statement))
                .or_insert(groups.len());
            match groups.get_mut(index) {
                Some((_, group)) => group.push(item),
                None => groups.push((scope, vec![item])),
            }
        }
        let mut verified = Vec::new();
        for (scope, group) in groups {
            let size = scope.map_or_else(|| cx.src.len(), |scope| scope.range().size());
            if size > self.max_size {
                verified.extend(group);
            } else {
                self.verify_group(cx, scope, &group, fix, &mut verified);
            }
        }
        verified
    }

    fn verify_group<T: Ranged<'a> + Copy>(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        group: &[T],
        fix: impl Fn(&mut Corrector<'a>, T) + Copy,
        verified: &mut Vec<T>,
    ) {
        let is_equivalent = self.is_scope_equivalent(cx, scope, |corrector| {
            for &item in group {
                fix(corrector, item);
            }
        });
        if is_equivalent {
            verified.extend(group);
        } else if group.len() > 1 {
            let (first, second) = group.split_at(group.len() / 2);
            self.verify_group(cx, scope, first, fix, verified);
            self.verify_group(cx, scope, second, fix, verified);
        }
    }

    fn is_statement_equivalent(&mut self, cx: &Cx<'a>, corrector: &Corrector<'a>) -> Option<bool> {
        let edits = corrector.edits();
        let begin = edits.iter().map(|edit| edit.0).min()?;
        let end = edits.iter().map(|edit| edit.1).max()?;
        let statement = Statement::around(cx, cx.src.range(begin, end))?;
        let id = statement.node.id();
        if !self.statements.contains_key(&id) {
            let original = self.tree_alone(cx, statement);
            self.statements.insert(id, original);
        }
        let (around, original) = self.statements.get(&id)?.as_ref()?;
        let corrected = (self.preprocess)(&corrector.process_within(statement.range));
        let corrected = around.source(cx, &corrected);
        let corrected = parse(&corrected, cx.ruby);
        if !corrected.is_valid() || around.is_split(&corrected) {
            return Some(false);
        }
        Some(self.tree(around.statement(&corrected)?) == *original)
    }

    fn tree_alone(
        &self,
        cx: &Cx<'a>,
        statement: Statement<'a>,
    ) -> Option<(Surroundings, Tree<'a>)> {
        let text = statement.range.source();
        if text.contains("__LINE__") || (self.preprocess)(text) != text {
            return None;
        }
        let around = statement.surroundings();
        let alone = around.source(cx, text);
        let alone = parse(&alone, cx.ruby);
        let tree = self.tree(statement.node);
        let is_same = self.tree(around.statement(&alone)?) == tree;
        is_same.then_some((around, tree))
    }

    fn is_scope_equivalent(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        fix: impl FnOnce(&mut Corrector<'a>),
    ) -> bool {
        let Some(root) = cx.root else {
            return false;
        };
        let mut corrector = Corrector::new(cx.src);
        fix(&mut corrector);
        if corrector.error().is_some() {
            return false;
        }
        if let Some(is_equivalent) = self.is_statement_equivalent(cx, &corrector) {
            return is_equivalent;
        }
        let corrected = corrector.process();
        let (original, corrected) = match scope {
            Some(scope) => (
                scope.source(),
                corrected_fragment(cx.src, scope.range(), &corrected),
            ),
            None => (cx.src.raw.as_str(), corrected),
        };
        let corrected = Source::new(cx.path(), (self.preprocess)(&corrected));
        let corrected = parse(&corrected, cx.ruby);
        if !corrected.is_valid() {
            return false;
        }
        let Some(corrected) = self.parsed_tree(&corrected) else {
            return false;
        };
        let preprocessed = (self.preprocess)(original);
        if preprocessed != original || original.contains("__LINE__") {
            let source = Source::new(cx.path(), preprocessed);
            let parsed = parse(&source, cx.ruby);
            return self.parsed_tree(&parsed) == Some(corrected);
        }
        let id = scope.map(Node::id);
        if !self.originals.contains_key(&id) {
            let tree = self.tree(scope.unwrap_or(root));
            self.originals.insert(id, tree);
        }
        self.originals.get(&id) == Some(&corrected)
    }
}

#[must_use]
pub fn is_correction_parsable<'a>(cx: &Cx<'a>, fix: impl FnOnce(&mut Corrector<'a>)) -> bool {
    let mut corrector = Corrector::new(cx.src);
    fix(&mut corrector);
    is_parsable(cx, &corrector)
}

#[must_use]
pub fn is_merge_parsable<'a>(
    cx: &Cx<'a>,
    outer: Node<'a>,
    body: Option<Node<'a>>,
    fix: impl Fn(&mut Corrector<'a>),
) -> bool {
    let mut alone = Corrector::new(cx.src);
    fix(&mut alone);
    if let Some(body) = body {
        alone.replace(body, "nil");
    }
    if alone.error().is_none() {
        let merged = alone.process_within(outer.range());
        if parse(&Source::new(cx.path(), merged), cx.ruby).is_valid() {
            return true;
        }
    }
    is_correction_parsable(cx, fix)
}

fn is_parsable<'a>(cx: &Cx<'a>, corrector: &Corrector<'a>) -> bool {
    if corrector.error().is_some() {
        return false;
    }
    if check_alone(cx, corrector, |_, _, _| true) == Some(true) {
        return true;
    }
    let edits = corrector.edits();
    let span = edits
        .iter()
        .map(|(begin, end, _)| (*begin, *end))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
    let Some((begin, end)) = span else {
        return cx.root.is_some();
    };
    let scope = cx
        .root
        .and_then(|root| innermost_scope(root, cx.src.range(begin, end)))
        .map(|scope| scope.range())
        .filter(|range| {
            let is_inside = range.begin_pos() < begin && end < range.end_pos();
            let last = range.source().rsplit('\n').next().unwrap_or_default();
            is_inside && last.trim() == "end" && range.source().contains('\n')
        });
    let corrected = match scope {
        Some(range) => corrector.process_within(range),
        None => corrector.process(),
    };
    parse(&Source::new(cx.path(), corrected), cx.ruby).is_valid()
}

fn corrected_fragment(src: &Source, scope: Range<'_>, corrected: &str) -> String {
    let end = (scope.end_pos() + corrected.char_len()).saturating_sub(src.raw.char_len());
    corrected
        .chars()
        .take(end)
        .skip(scope.begin_pos())
        .collect()
}

fn encloses(outer: Range<'_>, inner: Range<'_>) -> bool {
    let (begin, end) = (
        inner.begin_pos().cmp(&outer.begin_pos()) as i32,
        outer.end_pos().cmp(&inner.end_pos()) as i32,
    );
    begin + end >= if inner.is_empty() { 2 } else { 1 }
}

fn innermost_scope<'a>(root: Node<'a>, range: Range<'a>) -> Option<Node<'a>> {
    std::iter::successors(Some(root), |node| {
        node.child_nodes()
            .find(|child| child.expr().is_some_and(|expr| encloses(expr, range)))
    })
    .filter(|node| {
        node.is_any(&[
            Kind::Def,
            Kind::Defs,
            Kind::Class,
            Kind::Module,
            Kind::Sclass,
        ])
    })
    .last()
}
