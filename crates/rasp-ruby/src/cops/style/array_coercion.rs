use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If, Kind::Array],
    autocorrect: true,
    make: |_| Box::new(ArrayCoercion),
    ..CopDef::new("Style/ArrayCoercion")
};

struct ArrayCoercion;

fn single_child(node: Node<'_>, kind: Kind) -> Option<Node<'_>> {
    node.node(0)
        .filter(|_| node.is(kind) && node.child_count() == 1)
}

fn unless_array(node: Node<'_>) -> Option<&str> {
    let (condition, assignment) = (node.node(0)?, node.node(2)?);
    let checked = condition.receiver().filter(|r| r.is(Kind::Lvar))?.sym(0)?;
    let is_check = condition.is(Kind::Send)
        && condition.child_count() == 3
        && condition.is_method("is_a?")
        && condition.first_argument()?.is_global_const("Array");
    let wrapped = single_child(assignment.expression()?, Kind::Array)?;
    let is_wrap = assignment.is(Kind::Lvasgn)
        && assignment.sym(0) == Some(checked)
        && wrapped.is(Kind::Lvar)
        && wrapped.sym(0) == Some(checked);
    (is_check && is_wrap && node.child(1).is_none()).then_some(checked)
}

impl<'a> Cop<'a> for ArrayCoercion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::If) {
            if let Some(name) = unless_array(node) {
                let message = format!("Use `Array({name})` instead of explicit `Array` check.");
                cx.add(node, message, |fix| {
                    fix.replace(node, format!("{name} = Array({name})"));
                });
            }
            return;
        }
        if !node.is_square_brackets() {
            return;
        }
        let splat = single_child(node, Kind::Array).and_then(|s| single_child(s, Kind::Splat));
        if let Some(argument) = splat {
            let source = argument.source();
            let message = format!("Use `Array({source})` instead of `[*{source}]`.");
            cx.add(node, message, |fix| {
                fix.replace(node, format!("Array({source})"));
            });
        }
    }
}
