use std::cell::Cell;

use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, spaces, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case, Kind::CaseMatch, Kind::If],
    autocorrect: true,
    make: |_| Box::new(IdenticalConditionalBranches),
    ..CopDef::new("Style/IdenticalConditionalBranches")
};

crate::regexes! {
    SEMICOLON_AFTER = r"\A[ \t]*;[ \t]*";
    SEMICOLON_BEFORE = r"[ \t]*;[ \t]*\z";
}

struct IdenticalConditionalBranches;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Before,
    After,
}

fn branches(node: Node<'_>) -> Vec<Option<Node<'_>>> {
    if !node.is(Kind::If) {
        let mut out = node.branches();
        if let Some(last) = out.last_mut() {
            *last = node.else_branch();
        }
        return out;
    }
    let mut out = vec![node.if_branch()];
    let mut branch = node.else_branch();
    while let Some(nested) = branch.filter(|branch| branch.is(Kind::If)) {
        out.push(nested.node(1));
        branch = nested.node(2);
    }
    out.push(branch);
    out
}

fn is_duplicated<'a>(cx: &Cx<'a>, node: Node<'a>, expressions: &[Child<'a>]) -> bool {
    let Some(&first) = expressions.first() else {
        return false;
    };
    if expressions.iter().any(|&expression| expression != first) {
        return false;
    }
    let Some(assignment) = first.node().filter(|first| first.is_assignment()) else {
        return true;
    };
    let target = assignment.child_nodes().next().map(Node::source);
    let Some(condition) = node.condition() else {
        cx.abort();
        return false;
    };
    !condition
        .child_nodes()
        .any(|child| child.kind().is_variable() && Some(child.source()) == target)
}

fn assignable_condition(condition: Node<'_>) -> Option<&str> {
    if condition.is_call() {
        Some(condition.receiver().unwrap_or(condition).source())
    } else {
        condition.kind().is_variable().then(|| condition.source())
    }
}

fn assigned_name(head: Node<'_>) -> Option<&str> {
    if !head.is_assignment() {
        None
    } else if head.is(Kind::Send) {
        head.receiver().map(Node::source)
    } else {
        head.sym(0)
    }
}

fn is_inline_form<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    match node.kind() {
        Kind::Def | Kind::Defs => node.is_endless(),
        Kind::If | Kind::While | Kind::Until => node.is_modifier_form(),
        Kind::Rescue => node
            .resbody_branches()
            .first()
            .is_some_and(|branch| is_rescue_modifier(cx, *branch)),
        Kind::Resbody => is_rescue_modifier(cx, node),
        _ => false,
    }
}

fn is_statement<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let is_node = |other: Option<Node<'a>>| other.is_some_and(|other| other.same(node));
    match parent.kind() {
        Kind::Kwbegin | Kind::Block | Kind::Numblock | Kind::Itblock | Kind::Ensure => true,
        _ if is_inline_form(cx, parent) => false,
        Kind::Begin | Kind::Def | Kind::Defs | Kind::Rescue | Kind::Resbody => true,
        Kind::If => !parent.is_ternary() && !is_node(parent.condition()),
        Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::When
        | Kind::InPattern
        | Kind::For
        | Kind::While
        | Kind::Until => is_node(parent.body()),
        Kind::Case | Kind::CaseMatch => is_node(parent.else_branch()),
        _ => false,
    }
}

fn assignment_parent(node: Node<'_>) -> Option<Node<'_>> {
    node.parent().filter(|parent| parent.is_assignment())
}

fn is_hoistable<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    !(node.is(Kind::If) && (node.is_ternary() || node.is_then()))
        && is_statement(cx, assignment_parent(node).unwrap_or(node))
}

fn is_value_position(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        let is_explicit_begin =
            parent.is(Kind::Kwbegin) || (parent.is(Kind::Begin) && parent.loc_begin().is_some());
        parent.is_assignment() || (is_explicit_begin && node.is_value_used())
    })
}

