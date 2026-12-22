use std::ops::Range as Lines;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::nil_methods::is_nil_method;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::And, Kind::If],
    min_ruby: 23,
    autocorrect: true,
    make: |_| Box::new(SafeNavigation),
    ..CopDef::new("Style/SafeNavigation")
};

struct SafeNavigation;

#[derive(Clone, Copy)]
enum Clause<'a> {
    Node(Node<'a>),
    Operator(Range<'a>),
}

impl<'a> Clause<'a> {
    fn begin_pos(self) -> usize {
        match self {
            Self::Node(node) => node.begin_pos(),
            Self::Operator(range) => range.begin_pos(),
        }
    }

    const fn node(self) -> Option<Node<'a>> {
        match self {
            Self::Node(node) => Some(node),
            Self::Operator(_) => None,
        }
    }
}

fn plain_receiver<'a>(node: Node<'a>, names: &[&str]) -> Option<Node<'a>> {
    node.receiver()
        .filter(|_| node.is(Kind::Send) && node.child_count() == 2 && node.is_method_in(names))
}

fn not_nil_check(node: Node<'_>) -> Option<Node<'_>> {
    plain_receiver(node, &["!"]).and_then(|check| plain_receiver(check, &["nil?"]))
}

fn is_same<'a>(left: Option<Node<'a>>, right: Option<Node<'a>>) -> bool {
    if left == right {
        return true;
    }
    let (Some(left), Some(right)) = (left, right) else {
        return false;
    };
    left.is_call()
        && right.is_call()
        && left.method_name() == right.method_name()
        && is_same(left.receiver(), right.receiver())
        && left.arguments() == right.arguments()
}

fn matching_receiver<'a>(chain: Option<Node<'a>>, checked: Node<'a>) -> Option<Node<'a>> {
    let mut receiver = chain?.receiver();
    while let Some(node) = receiver {
        if is_same(Some(node), Some(checked)) {
            return Some(node);
        }
        receiver = node.receiver();
    }
    None
}

fn is_receiver_of_call(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| parent.is(Kind::Send))
}

fn is_negated(mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent().filter(|parent| parent.is(Kind::Send)) {
        node = parent;
    }
    node.is(Kind::Send) && node.is_method("!")
}

fn is_unsafe_method(node: Node<'_>, call: Node<'_>) -> bool {
    is_negated(call)
        || (!(node.is(Kind::If) && node.is_ternary())
            && (call.is_assignment() || (!call.is_dot() && !call.is_safe_navigation())))
}

fn is_unsafe_method_used<'a>(cx: &Cx<'a>, node: Node<'a>, chain: Node<'a>, call: Node<'a>) -> bool {
    if is_unsafe_method(node, call) {
        return true;
    }
    for ancestor in call.ancestors().filter(|a| a.is(Kind::Send)) {
        if !cx.all.cop_enabled("Lint/SafeNavigationChain")
            || is_unsafe_method(node, ancestor)
            || is_nil_method(cx, ancestor.method_name())
        {
            return true;
        }
        if ancestor == chain {
            return false;
        }
    }
    false
}

fn chain_length(chain: Node<'_>, call: Node<'_>) -> usize {
    let mut length = 0;
    for ancestor in call.ancestors().filter(|a| a.is_call()) {
        length += 1;
        if ancestor == chain {
            break;
        }
    }
    length
}

fn is_offending<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    checked: Node<'a>,
    chain: Node<'a>,
    receiver: Node<'a>,
) -> bool {
    let Some(call) = receiver.parent() else {
        return false;
    };
    let max = cx
        .config
        .int("MaxChainLength")
        .and_then(|max| usize::try_from(max).ok())
        .unwrap_or(2);
    is_same(Some(checked), Some(receiver))
        && !(node.is(Kind::If) && node.is_unless() && !is_receiver_of_call(checked))
        && chain_length(chain, receiver) <= max
        && !is_unsafe_method_used(cx, node, chain, call)
        && !(chain.is(Kind::Send) && chain.is_method("empty?"))
}

