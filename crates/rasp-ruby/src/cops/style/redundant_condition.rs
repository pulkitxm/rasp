use super::multiple_comparison::changes_on_every_call;
use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::comments_help::contains_comments;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(RedundantCondition),
    ..CopDef::new("Style/RedundantCondition")
};

struct RedundantCondition;

const PLAIN_NODES: &[Kind] = &[
    Kind::True,
    Kind::False,
    Kind::Nil,
    Kind::Begin,
    Kind::Self_,
    Kind::Dsym,
    Kind::Undef,
    Kind::BackRef,
    Kind::NthRef,
    Kind::Preexe,
    Kind::Postexe,
    Kind::Redo,
    Kind::Retry,
    Kind::MatchWithLvasgn,
    Kind::MatchCurrentLine,
    Kind::MatchPattern,
    Kind::MatchPatternP,
    Kind::Not,
    Kind::Iflipflop,
    Kind::Eflipflop,
    Kind::EmptyElse,
];

fn is_redundant_condition_offense<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    !node.is_modifier_form() && !node.is_elsif_conditional() && is_offense(cx, node)
}

fn is_offense<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let is_kept = |branch: Node<'a>| {
        branch.is(Kind::If) || (branch.is(Kind::Send) && branch.is_method("[]="))
    };
    let otherwise = node.node(2);
    !otherwise.is_some_and(is_kept)
        && is_condition_same_as_branch(cx, node)
        && !node.is_elsif()
        && (node.is_ternary()
            || otherwise
                .is_none_or(|branch| !branch.is_any(PLAIN_NODES) || branch.is_single_line()))
}

fn is_condition_same_as_branch<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let condition = node.condition();
    let Some(branch) = node.node(1) else {
        return false;
    };
    condition == Some(branch)
        || is_true_unless_other(cx, node)
        || (has_assignments(node) && condition == branch.expression())
        || (has_method_calls(node) && condition == branch.first_argument())
}

fn is_true_unless_other<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    (node.is_ternary() || node.is_if())
        && node.condition().is_some_and(|condition| {
            condition.is_call()
                && condition.is_predicate_method()
                && !is_allowed_method(cx.config, condition.method_name())
        })
        && node.if_branch().is_some_and(|branch| branch.is(Kind::True))
        && node
            .else_branch()
            .is_some_and(|branch| !branch.is(Kind::True))
}

fn assigned_name(node: Node<'_>) -> Option<&str> {
    match node.kind() {
        Kind::Lvasgn | Kind::Ivasgn | Kind::Cvasgn | Kind::Gvasgn => node.sym(0),
        Kind::Casgn => node.sym(1),
        _ => None,
    }
}

fn has_assignments(node: Node<'_>) -> bool {
    let name = node.node(1).and_then(assigned_name);
    name.is_some() && name == node.node(2).and_then(assigned_name)
}

fn has_method_calls(node: Node<'_>) -> bool {
    let (Some(first), Some(second)) = (node.if_branch(), node.else_branch()) else {
        return false;
    };
    has_plain_argument(first)
        && has_plain_argument(second)
        && first.is_method(second.method_name())
        && first.receiver() == second.receiver()
}

fn has_plain_argument(node: Node<'_>) -> bool {
    if !node.is(Kind::Send) || node.is_method("[]") {
        return false;
    }
    let &[argument] = node.arguments().as_slice() else {
        return false;
    };
    match argument.kind() {
        Kind::Splat
        | Kind::BlockPass
        | Kind::ForwardedRestarg
        | Kind::ForwardedKwrestarg
        | Kind::ForwardedArgs => false,
        Kind::Hash => !argument.node(0).is_some_and(Node::is_kwsplat_like),
        _ => true,
    }
}

