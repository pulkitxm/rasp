use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::parentheses_corrector::correct_parentheses;
use crate::cops::shared::safe_assignment::{is_safe_assignment, is_safe_assignment_allowed};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If, Kind::While, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(ParenthesesAroundCondition),
    ..CopDef::new("Style/ParenthesesAroundCondition")
};

struct ParenthesesAroundCondition;

fn is_modifier(node: Node<'_>) -> bool {
    node.is(Kind::Rescue)
        || (node.kind().is_basic_conditional() && !node.is_ternary() && node.is_modifier_form())
}

fn is_command(node: Node<'_>) -> bool {
    let node = node.send_node().unwrap_or(node);
    node.is_any(&[Kind::Send, Kind::Csend, Kind::Super, Kind::Yield])
        && node.is_command_call()
        && !node.is_method("[]")
}

fn is_command_assignment(node: Node<'_>) -> bool {
    let value = node
        .last_child()
        .node()
        .filter(|_| node.is_assignment())
        .and_then(|value| {
            if value.is(Kind::Rescue) {
                value.body()
            } else {
                Some(value)
            }
        });
    value.is_some_and(|value| is_command_assignment(value) || is_command(value))
}

fn is_next_to_letter(node: Node<'_>) -> bool {
    let src = node.src();
    [src.char_before(node.begin_pos()), src.char(node.end_pos())]
        .into_iter()
        .flatten()
        .any(|c| c.is_ascii_lowercase())
}

fn is_allowed(cx: &Cx<'_>, condition: Node<'_>) -> bool {
    is_next_to_letter(condition)
        || (is_safe_assignment(condition)
            && (is_safe_assignment_allowed(cx)
                || cx
                    .all
                    .for_enabled_cop("Lint/AssignmentInCondition")
                    .truthy("AllowSafeAssignment")))
        || (condition.is_multiline() && cx.config.truthy("AllowInMultilineConditions"))
}

impl<'a> Cop<'a> for ParenthesesAroundCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(condition) = node
            .condition()
            .filter(|c| c.is(Kind::Begin) && c.child_count() == 1 && !node.is_ternary())
        else {
            return;
        };
        let Some(inner) = condition.node(0) else {
            return;
        };
        if (!node.is(Kind::If) && inner.is_any_block() && inner.is_keywords())
            || is_modifier(inner)
            || inner.is(Kind::Masgn)
            || is_command_assignment(inner)
            || is_allowed(cx, condition)
        {
            return;
        }
        let keyword = node.keyword();
        let article = if keyword == "while" { "a" } else { "an" };
        let message =
            format!("Don't use parentheses around the condition of {article} `{keyword}`.");
        cx.add(condition, message, |fix| {
            correct_parentheses(cx, fix, condition);
        });
    }
}
