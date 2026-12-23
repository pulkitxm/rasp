use std::cmp::Reverse;
use std::collections::HashMap;

use crate::ast::{LocKey, Node};
use crate::kind::Kind;
use crate::source::Range;
use crate::variables::capture_names;

const SCOPES: &[Kind] = &[
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
];

const BLOCKS: &[Kind] = &[Kind::Block, Kind::Numblock, Kind::Itblock];

const DECLARATIONS: &[Kind] = &[
    Kind::Lvasgn,
    Kind::MatchVar,
    Kind::Arg,
    Kind::Optarg,
    Kind::Restarg,
    Kind::Kwarg,
    Kind::Kwoptarg,
    Kind::Kwrestarg,
    Kind::Blockarg,
    Kind::Shadowarg,
];

#[derive(Debug, Clone, Copy)]
pub(crate) struct Statement<'a> {
    pub(crate) node: Node<'a>,
    pub(crate) range: Range<'a>,
    pub(crate) is_in_method: bool,
    order: usize,
}

#[derive(Debug)]
struct Span<T> {
    item: T,
    begin: usize,
    end: usize,
    outer: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Spans<T> {
    all: Vec<Span<T>>,
    by_begin: Vec<usize>,
}

impl<T: Copy> Spans<T> {
    pub(crate) const fn new() -> Self {
        Self {
            all: Vec::new(),
            by_begin: Vec::new(),
        }
    }

    pub(crate) fn add(
        &mut self,
        item: T,
        (begin, end): (usize, usize),
        outer: Option<usize>,
    ) -> usize {
        self.all.push(Span {
            item,
            begin,
            end,
            outer,
        });
        self.all.len() - 1
    }

    pub(crate) fn sort(&mut self) {
        self.by_begin = (0..self.all.len()).collect();
        self.by_begin.sort_by_key(|&index| self.all[index].begin);
    }

    pub(crate) fn sort_by_containment(&mut self) {
        self.by_begin = (0..self.all.len()).collect();
        let span = |&index: &usize| (self.all[index].begin, Reverse(self.all[index].end));
        self.by_begin.sort_by_key(span);
        let mut around: Vec<usize> = Vec::new();
        for &index in &self.by_begin {
            let end = self.all[index].end;
            while around
                .pop_if(|&mut outer| self.all[outer].end < end)
                .is_some()
            {}
            self.all[index].outer = around.last().copied();
            around.push(index);
        }
    }

