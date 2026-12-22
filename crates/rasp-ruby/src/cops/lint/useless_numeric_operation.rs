use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::OpAsgn],
    methods: &["+", "-", "*", "/", "**"],
    autocorrect: true,
    make: |_| Box::new(UselessNumericOperation),
    ..CopDef::new("Lint/UselessNumericOperation")
};

struct UselessNumericOperation;

const MSG: &str = "Do not apply inconsequential numeric operations to variables.";

fn is_plain_value(node: Node<'_>) -> bool {
    node.kind().is_variable()
        || node.is(Kind::Const)
        || (node.is(Kind::Send) && node.child_count() == 2 && node.receiver().is_none())
}

fn is_useless(operation: &str, number: Node<'_>) -> bool {
    match number.child(0).int().filter(|_| number.is(Kind::Int)) {
        Some(0) => matches!(operation, "+" | "-"),
        Some(1) => matches!(operation, "*" | "/" | "**"),
        _ => false,
    }
}

fn replacement(node: Node<'_>) -> Option<String> {
    let target = node.node(0)?;
    if node.child_count() != 3 || !is_useless(node.sym(1)?, node.node(2)?) {
        return None;
    }
    let source = target.source();
    if node.is(Kind::OpAsgn) {
        target
            .is_any(&[
                Kind::Lvasgn,
                Kind::Ivasgn,
                Kind::Cvasgn,
                Kind::Gvasgn,
                Kind::Casgn,
            ])
            .then(|| format!("{source} = {source}"))
    } else {
        is_plain_value(target).then(|| source.to_owned())
    }
}

fn is_unsafe_to_replace<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.is_multiline()
        && cx
            .tokens_within(node)
            .iter()
            .any(|token| token.is_comment() || token.is("tSTRING_END"))
}

impl<'a> Cop<'a> for UselessNumericOperation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(replacement) = replacement(node) {
            cx.add(node, MSG, |fix| {
                if !is_unsafe_to_replace(cx, node) {
                    fix.replace(node, &replacement);
                }
            });
        }
    }
}
