use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::open_end::has_open_end;
use crate::cops::shared::parentheses_corrector::{
    correct_parentheses, is_heredoc_stranding_code_after_close,
};
use crate::cops::shared::reparse::{Reparse, Tree};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    autocorrect: true,
    make: |_| {
        Box::new(RedundantParentheses {
            pending: Vec::new(),
            places: FxHashMap::default(),
        })
    },
    ..CopDef::new("Style/RedundantParentheses")
};

struct RedundantParentheses<'a> {
    pending: Vec<(Node<'a>, &'static str)>,
    places: FxHashMap<u32, usize>,
}

fn is_parent<'a>(node: Node<'a>, matches: impl Fn(Node<'a>) -> bool) -> bool {
    node.parent().is_some_and(matches)
}

fn has_one_child(node: Node<'_>) -> bool {
    node.children()
        .filter(|child| !matches!(child, Child::None))
        .count()
        == 1
}

fn is_ternary(node: Node<'_>) -> bool {
    node.is(Kind::If) && node.is_ternary()
}

fn is_ignored_syntax(node: Node<'_>) -> bool {
    is_parent(node, |parent| match parent.kind() {
        Kind::WhilePost | Kind::UntilPost | Kind::MatchWithLvasgn => true,
        Kind::Send | Kind::Super | Kind::Yield => is_like_method_argument_parentheses(parent),
        Kind::Return | Kind::Next | Kind::Break => parent.is_multiline(),
        _ => false,
    })
}

fn is_like_method_argument_parentheses(call: Node<'_>) -> bool {
    matches!(*call.arguments(), [argument] if argument.is(Kind::Begin))
        && !call.is_parenthesized()
        && !call.is_operator_method()
}

fn is_required<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let is_letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase());
    let before = if node.begin_pos() == 0 {
        cx.src.len()
    } else {
        node.begin_pos()
    };
    is_letter(cx.src.char_before(before)) || is_letter(cx.src.char(node.end_pos()))
}

fn is_ternary_parentheses_required(cx: &Cx<'_>) -> bool {
    let config = cx.all.for_cop("Style/TernaryParentheses");
    config.truthy("Enabled")
        && matches!(
            config.str("EnforcedStyle"),
            Some("require_parentheses" | "require_parentheses_when_complex")
        )
}

fn is_expression_allowed<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    is_parent(node, |parent| {
        (parent.is_keyword() && is_required(cx, node))
            || (!has_one_child(node)
                && !parent.is(Kind::Begin)
                && !parent.is_any_def()
                && !parent.is_any_block())
            || (is_ternary(parent) && is_ternary_parentheses_required(cx))
            || parent.kind().is_range()
    })
}

fn is_allowed<'a>(cx: &Cx<'a>, node: Node<'a>, inner: Node<'a>) -> bool {
    let is_handler = |node: Node<'_>| node.is(Kind::Resbody);
    let pattern_kind = if cx.ruby <= 27 {
        Kind::MatchPattern
    } else {
        Kind::MatchPatternP
    };
    is_parent(node, |parent| {
        is_handler(parent) || is_parent(parent, is_handler)
    }) || (is_parent(node, Node::is_call) && inner.is(pattern_kind))
        || (node.child_count() == 1
            && !inner.kind().is_variable()
            && is_parent(node, |parent| parent.is(Kind::Pin)))
        || is_expression_allowed(cx, node)
        || is_heredoc_stranding_code_after_close(node)
}

fn has_redundant_keyword_parentheses(node: Node<'_>) -> bool {
    if !node.is_keyword() {
        return false;
    }
    if node.is_special_keyword() {
        return true;
    }
    match node.node(0).filter(|_| has_one_child(node)) {
        Some(argument) if argument.is(Kind::Begin) => argument.is_parenthesized(),
        _ => node.child_count() == 0 || node.is_parenthesized(),
    }
}

fn is_disallowed_literal(outer: Node<'_>, node: Node<'_>) -> bool {
    node.is_literal()
        && (!node.kind().is_range()
            || is_parent(outer, |parent| {
                parent.is(Kind::Begin) && has_one_child(parent)
            }))
}

fn is_body_range(outer: Node<'_>, node: Node<'_>) -> bool {
    !outer.is_chained()
        && node.kind().is_range()
        && is_parent(outer, |parent| {
            parent.is(Kind::Begin)
                && ((node.node(0).is_none() && parent.node(0) == Some(outer))
                    || (node.node(1).is_none() && parent.last_child().node() == Some(outer)))
        })
}

fn is_disallowed_pattern_matching(outer: Node<'_>, node: Node<'_>) -> bool {
    !is_parent(outer, |parent| {
        (parent.is_any_def() && parent.is_endless()) || parent.is_assignment()
    }) && node.kind().is_any_match_pattern()
        && !node
            .ancestors()
            .any(|ancestor| ancestor.kind().is_operator_keyword())
}

fn is_interpolation(outer: Node<'_>) -> bool {
    is_parent(outer, |parent| {
        parent.is(Kind::Begin) && is_parent(parent, |string| string.is(Kind::Dstr))
    })
}