fn is_dotless_operator_call(mut call: Node<'_>) -> bool {
    let is_dotless = |call: Node<'_>| {
        call.loc_dot().is_none()
            && (call.is_method("[]") || call.is_method("[]=") || call.is_operator_method())
    };
    if is_dotless(call) {
        return true;
    }
    while let Some(parent) = call.parent().filter(|parent| parent.is(Kind::Send)) {
        call = parent;
    }
    is_dotless(call)
}

fn ternary_candidate(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let (condition, first, second) = (node.condition()?, node.node(1)?, node.node(2)?);
    if first.is(Kind::Nil)
        && let Some(checked) = plain_receiver(condition, &["nil?", "!"])
    {
        return Some((checked, second));
    }
    second
        .is(Kind::Nil)
        .then(|| (not_nil_check(condition).unwrap_or(condition), first))
}

fn modifier_candidate(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let condition = node.condition()?;
    match (node.node(1), node.node(2)) {
        (None, Some(body)) => Some((
            plain_receiver(condition, &["nil?", "!"]).unwrap_or(condition),
            body,
        )),
        (Some(body), None) => Some((not_nil_check(condition).unwrap_or(condition), body)),
        _ => None,
    }
}

fn comments_between_children(cx: &Cx<'_>, node: Node<'_>) -> String {
    let mut lines: Vec<Lines<usize>> = Vec::new();
    let mut start = node.first_line();
    for child in node.child_nodes() {
        lines.push(start..child.first_line());
        start = child.last_line();
    }
    lines.push(start..node.last_line());
    lines
        .into_iter()
        .flatten()
        .filter_map(|line| cx.comment_at_line(line))
        .map(|comment| format!("{}\n", comment.text()))
        .collect()
}

fn add_safe_navigation<'a>(fix: &mut Corrector<'a>, start: Node<'a>, chain: Node<'a>) -> bool {
    for ancestor in start.ancestors() {
        if !ancestor.is_call() && !ancestor.is_any_block() {
            break;
        }
        if !ancestor.is(Kind::Send) || ancestor.is_operator_method() {
            continue;
        }
        let Some(dot) = ancestor.loc_dot() else {
            return false;
        };
        fix.insert_before(dot, "&");
        if ancestor == chain {
            break;
        }
    }
    true
}

fn finish_correction<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    chain: Node<'a>,
    start: Node<'a>,
) {
    let comments = comments_between_children(cx, node);
    if !comments.is_empty() {
        fix.insert_before(chain, comments);
    }
    if !add_safe_navigation(fix, start, chain) {
        cx.abort();
    }
}

fn check_if<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if node.has_else() || node.is_elsif() {
        return;
    }
    let is_ternary = node.is_ternary();
    let candidate = if is_ternary {
        ternary_candidate(node)
    } else {
        modifier_candidate(node)
    };
    let Some((checked, chain)) = candidate else {
        return;
    };
    if chain.is_any(&[Kind::Break, Kind::Next, Kind::Return, Kind::Yield]) {
        return;
    }
    let Some(receiver) = matching_receiver(Some(chain), checked) else {
        return;
    };
    let Some(call) = receiver.parent() else {
        return;
    };
    if !is_offending(cx, node, checked, chain, receiver)
        || is_dotless_operator_call(call)
        || call.is_double_colon()
    {
        return;
    }
    let body = if is_ternary {
        node.branches()
            .into_iter()
            .flatten()
            .find(|branch| !branch.is(Kind::Nil))
    } else {
        node.if_branch()
    };
    let Some(body) = body else {
        cx.abort();
        return;
    };
    cx.add(node, MESSAGE, |fix| {
        fix.remove(node.range().with_end(body.begin_pos()));
        fix.remove(node.range().with_begin(body.end_pos()));
        if checked.is(Kind::Csend) {
            fix.replace(receiver, checked.source());
        }
        if !call.is_safe_navigation() {
            match call.loc_dot() {
                Some(dot) => fix.insert_before(dot, "&"),
                None => cx.abort(),
            }
        }
        finish_correction(cx, fix, node, chain, call);
    });
}

