use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    autocorrect: true,
    make: |_| Box::new(RescueType),
    ..CopDef::new("Lint/RescueType")
};

struct RescueType;

fn is_invalid(node: &Node<'_>) -> bool {
    node.is_any(&[
        Kind::Array,
        Kind::Complex,
        Kind::Dstr,
        Kind::False,
        Kind::Float,
        Kind::Hash,
        Kind::Nil,
        Kind::Int,
        Kind::Rational,
        Kind::Str,
        Kind::Sym,
        Kind::True,
    ])
}

fn sources(nodes: Vec<Node<'_>>) -> String {
    let sources: Vec<_> = nodes.into_iter().map(Node::source).collect();
    sources.join(", ")
}

impl<'a> Cop<'a> for RescueType {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(keyword), Some(rescued)) = (node.loc_keyword(), node.node(0)) else {
            return;
        };
        let (invalid, valid): (Vec<_>, Vec<_>) =
            node.exceptions().into_iter().partition(is_invalid);
        if invalid.is_empty() {
            return;
        }
        let message = format!(
            "Rescuing from `{}` will raise a `TypeError` instead of catching the actual exception.",
            sources(invalid)
        );
        cx.add(keyword.join(rescued.range()), message, |fix| {
            let valid = sources(valid);
            let space = if valid.is_empty() { "" } else { " " };
            fix.replace(
                keyword.end().join(rescued.range().end()),
                format!("{space}{valid}"),
            );
        });
    }
}