fn is_call_needing_parentheses(node: Node<'_>) -> bool {
    node.is_call()
        && (node.receiver().is_none() || node.loc_dot().is_some())
        && node.has_arguments()
}

fn is_argument_of_parenthesized_call(outer: Node<'_>, node: Node<'_>) -> bool {
    !(node.kind().is_basic_conditional()
        || node.is(Kind::Rescue)
        || is_call_needing_parentheses(node))
        && is_parent(outer, |parent| {
            parent.is_call() && parent.is_parenthesized() && parent.receiver() != Some(outer)
        })
}

fn is_one_line_rescue(outer: Node<'_>, node: Node<'_>) -> bool {
    node.is(Kind::Rescue)
        && is_parent(outer, |parent| {
            !is_ternary(parent)
                && !(parent.kind().is_conditional() && parent.condition() == Some(outer))
                && !parent.is_call()
                && !parent.is_any(&[Kind::Array, Kind::Pair])
        })
}

fn is_redundant_logical_expression<'a>(cx: &Cx<'a>, outer: Node<'a>, node: Node<'a>) -> bool {
    let allows_multiline = || {
        cx.all
            .for_enabled_cop("Style/ParenthesesAroundCondition")
            .truthy("AllowInMultilineConditions")
    };
    !(node.is_semantic_operator() && !outer.is_root())
        && !(node.is_multiline() && allows_multiline())
        && !is_parent(outer, |parent| {
            parent.is_any(&[Kind::Or, Kind::Send, Kind::Splat, Kind::Kwsplat])
                || (!node.is(Kind::And) && parent.is(Kind::And))
                || is_ternary(parent)
        })
}

fn is_number_after_sign(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let is_argument = node.parent().is_some_and(|parent| {
        let receiver = parent.receiver();
        parent.is_call() && !receiver.is_some_and(|receiver| receiver.same(node))
    });
    let mut first = node;
    while let Some(next) = match first.kind() {
        Kind::Begin => first.node(0),
        kind if kind.is_call() => first.receiver(),
        _ => None,
    } {
        first = next;
    }
    let before = cx.src.slice(0, node.begin_pos());
    !is_argument
        && first.is_any(&[Kind::Int, Kind::Float, Kind::Rational, Kind::Complex])
        && !first.source().starts_with(['+', '-'])
        && before.trim_end_matches(['(', ' ']).ends_with(['+', '-'])
}

fn ends_other(verified: &FxHashSet<u32>, node: Node<'_>) -> bool {
    if !node.node(0).is_some_and(has_open_end) {
        return false;
    }
    let mut end = node.end_pos();
    for ancestor in node.ancestors() {
        if ancestor.is(Kind::Begin) && ancestor.is_parenthesized() {
            if ancestor
                .last_child()
                .node()
                .is_none_or(|last| last.end_pos() != end)
            {
                return false;
            }
            let is_ternary_condition = ancestor.parent().is_some_and(|parent| {
                parent.is(Kind::If)
                    && parent.is_ternary()
                    && parent
                        .condition()
                        .is_some_and(|condition| condition.same(ancestor))
            });
            if is_ternary_condition || verified.contains(&ancestor.id()) {
                return true;
            }
            end = ancestor.end_pos();
        } else if ancestor.end_pos() != end {
            return false;
        }
    }
    false
}

fn is_unwrapped_lambda(node: Node<'_>) -> bool {
    node.is_lambda_or_proc()
        && (node.is_braces() || node.send_node().is_some_and(Node::is_lambda_literal))
}

fn offense_subject<'a>(cx: &Cx<'a>, outer: Node<'a>, node: Node<'a>) -> Option<&'static str> {
    if has_redundant_keyword_parentheses(node) {
        return Some("a keyword");
    }
    if is_disallowed_literal(outer, node) {
        return Some("a literal");
    }
    if node.kind().is_variable() {
        return Some("a variable");
    }
    if node.is(Kind::Const) {
        return Some("a constant");
    }
    if is_parent(outer, Node::is_any_block) || is_body_range(outer, node) {
        return Some("block body");
    }
    if node.is_assignment() && (outer.is_root() || is_parent(outer, |p| p.is(Kind::Begin))) {
        return Some("an assignment");
    }
    if is_unwrapped_lambda(node) {
        return Some("an expression");
    }
    if is_disallowed_pattern_matching(outer, node) {
        return Some("a one-line pattern matching");
    }
    if is_interpolation(outer) {
        return Some("an interpolated expression");
    }
    let is_operator = node.kind().is_operator_keyword();
    if is_argument_of_parenthesized_call(outer, node)
        && !(is_operator && node.is_semantic_operator())
    {
        return Some("a method argument");
    }
    if is_one_line_rescue(outer, node) {
        return Some("a one-line rescue");
    }
    if outer.is_chained() {
        return None;
    }
    if is_operator {
        is_redundant_logical_expression(cx, outer, node).then_some("a logical expression")
    } else {
        (node.is_comparison_method() && outer.is_root()).then_some("a comparison expression")
    }
}

