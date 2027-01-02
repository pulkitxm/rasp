use std::borrow::Cow;

use indexmap::IndexMap;
use rustc_hash::FxHashMap;

use crate::ast::{Child, Node};
use crate::cop::Cx;
use crate::cops::shared::nested_statements::NestedStatements;
use crate::cops::shared::statement::{Corrected, Surroundings, changed_statement, check_alone};
use crate::encoding;
use crate::kind::Kind;
use crate::outline::Statement;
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
    let corrected = cx.src.read_alike(corrector.process());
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
    originals: FxHashMap<Option<u32>, Tree<'a>>,
    readable: FxHashMap<u32, bool>,
    statements: FxHashMap<u32, Option<(Surroundings<'a>, Tree<'a>)>>,
    has_line_numbers: FxHashMap<Option<u32>, bool>,
    max_size: usize,
}

impl<'a> Reparse<'a> {
    #[must_use]
    pub fn new(preprocess: fn(&str) -> String, normalize: Normalize) -> Self {
        Self {
            preprocess,
            normalize,
            originals: FxHashMap::default(),
            readable: FxHashMap::default(),
            statements: FxHashMap::default(),
            has_line_numbers: FxHashMap::default(),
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
        let scope = cx.outline().scope_around(range);
        let mut corrector = Corrector::new(cx.src);
        fix(&mut corrector);
        if cx.outline().is_exposed(scope, range) {
            return self.is_scope_equivalent(cx, scope, &corrector)
                && self.is_equivalent_in(cx, None, &corrector);
        }
        self.is_equivalent_in(cx, scope, &corrector)
    }

    fn is_equivalent_in(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        corrector: &Corrector<'a>,
    ) -> bool {
        self.is_statement_equivalent(cx, scope, corrector)
            .unwrap_or_else(|| self.is_scope_equivalent(cx, scope, corrector))
    }

    pub fn verified<T: Ranged<'a> + Copy>(
        &mut self,
        cx: &Cx<'a>,
        items: &[T],
        fix: impl Fn(&mut Corrector<'a>, T) + Copy,
    ) -> Vec<T> {
        let ranges: Vec<_> = items.iter().map(Ranged::as_range).collect();
        let scopes: Vec<_> = ranges
            .iter()
            .map(|range| cx.outline().scope_around(*range))
            .collect();
        let fix = |corrector: &mut Corrector<'a>, index: usize| fix(corrector, items[index]);
        let mut is_verified = vec![false; items.len()];
        let mut exposed_in_scope = Vec::new();
        let by_scope: Vec<_> =
            grouped(0..items.len(), |index| scopes[index].map(Node::id)).collect();
        for group in &by_scope {
            let scope = scopes[group[0]];
            let size = scope.map_or_else(|| cx.src.raw.char_len(), |scope| scope.range().size());
            if size > self.max_size {
                group.iter().for_each(|&index| is_verified[index] = true);
                continue;
            }
            let (exposed, inside): (Vec<_>, Vec<_>) = group
                .iter()
                .partition(|&&index| cx.outline().is_exposed(scope, ranges[index]));
            self.verify_group(cx, scope, &exposed, fix, &mut exposed_in_scope);
            for index in self.verified_in(cx, scope, (inside, &ranges), fix) {
                is_verified[index] = true;
            }
        }
        for index in self.verified_in(cx, None, (exposed_in_scope, &ranges), fix) {
            is_verified[index] = true;
        }
        let in_order = by_scope.into_iter().flatten();
        in_order
            .filter(|&index| is_verified[index])
            .map(|index| items[index])
            .collect()
    }

    fn verified_in(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        (group, ranges): (Vec<usize>, &[Range<'a>]),
        fix: impl Fn(&mut Corrector<'a>, usize) + Copy,
    ) -> Vec<usize> {
        if group.is_empty() || self.is_scope_equivalent(cx, scope, &corrected(cx, &group, fix)) {
            return group;
        }
        let mut verified = Vec::new();
        let mut undecided = Vec::new();
        let mut inside = Vec::with_capacity(group.len());
        for index in group {
            match cx
                .outline()
                .statement_around(ranges[index].begin_pos(), ranges[index].end_pos())
            {
                Some(statement) => inside.push((index, statement)),
                None => undecided.push(index),
            }
        }
        let nested = NestedStatements::new(inside);
        for places in nested.outermost() {
            let found = (&mut verified, &mut undecided);
            self.verify_nested(cx, scope, (&nested, &places), fix, found);
        }
        undecided.sort_unstable();
        if undecided.len() < 2 || self.is_readable(cx, scope) {
            self.verify_group(cx, scope, &undecided, fix, &mut verified);
        }
        verified
    }

    fn verify_nested(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        (nested, places): (&NestedStatements, &[usize]),
        fix: impl Fn(&mut Corrector<'a>, usize) + Copy,
        (verified, undecided): (&mut Vec<usize>, &mut Vec<usize>),
    ) {
        let items = nested.items(places);
        let parts = nested.split(places);
        if parts.is_empty() {
            self.verify_alone(cx, scope, &items, fix, (verified, undecided));
        } else if self.is_statement_equivalent(cx, scope, &corrected(cx, &items, fix)) == Some(true)
        {
            verified.extend(items);
        } else {
            for places in parts {
                let found = (&mut *verified, &mut *undecided);
                self.verify_nested(cx, scope, (nested, &places), fix, found);
            }
        }
    }

    fn verify_alone(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        group: &[usize],
        fix: impl Fn(&mut Corrector<'a>, usize) + Copy,
        (verified, undecided): (&mut Vec<usize>, &mut Vec<usize>),
    ) {
        let corrector = corrected(cx, group, fix);
        match self.is_statement_equivalent(cx, scope, &corrector) {
            None => undecided.extend(group),
            Some(true) => verified.extend(group),
            Some(false) if group.len() > 1 => {
                let (first, second) = group.split_at(group.len() / 2);
                self.verify_alone(cx, scope, first, fix, (verified, undecided));
                self.verify_alone(cx, scope, second, fix, (verified, undecided));
            }
            Some(false) => {}
        }
    }

    fn verify_group(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        group: &[usize],
        fix: impl Fn(&mut Corrector<'a>, usize) + Copy,
        verified: &mut Vec<usize>,
    ) {
        if group.is_empty() {
            return;
        }
        if self.is_scope_equivalent(cx, scope, &corrected(cx, group, fix)) {
            verified.extend(group);
        } else if group.len() > 1 {
            let (first, second) = group.split_at(group.len() / 2);
            self.verify_group(cx, scope, first, fix, verified);
            self.verify_group(cx, scope, second, fix, verified);
        }
    }

    fn is_readable(&mut self, cx: &Cx<'a>, scope: Option<Node<'a>>) -> bool {
        let Some(id) = scope.map(Node::id) else {
            return true;
        };
        if let Some(&is_readable) = self.readable.get(&id) {
            return is_readable;
        }
        let is_readable = self.is_scope_equivalent(cx, scope, &Corrector::new(cx.src));
        self.readable.insert(id, is_readable);
        is_readable
    }

    fn is_statement_equivalent(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        corrector: &Corrector<'a>,
    ) -> Option<bool> {
        if corrector.error().is_some() {
            return Some(false);
        }
        if cx.src.raw.len() != cx.src.text.len()
            && scope.is_some_and(|scope| scope.loc_end().is_none())
        {
            return None;
        }
        let statement = changed_statement(cx, corrector)?;
        let id = statement.node.id();
        if !self.statements.contains_key(&id) {
            let original = self.tree_alone(cx, statement);
            self.statements.insert(id, original);
        }
        if self.statements.get(&id)?.is_none() {
            return None;
        }
        if !self.is_readable(cx, scope) {
            return Some(false);
        }
        let has_line_numbers = *self
            .has_line_numbers
            .entry(scope.map(Node::id))
            .or_insert_with(|| {
                let text = scope.map_or(cx.src.raw.as_str(), Node::source);
                text.contains("__LINE__")
            });
        let (around, original) = self.statements.get(&id)?.as_ref()?;
        let corrected = (self.preprocess)(&corrector.process_within(statement.range));
        let is_moving_lines = || {
            let lines = |text: &str| text.matches('\n').count();
            lines(&corrected) != lines(statement.range.source())
        };
        if !around.covers(cx, &corrected) || (has_line_numbers && is_moving_lines()) {
            return None;
        }
        let source = around.source(cx, &corrected);
        let parsed = parse(&source, cx.ruby);
        match around.corrected(&corrected, &parsed) {
            Corrected::Statements(statements) => Some(self.sequence(&statements) == *original),
            Corrected::Invalid => Some(false),
            Corrected::Unknown => None,
        }
    }

    fn sequence<'t>(&self, statements: &[Node<'t>]) -> Tree<'t> {
        let edge = || std::iter::once(Tree::Node(Kind::Nil, Vec::new()));
        let trees = statements.iter().map(|statement| self.tree(*statement));
        (self.normalize)(Kind::Begin, edge().chain(trees).chain(edge()).collect())
    }

    fn tree_alone(
        &self,
        cx: &Cx<'a>,
        statement: Statement<'a>,
    ) -> Option<(Surroundings<'a>, Tree<'a>)> {
        let text = statement.range.source();
        if text.contains("__LINE__") || (self.preprocess)(text) != text {
            return None;
        }
        let around = Surroundings::new(cx, statement)?;
        let alone = around.source(cx, text);
        let alone = parse(&alone, cx.ruby);
        let [alone] = around.statements(&alone)?[..] else {
            return None;
        };
        let is_same = self.tree(alone) == self.tree(statement.node);
        is_same.then(|| (around, self.sequence(&[statement.node])))
    }

    fn is_scope_equivalent(
        &mut self,
        cx: &Cx<'a>,
        scope: Option<Node<'a>>,
        corrector: &Corrector<'a>,
    ) -> bool {
        let Some(root) = cx.root else {
            return false;
        };
        if corrector.error().is_some() {
            return false;
        }
        let (original, corrected) = match scope {
            Some(scope) => (
                scope.source(),
                corrected_fragment(cx.src, scope.range(), corrector),
            ),
            None => (cx.src.raw.as_str(), corrector.process()),
        };
        let corrected = cx.src.read_alike((self.preprocess)(&corrected));
        let corrected = parse(&corrected, cx.ruby);
        if !corrected.is_valid() {
            return false;
        }
        let Some(corrected) = self.parsed_tree(&corrected) else {
            return false;
        };
        let preprocessed = (self.preprocess)(original);
        if preprocessed != original || original.contains("__LINE__") {
            let source = cx.src.read_alike(preprocessed);
            let parsed = parse(&source, cx.ruby);
            return self.parsed_tree(&parsed) == Some(corrected);
        }
        if scope.is_some_and(|scope| has_bytes_of_its_own(cx, scope)) {
            return false;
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
        if parse(&cx.src.read_alike(merged), cx.ruby).is_valid() {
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
        .outline()
        .scope_around(cx.src.range(begin, end))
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
    parse(&cx.src.read_alike(corrected), cx.ruby).is_valid()
}

fn has_bytes_of_its_own(cx: &Cx<'_>, scope: Node<'_>) -> bool {
    let is_raw = |node: Node<'_>| {
        let has_bytes = |child| matches!(child, Child::Str(bytes) if !bytes.is_ascii());
        node.children().any(has_bytes) && (cx.ruby >= 33 || !node.source().contains("\\u"))
    };
    encoding::is_binary(cx.src.text.as_bytes()) && scope.each_node().any(is_raw)
}

fn corrected_fragment(src: &Source, scope: Range<'_>, corrector: &Corrector<'_>) -> String {
    let is_inside = |(begin, end, _): &(usize, usize, String)| {
        scope.begin_pos() <= *begin && *end <= scope.end_pos()
    };
    if src.raw.len() == src.text.len() && corrector.edits().iter().all(is_inside) {
        return corrector.process_within(scope);
    }
    let corrected = corrector.process();
    let end = (scope.end_pos() + corrected.char_len()).saturating_sub(src.raw.char_len());
    corrected
        .chars()
        .take(end)
        .skip(scope.begin_pos())
        .collect()
}

fn corrected<'a>(
    cx: &Cx<'a>,
    group: &[usize],
    fix: impl Fn(&mut Corrector<'a>, usize),
) -> Corrector<'a> {
    let mut corrector = Corrector::new(cx.src);
    for &index in group {
        fix(&mut corrector, index);
    }
    corrector
}

fn grouped(
    items: impl IntoIterator<Item = usize>,
    key: impl Fn(usize) -> Option<u32>,
) -> impl Iterator<Item = Vec<usize>> {
    let mut groups: IndexMap<Option<u32>, Vec<usize>> = IndexMap::new();
    for item in items {
        groups.entry(key(item)).or_default().push(item);
    }
    groups.into_values()
}
