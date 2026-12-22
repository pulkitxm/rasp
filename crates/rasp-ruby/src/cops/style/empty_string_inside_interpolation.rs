use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::endless_method_body_help::is_command_call;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(EmptyStringInsideInterpolation),
    ..CopDef::new("Style/EmptyStringInsideInterpolation")
};

struct EmptyStringInsideInterpolation;

fn is_interpolated(node: Node<'_>) -> bool {
    node.parent()
        .and_then(Node::parent)
        .is_some_and(|literal| literal.is_any(&[Kind::Dstr, Kind::Dsym, Kind::Regexp, Kind::Xstr]))
}

fn is_empty_outcome(branch: Option<Node<'_>>) -> bool {
    branch.is_some_and(|branch| match branch.kind() {
        Kind::Nil => true,
        Kind::Str => branch.str_value() == Some(""),
        _ => false,
    })
}

fn has_nested_ternary(node: Node<'_>) -> bool {
    node.condition().is_some_and(|condition| {
        condition.descendants().any(|n| {
            n.is(Kind::If)
                && !n.is_modifier_form()
                && is_interpolated(n)
                && (is_empty_outcome(n.if_branch()) || is_empty_outcome(n.else_branch()))
        })
    })
}

fn correct_to_modifier<'a>(
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    outcome: Node<'a>,
    keyword: &str,
) -> Option<()> {
    let condition = node.condition()?.source();
    let range = node.range();
    fix.remove(range.with_end(outcome.begin_pos()));
    fix.replace(
        range.with_begin(outcome.end_pos()),
        format!(" {keyword} {condition}"),
    );
    Some(())
}

fn check_ternary<'a>(cx: &Cx<'a>, node: Node<'a>, outcome: Option<Node<'a>>, keyword: &str) {
    let Some(outcome) = outcome.filter(|outcome| outcome.is_single_line()) else {
        return;
    };
    cx.add(
        node,
        "Do not return empty strings in string interpolation.",
        |fix| {
            if !has_nested_ternary(node)
                && correct_to_modifier(fix, node, outcome, keyword).is_none()
            {
                cx.abort();
            }
        },
    );
}

fn ternary_branch(branch: Node<'_>) -> String {
    let arguments = branch
        .first_argument()
        .zip(branch.last_argument())
        .filter(|_| !branch.is_any_block() && !branch.is(Kind::Return) && is_command_call(branch));
    let Some((first, last)) = arguments else {
        return branch.source().to_owned();
    };
    let arguments = first.range().with_end(last.end_pos());
    let method = branch.range().with_end(arguments.begin_pos());
    format!("{}({})", method.source().rstrip(), arguments.source())
}

fn correct_to_ternary<'a>(fix: &mut Corrector<'a>, node: Node<'a>) -> Option<()> {
    let condition = node.condition()?.source();
    let branch = ternary_branch(node.if_branch()?);
    let outcomes = if node.is_unless() {
        format!("'' : {branch}")
    } else {
        format!("{branch} : ''")
    };
    fix.replace(node, format!("{condition} ? {outcomes}"));
    Some(())
}

fn check_modifier<'a>(cx: &Cx<'a>, interpolation: Node<'a>, node: Node<'a>) {
    cx.add(
        interpolation,
        "Do not use trailing conditionals in string interpolation.",
        |fix| {
            let is_nested = node
                .descendants()
                .any(|n| n.is(Kind::If) && n.is_modifier_form() && is_interpolated(n));
            if !is_nested && correct_to_ternary(fix, node).is_none() {
                cx.abort();
            }
        },
    );
}

impl<'a> Cop<'a> for EmptyStringInsideInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for interpolation in node.child_nodes().filter(|n| n.is(Kind::Begin)) {
            for node in interpolation.child_nodes().filter(|n| n.is(Kind::If)) {
                match (cx.style(), node.is_modifier_form()) {
                    ("trailing_conditional", false) => {
                        if is_empty_outcome(node.if_branch()) {
                            check_ternary(cx, node, node.else_branch(), "unless");
                        }
                        if is_empty_outcome(node.else_branch()) {
                            check_ternary(cx, node, node.if_branch(), "if");
                        }
                    }
                    ("ternary", true) => check_modifier(cx, interpolation, node),
                    _ => {}
                }
            }
        }
    }
}
