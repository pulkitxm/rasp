use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "!="],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(EvenOdd),
    ..CopDef::new("Style/EvenOdd")
};

struct EvenOdd;

fn int_argument(node: Node<'_>) -> Option<i128> {
    node.first_argument()
        .filter(|arg| node.child_count() == 3 && arg.is(Kind::Int))?
        .child(0)
        .int()
}

fn modulo_base(node: Node<'_>) -> Option<Node<'_>> {
    let modulo = if node.is(Kind::Begin) && node.child_count() == 1 {
        node.node(0)?
    } else {
        node
    };
    (modulo.is(Kind::Send) && modulo.is_method("%") && int_argument(modulo) == Some(2))
        .then(|| modulo.receiver())
        .flatten()
}

impl<'a> Cop<'a> for EvenOdd {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_equal = node.is_method("==");
        let method = match int_argument(node) {
            Some(0) if is_equal => "even",
            Some(1) if !is_equal => "even",
            Some(0 | 1) => "odd",
            _ => return,
        };
        let Some(base) = node.receiver().and_then(modulo_base) else {
            return;
        };
        cx.add(node, format!("Replace with `Integer#{method}?`."), |fix| {
            let source = base.source();
            let is_operation =
                base.is(Kind::Send) && base.is_operator_method() && !base.is_method("[]");
            fix.replace(
                node,
                if is_operation {
                    format!("({source}).{method}?")
                } else {
                    format!("{source}.{method}?")
                },
            );
        });
    }
}
