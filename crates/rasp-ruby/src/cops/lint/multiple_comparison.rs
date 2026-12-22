use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: OPERATORS,
    autocorrect: true,
    make: |_| Box::new(MultipleComparison),
    ..CopDef::new("Lint/MultipleComparison")
};

struct MultipleComparison;

const MSG: &str = "Use the `&&` operator to compare multiple values.";
const OPERATORS: &[&str] = &["<", ">", "<=", ">="];

fn center(node: Node<'_>) -> Option<Node<'_>> {
    let left = node
        .receiver()
        .filter(|left| left.is(Kind::Send) && left.is_method_in(OPERATORS))?;
    let center = left.node(2)?;
    let is_set_operation = center.is(Kind::Send) && center.is_method_in(&["&", "|", "^"]);
    (node.child_count() == 3 && left.child_count() == 3 && !is_set_operation).then_some(center)
}

impl<'a> Cop<'a> for MultipleComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(center) = center(node) {
            let source = center.source();
            cx.add(node, MSG, |fix| {
                fix.replace(center, format!("{source} && {source}"));
            });
        }
    }
}