fn is_jump(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Return | Kind::Break | Kind::Next | Kind::Redo | Kind::Retry => true,
        kind if kind.is_any_block() || kind.is_any_def() => false,
        _ => node.child_nodes().any(is_jump),
    }
}

fn removal_range(expression: Node<'_>) -> Range<'_> {
    let range = expression.range();
    let lines = by_whole_lines(range, true);
    if lines.source().strip_ws() == expression.source() {
        return lines;
    }
    let src = range.src;
    let after = src.slice(range.end_pos(), src.line_end(range.last_line()));
    if let Some(found) = SEMICOLON_AFTER.find(after) {
        return range.with_end(range.end_pos() + found.as_str().char_len());
    }
    let before = src.slice(src.line_start(range.line()), range.begin_pos());
    if let Some(found) = SEMICOLON_BEFORE.find(before) {
        return range.with_begin(range.begin_pos() - found.as_str().char_len());
    }
    with_surrounding_space(range, Space::RIGHT.no_newlines())
}

fn hoist<'a>(fix: &mut Corrector<'a>, node: Node<'a>, expression: Node<'a>, position: Position) {
    let outer = assignment_parent(node);
    let indentation = spaces(outer.unwrap_or(node).column());
    let source = expression.source();
    if position == Position::Before {
        fix.insert_before(outer.unwrap_or(node), format!("{source}\n{indentation}"));
        return;
    }
    let assignment = outer.map(|outer| outer.range().with_end(node.begin_pos()));
    if let Some(assignment) = assignment {
        fix.remove(assignment);
    }
    let prefix = assignment.map_or("", Range::source);
    fix.insert_after(node, format!("\n{indentation}{prefix}{source}"));
}

fn check_expressions<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    expressions: &[Child<'a>],
    position: Position,
) {
    let is_hoistable = is_hoistable(cx, node);
    let is_inserted = Cell::new(false);
    for expression in expressions
        .iter()
        .filter_map(|expression| expression.node())
    {
        let message = format!("Move `{}` out of the conditional.", expression.source());
        cx.add(expression, message, |fix| {
            let is_void =
                position == Position::After && is_value_position(node) && is_jump(expression);
            if !is_hoistable || is_void {
                return;
            }
            fix.remove(removal_range(expression));
            if !is_inserted.replace(true) {
                hoist(fix, node, expression, position);
            }
        });
    }
}

fn is_single_child(branch: Node<'_>) -> bool {
    !branch.is(Kind::Begin) || branch.child_count() == 1
}

fn is_last_child(node: Node<'_>) -> bool {
    node.parent()
        .is_none_or(|parent| parent.child_nodes().next_back() == Some(node))
}

impl<'a> Cop<'a> for IdenticalConditionalBranches {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_skipped = if node.is(Kind::If) {
            node.is_elsif()
        } else {
            !node.has_else()
        };
        let branches: Option<Vec<_>> = branches(node).into_iter().collect();
        let Some(branches) = branches.filter(|_| !is_skipped) else {
            return;
        };
        let expressions = |pick: fn(Node<'a>) -> Child<'a>| -> Vec<Child<'a>> {
            branches
                .iter()
                .map(|&branch| {
                    if branch.is(Kind::Begin) {
                        pick(branch)
                    } else {
                        Child::Node(branch)
                    }
                })
                .collect()
        };
        let tails = expressions(Node::last_child);
        if is_duplicated(cx, node, &tails) {
            check_expressions(cx, node, &tails, Position::After);
        }
        if cx.is_aborted() || (is_last_child(node) && branches.iter().copied().any(is_single_child))
        {
            return;
        }
        let heads = expressions(|branch| branch.child(0));
        if !is_duplicated(cx, node, &heads) {
            return;
        }
        let Some(condition) = node.condition() else {
            cx.abort();
            return;
        };
        let assigned = heads
            .first()
            .and_then(|head| head.node())
            .and_then(assigned_name);
        if assigned.is_none() || assigned != assignable_condition(condition) {
            check_expressions(cx, node, &heads, Position::Before);
        }
    }
}