fn offense_range(node: Node<'_>) -> Range<'_> {
    let range = node.range();
    match (node.loc(LocKey::Question), node.loc(LocKey::Colon)) {
        (Some(question), Some(colon)) if !has_method_calls(node) => question.join(colon),
        _ => range,
    }
}

fn needs_parentheses(node: Node<'_>) -> bool {
    (node.kind().is_basic_conditional() && node.is_modifier_form())
        || node.kind().is_range()
        || node.is(Kind::Rescue)
        || (node.kind().is_operator_keyword() && node.is_semantic_operator())
        || is_low_precedence_keyword(node)
}

fn is_low_precedence_keyword(node: Node<'_>) -> bool {
    if node.is(Kind::Send) {
        return node.is_prefix_not();
    }
    node.is_any(&[
        Kind::Return,
        Kind::Next,
        Kind::Break,
        Kind::Yield,
        Kind::Super,
    ]) && node.has_arguments()
        && !node.is_parenthesized()
}

fn wrapped_source(node: Node<'_>) -> String {
    if needs_parentheses(node) {
        format!("({})", node.source())
    } else if node.is(Kind::Hash) && !node.is_braces() {
        format!("{{ {} }}", node.source())
    } else {
        node.source().to_owned()
    }
}

fn condition_source(condition: Node<'_>) -> Option<String> {
    if !condition.is_call() {
        return None;
    }
    let Some(first) = condition
        .first_argument()
        .filter(|_| !condition.is_parenthesized())
    else {
        return Some(condition.source().to_owned());
    };
    let range = condition.range();
    let method = range.with_end(condition.loc_selector()?.end_pos());
    let arguments = range.with_begin(first.begin_pos());
    Some(format!("{}({})", method.source(), arguments.source()))
}

fn first_source(node: Node<'_>, branch: Node<'_>, is_binary: bool) -> Option<String> {
    let source = branch.source();
    if has_method_calls(node) && branch.is_parenthesized() {
        Some(source.strip_suffix(')').unwrap_or(source).to_owned())
    } else if is_binary {
        Some(format!(
            "{} {} ({}",
            branch.receiver()?.source(),
            branch.method_name(),
            branch.first_argument()?.source()
        ))
    } else if branch.is(Kind::True) {
        condition_source(node.condition()?)
    } else {
        Some(source.to_owned())
    }
}

fn second_source(node: Node<'_>, branch: Node<'_>, is_binary: bool) -> Option<String> {
    if is_binary {
        return Some(format!("{})", branch.first_argument()?.source()));
    }
    if has_method_calls(node) {
        return branch.first_argument().map(wrapped_source);
    }
    if needs_parentheses(branch) {
        return Some(format!("({})", branch.source()));
    }
    if branch.is(Kind::Send)
        && branch.has_arguments()
        && !branch.is_parenthesized()
        && !branch.is_operator_method()
        && !branch.is_assignment_method()
    {
        let arguments: Vec<_> = branch.arguments().into_iter().map(Node::source).collect();
        return Some(format!(
            "{}({})",
            branch.method_name(),
            arguments.join(", ")
        ));
    }
    if has_assignments(node) {
        return branch.expression().map(wrapped_source);
    }
    Some(branch.source().to_owned())
}

fn or_expression(node: Node<'_>) -> Option<String> {
    let (first, second) = (node.node(1)?, node.node(2)?);
    let has_calls = has_method_calls(node);
    let is_binary = has_calls && first.is_binary_operation() && !first.is_dot();
    let mut text = format!(
        "{} || {}",
        first_source(node, first, is_binary)?,
        second_source(node, second, is_binary)?
    );
    if has_calls && first.is_parenthesized() {
        text.push(')');
    }
    if node.parent().is_some_and(|parent| parent.is(Kind::Send)) {
        text = format!("({text})");
    }
    Some(text)
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    if node.descendants().any(|child| contains_comments(cx, child)) {
        return;
    }
    if cx.keeps_code() && node.condition().is_some_and(changes_on_every_call) {
        return;
    }
    let is_assigning = node.if_branch().is_some_and(Node::is_assignment);
    if node.is_ternary() && !has_method_calls(node) && !is_assigning {
        fix.replace(offense_range(node), "||");
        if let Some(branch) = node.else_branch().filter(|n| n.kind().is_range()) {
            fix.wrap(branch, "(", ")");
        }
        return;
    }
    let corrected = if node.else_branch().is_none() {
        node.if_branch().map(|branch| branch.source().to_owned())
    } else {
        or_expression(node)
    };
    match corrected {
        Some(text) => fix.replace(node, text),
        None => cx.abort(),
    }
}

impl<'a> Cop<'a> for RedundantCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_redundant_condition_offense(cx, node)
            || node.ancestors().any(|ancestor| {
                ancestor.is(Kind::If) && is_redundant_condition_offense(cx, ancestor)
            })
        {
            return;
        }
        let message = if node.else_branch().is_none() {
            "This condition is not needed."
        } else {
            "Use double pipes `||` instead."
        };
        cx.add(offense_range(node), message, |fix| correct(cx, fix, node));
    }
}