    pub(crate) fn innermost(
        &self,
        begin: usize,
        is_around: impl Fn(usize, usize) -> bool,
    ) -> Option<T> {
        let after = self
            .by_begin
            .partition_point(|&index| self.all[index].begin <= begin);
        let mut next = after.checked_sub(1).map(|last| self.by_begin[last]);
        while let Some(index) = next {
            let place = &self.all[index];
            if is_around(place.begin, place.end) {
                return Some(place.item);
            }
            next = place.outer;
        }
        None
    }
}

#[derive(Debug)]
pub(crate) struct Outline<'a> {
    statements: Spans<Statement<'a>>,
    scopes: Spans<Node<'a>>,
    root_scope: Option<Node<'a>>,
    locals: HashMap<(Option<u32>, &'a str), usize>,
    order: usize,
}

#[derive(Clone, Copy, Default)]
struct At {
    statement: Option<usize>,
    scope: Option<usize>,
    variables: Option<u32>,
    is_in_method: bool,
    is_reachable: bool,
}

fn is_sequence(node: Node<'_>) -> bool {
    node.is(Kind::Begin) && node.loc_begin().is_none() && node.child_count() > 1
}

fn encloses(outer: (usize, usize), inner: (usize, usize)) -> bool {
    let (begin, end) = (inner.0.cmp(&outer.0) as i32, outer.1.cmp(&inner.1) as i32);
    begin + end >= if inner.0 == inner.1 { 2 } else { 1 }
}

fn header_size(node: Node<'_>) -> usize {
    match node.kind() {
        Kind::Block | Kind::Numblock | Kind::Itblock | Kind::Defs | Kind::Module | Kind::Sclass => {
            1
        }
        Kind::Class => 2,
        _ => 0,
    }
}

fn in_source_order(node: Node<'_>) -> Vec<(usize, Node<'_>)> {
    let children = node.children().enumerate();
    let mut children: Vec<_> = children
        .filter_map(|(index, child)| Some((index, child.node()?)))
        .collect();
    let begin = |(_, child): &(usize, Node<'_>)| child.expr().map(Range::begin_pos);
    if !children.is_sorted_by_key(begin) {
        children.sort_by_key(begin);
    }
    children
}

fn opens_variable_scope(node: Node<'_>) -> bool {
    node.is_any(BLOCKS) || node.is_any(SCOPES)
}

fn own_heredoc_end(node: Node<'_>) -> usize {
    node.loc(LocKey::HeredocEnd).map_or(0, Range::end_pos)
}

impl<'a> Outline<'a> {
    pub(crate) fn new(root: Option<Node<'a>>) -> Self {
        let mut outline = Self {
            statements: Spans::new(),
            scopes: Spans::new(),
            root_scope: root.filter(|root| root.is_any(SCOPES)),
            locals: HashMap::new(),
            order: 0,
        };
        if let Some(root) = root {
            let at = At {
                is_reachable: true,
                ..At::default()
            };
            _ = outline.visit(root, at);
        }
        outline.statements.sort();
        outline.scopes.sort();
        outline
    }

    fn declare(&mut self, scope: Option<u32>, name: &'a str) {
        self.order += 1;
        self.locals.entry((scope, name)).or_insert(self.order);
    }

    fn visit(&mut self, node: Node<'a>, mut at: At) -> usize {
        if let Some(name) = node.sym(0).filter(|_| node.is_any(DECLARATIONS)) {
            self.declare(at.variables, name);
        }
        let span = node.expr().map(|expr| (expr.begin_pos(), expr.end_pos()));
        if let Some(span) = span.filter(|_| at.is_reachable && node.is_any(SCOPES)) {
            at.scope = Some(self.scopes.add(node, span, at.scope));
        }
        match node.kind() {
            Kind::Def | Kind::Defs => at.is_in_method = true,
            Kind::Class | Kind::Module | Kind::Sclass => at.is_in_method = false,
            _ => {}
        }
        let (is_sequence, header) = (is_sequence(node), header_size(node));
        let has_own_variables = opens_variable_scope(node);
        let mut heredoc_end = own_heredoc_end(node);
        for (index, child) in in_source_order(node) {
            let mut inside = at;
            if has_own_variables && index >= header {
                inside.variables = Some(node.id());
            }
            let own = child.expr().map(|expr| (expr.begin_pos(), expr.end_pos()));
            inside.is_reachable &= span
                .zip(own)
                .is_some_and(|(span, own)| span.0 <= own.0 && own.1 <= span.1);
            let statement = child.expr().filter(|_| is_sequence).map(|range| {
                self.order += 1;
                let statement = Statement {
                    order: self.order,
                    node: child,
                    range,
                    is_in_method: at.is_in_method,
                };
                let span = (range.begin_pos(), range.end_pos());
                self.statements.add(statement, span, at.statement)
            });
            inside.statement = statement.or(at.statement);
            let end = self.visit(child, inside);
            if let Some(statement) = statement {
                self.extend(statement, end);
            }
            heredoc_end = heredoc_end.max(end);
        }
        if node.is(Kind::MatchWithLvasgn) {
            for name in node.node(0).map(capture_names).unwrap_or_default() {
                self.declare(at.variables, name);
            }
        }
        heredoc_end
    }

    fn extend(&mut self, statement: usize, heredoc_end: usize) {
        let place = &mut self.statements.all[statement];
        let range = place.item.range;
        let line_end = range.src.line_end(range.last_line());
        let rest = range.src.slice(range.end_pos(), line_end).trim_start();
        if heredoc_end > range.end_pos() && (rest.is_empty() || rest.starts_with('#')) {
            place.item.range = range.with_end(heredoc_end);
            place.end = heredoc_end;
        }
    }

    pub(crate) fn statement_around(&self, begin: usize, end: usize) -> Option<Statement<'a>> {
        self.statements
            .innermost(begin, |first, last| first <= begin && end <= last)
    }

    pub(crate) fn scope_around(&self, range: Range<'_>) -> Option<Node<'a>> {
        let inner = (range.begin_pos(), range.end_pos());
        self.scopes
            .innermost(inner.0, |begin, end| encloses((begin, end), inner))
            .or(self.root_scope)
    }

    pub(crate) fn is_visible(&self, name: &str, statement: Statement<'a>) -> bool {
        let is_declared = |scope: Option<u32>| {
            self.locals
                .get(&(scope, name))
                .is_some_and(|first| *first < statement.order)
        };
        let mut inside = statement.node;
        while let Some(outer) = inside.parent() {
            let index = inside.sibling_index().unwrap_or_default();
            if opens_variable_scope(outer) && index >= header_size(outer) {
                if is_declared(Some(outer.id())) {
                    return true;
                }
                if !outer.is_any(BLOCKS) {
                    return false;
                }
            }
            inside = outer;
        }
        is_declared(None)
    }
}
