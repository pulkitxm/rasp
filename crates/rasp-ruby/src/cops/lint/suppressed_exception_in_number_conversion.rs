use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Rescue],
    min_ruby: 26,
    autocorrect: true,
    make: |_| Box::new(SuppressedExceptionInNumberConversion),
    ..CopDef::new("Lint/SuppressedExceptionInNumberConversion")
};

struct SuppressedExceptionInNumberConversion;

const EXPECTED: &[&str] = &[
    "ArgumentError",
    "TypeError",
    "::ArgumentError",
    "::TypeError",
];

fn is_conversion(node: Node<'_>) -> bool {
    let arguments = node.child_count().saturating_sub(2);
    let is_kernel = node
        .receiver()
        .is_none_or(|receiver| receiver.is_global_const("Kernel"));
    node.is_call()
        && is_kernel
        && match node.method_name() {
            "Integer" | "BigDecimal" | "Complex" | "Rational" => matches!(arguments, 1 | 2),
            "Float" => arguments == 1,
            _ => false,
        }
}

fn has_exception_argument(node: Node<'_>) -> bool {
    node.arguments()
        .into_iter()
        .filter(|argument| argument.is(Kind::Hash))
        .flat_map(Node::pairs)
        .filter_map(Node::key)
        .any(|key| key.is(Kind::Sym) && key.sym(0) == Some("exception"))
}

fn replaceable<'a>(node: Node<'a>) -> Option<(Node<'a>, Node<'a>)> {
    let method = node.node(0).filter(|body| is_conversion(*body))?;
    let resbody = node
        .node(1)
        .filter(|_| node.child_count() == 3 && node.child(2).is_none())
        .filter(|resbody| resbody.child(1).is_none())?;
    let returns_nil = resbody.node(2).is_some_and(|body| body.is(Kind::Nil));
    let block = node
        .parent()
        .filter(|parent| parent.is(Kind::Kwbegin) && parent.child_count() == 1)
        .filter(|_| returns_nil || resbody.child(2).is_none());
    if let Some(block) = block {
        resbody
            .exceptions()
            .iter()
            .all(|class| EXPECTED.contains(&class.source()))
            .then_some((block, method))
    } else {
        (returns_nil && resbody.child(0).is_none()).then_some((node, method))
    }
}

impl<'a> Cop<'a> for SuppressedExceptionInNumberConversion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((node, method)) = replaceable(node) else {
            return;
        };
        if has_exception_argument(method) {
            return;
        }
        let arguments: String = method
            .arguments()
            .into_iter()
            .map(|argument| format!("{}, ", argument.source()))
            .collect();
        let receiver = method.receiver().map_or_else(String::new, |receiver| {
            let dot = method.loc_dot().map_or("", |dot| dot.source());
            format!("{}{dot}", receiver.source())
        });
        let preferred = format!(
            "{receiver}{}({arguments}exception: false)",
            method.method_name()
        );
        cx.add(node, format!("Use `{preferred}` instead."), |fix| {
            fix.replace(node, &preferred);
        });
    }
}