fn has_square_brackets(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method("[]")
        && node.receiver().is_some_and(|receiver| {
            receiver.each_node().any(|part| {
                part.is_any(&[Kind::Str, Kind::Array, Kind::Hash, Kind::Const])
                    || part.kind().is_variable()
                    || (part.is(Kind::Send) && part.child_count() == 2)
            })
        })
}

fn is_call_with_redundant_parentheses(outer: Node<'_>, node: Node<'_>) -> bool {
    let is_sole_child = || {
        outer.parent().is_none_or(|parent| {
            !parent.is_any(&[Kind::Splat, Kind::Kwsplat]) && has_one_child(parent)
        })
    };
    (node.is_call() || node.is_any(&[Kind::Super, Kind::Yield, Kind::Defined]))
        && !node.is_prefix_not()
        && (is_sole_child()
            || node.arguments().is_empty()
            || node.is_parenthesized()
            || has_square_brackets(node))
}

fn is_assigned_in_condition(outer: Node<'_>, node: Node<'_>) -> bool {
    node.is_setter_method()
        && is_parent(outer, |parent| {
            parent.kind().is_basic_conditional()
                && parent
                    .condition()
                    .is_some_and(|condition| condition.same(outer))
        })
}

fn call_subject<'a>(outer: Node<'a>, node: Node<'a>) -> Option<&'static str> {
    let is_block = node.is_any_block() && node.is_braces() && !node.is_lambda_or_proc();
    if !node.is_call() && !is_block {
        return None;
    }
    let mut call = node.send_node().unwrap_or(node);
    let subject = if call.is_unary_operation() {
        if outer.is_chained() {
            return None;
        }
        while call.is(Kind::Send) && call.is_unary_operation() && !call.is_prefix_not() {
            call = call.receiver()?;
        }
        "a unary operation"
    } else {
        if is_assigned_in_condition(outer, call) {
            return None;
        }
        "a method call"
    };
    is_call_with_redundant_parentheses(outer, call).then_some(subject)
}

fn normalize(kind: Kind, mut children: Vec<Tree<'_>>) -> Tree<'_> {
    if matches!(kind, Kind::Begin | Kind::Kwbegin) {
        children = children
            .into_iter()
            .flat_map(|child| match child {
                Tree::Node(Kind::Begin, parts) => parts,
                other => vec![other],
            })
            .collect();
    }
    if kind == Kind::Begin && matches!(children.as_slice(), [Tree::Node(..)]) {
        children.remove(0)
    } else {
        rotate(kind, children)
    }
}

fn rotate(kind: Kind, mut children: Vec<Tree<'_>>) -> Tree<'_> {
    if !kind.is_operator_keyword()
        || !matches!(children.get(1), Some(Tree::Node(right, _)) if *right == kind)
    {
        return Tree::Node(kind, children);
    }
    if let Some(Tree::Node(_, mut right)) = children.pop()
        && let Some(last) = right.pop()
    {
        children.append(&mut right);
        children = vec![rotate(kind, children), last];
    }
    rotate(kind, children)
}

impl<'a> RedundantParentheses<'a> {
    fn register(&mut self, node: Node<'a>, subject: &'static str) {
        let place = *self.places.entry(node.id()).or_insert(self.pending.len());
        if place == self.pending.len() {
            self.pending.push((node, subject));
        } else {
            self.pending[place].1 = subject;
        }
    }
}

impl<'a> Cop<'a> for RedundantParentheses<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(inner) = node.node(0) else {
            return;
        };
        if !node.is_parenthesized() || is_allowed(cx, node, inner) || is_ignored_syntax(node) {
            return;
        }
        if let Some(subject) = offense_subject(cx, node, inner) {
            let is_moved = subject != "block body"
                && inner.kind().is_range()
                && !is_argument_of_parenthesized_call(node, inner);
            let target = if is_moved { node.parent() } else { Some(node) };
            if let Some(target) = target {
                self.register(target, subject);
            }
        } else if let Some(subject) = call_subject(node, inner) {
            self.register(node, subject);
        }
    }

    fn on_investigation_end(&mut self, cx: &Cx<'a>) {
        let nodes: Vec<_> = self.pending.iter().map(|(node, _)| *node).collect();
        let mut reparse = Reparse::new(str::to_owned, normalize);
        let fix = |fix: &mut Corrector<'a>, node| correct_parentheses(cx, fix, node);
        let nodes = reparse.verified(cx, &nodes, fix);
        let verified: FxHashSet<_> = nodes.iter().map(|node| node.id()).collect();
        for node in nodes {
            let (_, subject) = self.pending[self.places[&node.id()]];
            let message = format!("Don't use parentheses around {subject}.");
            cx.add(node, message, |fix| {
                let is_kept = || is_number_after_sign(cx, node) || ends_other(&verified, node);
                if !(cx.keeps_code() && is_kept()) {
                    correct_parentheses(cx, fix, node);
                }
            });
        }
    }
}