const MESSAGE: &str =
    "Use safe navigation (`&.`) instead of checking if an object exists before calling the method.";

fn is_and_inside_begin(node: Node<'_>) -> bool {
    node.each_node()
        .any(|part| part.is(Kind::Begin) && part.node(0).is_some_and(|n| n.is(Kind::And)))
}

fn clauses(node: Node<'_>) -> Vec<Clause<'_>> {
    let mut parts = Vec::new();
    let nested = node.descendants().filter(|child| {
        child.is(Kind::And) && !child.ancestors().any(|ancestor| ancestor.is(Kind::Block))
    });
    for and in std::iter::once(node).chain(nested) {
        parts.extend(and.loc_operator().map(Clause::Operator));
        parts.extend(
            and.rhs()
                .filter(|rhs| !is_and_inside_begin(*rhs))
                .map(Clause::Node),
        );
        parts.extend(
            and.lhs()
                .filter(|lhs| !lhs.is(Kind::And) && !is_and_inside_begin(*lhs))
                .map(Clause::Node),
        );
    }
    parts.sort_by_key(|part| part.begin_pos());
    parts
}

fn strip_begin(node: Node<'_>) -> Option<Node<'_>> {
    if !node.is(Kind::Begin) {
        return Some(node);
    }
    match node.node(0) {
        Some(inner) if node.child_count() == 1 && !inner.is(Kind::Begin) => Some(inner),
        first => first.map(|_| node),
    }
}

fn is_followed_by_or(node: Node<'_>) -> bool {
    node.rhs().is_some_and(|rhs| {
        rhs.is(Kind::Or)
            || (rhs.is(Kind::Begin)
                && rhs.child_count() == 1
                && rhs.node(0).is_some_and(|inner| inner.is(Kind::Or)))
    })
}

fn check_clause<'a>(cx: &Cx<'a>, node: Node<'a>, left: &[Clause<'a>], right: Node<'a>) {
    let Some(lhs) = left.first().and_then(|clause| clause.node()) else {
        return;
    };
    let checked = not_nil_check(lhs);
    if checked.is_some() && !cx.config.truthy("ConvertCodeThatCanStartToReturnNil") {
        return;
    }
    let is_nil_check = checked.is_some();
    let checked = checked.unwrap_or(lhs);
    let Some(receiver) = matching_receiver(strip_begin(right), checked) else {
        return;
    };
    let is_whole_chain = checked.parent().is_none_or(|parent| !parent.is_call());
    if !is_offending(cx, node, checked, right, receiver) || !(is_whole_chain || is_nil_check) {
        return;
    }
    let Some(&Clause::Operator(operator)) = left.get(1) else {
        cx.abort();
        return;
    };
    let range = lhs.range().with_end(right.end_pos());
    cx.add(range, MESSAGE, |fix| {
        if cx.is_ignored_node(node) || is_followed_by_or(node) {
            return;
        }
        fix.remove(with_surrounding_space(lhs, Space::RIGHT));
        fix.remove(with_surrounding_space(operator, Space::RIGHT));
        fix.replace(receiver, checked.source());
        finish_correction(cx, fix, node, right, receiver);
    });
    cx.ignore_node(node);
}

impl<'a> Cop<'a> for SafeNavigation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::If) {
            check_if(cx, node);
            return;
        }
        let clauses = clauses(node);
        let pairs: Vec<_> = clauses.chunks(2).collect();
        for pair in pairs.windows(2) {
            if let Some(right) = pair[1].first().and_then(|clause| clause.node()) {
                check_clause(cx, node, pair[0], right);
            }
        }
    }
}
