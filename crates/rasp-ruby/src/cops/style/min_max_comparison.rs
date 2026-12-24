use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(MinMaxComparison),
    ..CopDef::new("Style/MinMaxComparison")
};

struct MinMaxComparison;

fn preferred_call(node: Node<'_>) -> Option<String> {
    let condition = node.condition()?;
    let comparison = if condition.is(Kind::Begin) && condition.child_count() == 1 {
        condition.node(0)?
    } else {
        condition
    };
    if !comparison.is(Kind::Send) || comparison.child_count() != 3 {
        return None;
    }
    let is_greater = match comparison.method_name() {
        ">" | ">=" => true,
        "<" | "<=" => false,
        _ => return None,
    };
    let (left, right) = (comparison.receiver()?, comparison.first_argument()?);
    let (first, second) = (node.node(1)?, node.node(2)?);
    let is_max = if left == first && right == second {
        is_greater
    } else if left == second && right == first {
        !is_greater
    } else {
        return None;
    };
    let method = if is_max { "max" } else { "min" };
    Some(format!("[{}, {}].{method}", left.source(), right.source()))
}

impl<'a> Cop<'a> for MinMaxComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(replacement) = preferred_call(node) else {
            return;
        };
        cx.add(node, format!("Use `{replacement}` instead."), |fix| {
            if !node.is_elsif() {
                fix.replace(node, &replacement);
                return;
            }
            let outer = node.parent().and_then(|parent| parent.loc(LocKey::Else));
            if let (Some(outer), Some(inner), Some(branch)) =
                (outer, node.loc_else(), node.else_branch())
            {
                fix.remove(outer.with_end(inner.begin_pos()));
                fix.replace(branch, &replacement);
            }
        });
    }
}
