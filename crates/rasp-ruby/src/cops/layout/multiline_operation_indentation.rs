use crate::alignment::correct;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::multiline_expression::{
    argument_in_method_call, assignment_ancestor, correct_indentation, is_grouped,
    keyword_ancestor, left_hand_side, line_indentation, operation_description,
    validate_indentation_width,
};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{extract_rhs, signed};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Or, Kind::And, Kind::Send, Kind::Csend],
    autocorrect: true,
    validate: |config| validate_indentation_width("Layout/MultilineOperationIndentation", config),
    make: |_| Box::new(MultilineOperationIndentation),
    ..CopDef::new("Layout/MultilineOperationIndentation")
};

struct MultilineOperationIndentation;

fn operands(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if !node.is_call() {
        return Some((node.lhs()?, node.rhs()?));
    }
    let is_relevant = !node.is_method("[]")
        && node.loc_dot().is_none()
        && !(node.is(Kind::Send) && node.is_unary_operation());
    let receiver = node.receiver().filter(|_| is_relevant)?;
    Some((left_hand_side(receiver), node.first_argument()?))
}

fn is_aligned<'a>(cx: &Cx<'a>, node: Node<'a>, rhs: Range<'a>) -> bool {
    let assignment = assignment_ancestor(node, rhs);
    let is_value_on_own_line = assignment
        .and_then(extract_rhs)
        .is_some_and(|value| value.range().begins_its_line());
    is_value_on_own_line
        || (cx.is_style("aligned")
            && (assignment.is_some()
                || keyword_ancestor(node).is_some()
                || argument_in_method_call(node, false)
                    .is_some_and(|call| call.def_modifier().is_none())))
}

impl<'a> Cop<'a> for MultilineOperationIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((lhs, rhs)) = operands(node) else {
            return;
        };
        let rhs = rhs.range();
        if !rhs.begins_its_line() || is_grouped(node) {
            return;
        }
        let is_aligned = is_aligned(cx, node, rhs);
        let (used, expected) = if is_aligned {
            (signed(rhs.column()), signed(node.column()))
        } else {
            (
                signed(rhs.column()) - line_indentation(lhs),
                correct_indentation(cx, node),
            )
        };
        if used == expected {
            return;
        }
        let what = operation_description(node, rhs);
        let message = if is_aligned {
            format!("Align the operands of {what} spanning multiple lines.")
        } else {
            format!(
                "Use {expected} (not {used}) spaces for indenting {what} spanning multiple lines."
            )
        };
        cx.add(rhs, message, |fix| correct(cx, fix, rhs, expected - used));
    }
}
