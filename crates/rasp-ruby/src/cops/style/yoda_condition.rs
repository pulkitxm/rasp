use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "!=", "<=", ">=", ">", "<"],
    autocorrect: true,
    make: |_| Box::new(YodaCondition),
    ..CopDef::new("Style/YodaCondition")
};

struct YodaCondition;

fn is_constant(node: Node<'_>) -> bool {
    node.is_recursive_literal() || node.is(Kind::Const)
}

fn is_interpolated(node: Node<'_>) -> bool {
    node.is(Kind::Dstr) || (node.is(Kind::Regexp) && node.is_interpolation())
}

fn is_program_name_check(left: Node<'_>, right: Node<'_>) -> bool {
    left.source() == "__FILE__"
        && right.is(Kind::Gvar)
        && matches!(right.sym(0), Some("$0" | "$PROGRAM_NAME"))
}

fn reversed(operator: &str) -> &str {
    match operator {
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        operator => operator,
    }
}

impl<'a> Cop<'a> for YodaCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(left), Some(right)) = (node.receiver(), node.first_argument()) else {
            return;
        };
        let is_equality = node.is_method_in(&["==", "!="]);
        let is_misplaced = match (is_constant(left), is_constant(right)) {
            (true, false) => cx.style().starts_with("forbid"),
            (false, true) => cx.style().starts_with("require"),
            _ => false,
        };
        if !is_misplaced
            || is_interpolated(left)
            || (!is_equality && cx.style().ends_with("equality_operators_only"))
            || (is_equality && is_program_name_check(left, right))
        {
            return;
        }
        let message = format!("Reverse the order of the operands `{}`.", node.source());
        cx.add(node, message, |fix| {
            let operator = reversed(node.method_name());
            if is_constant(right) {
                fix.insert_before(left, format!("{} {operator} ", right.source()));
                fix.remove(node.range().with_begin(left.end_pos()));
            } else {
                fix.remove(node.range().with_end(right.begin_pos()));
                fix.insert_after(right, format!(" {operator} {}", left.source()));
            }
        });
    }
}
