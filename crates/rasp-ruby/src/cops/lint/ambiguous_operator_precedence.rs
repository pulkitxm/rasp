use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::And],
    methods: &[
        "**", "*", "/", "%", "+", "-", "<<", ">>", "&", "|", "^", "&&", "||",
    ],
    autocorrect: true,
    incompatible: &["Style/LineEndConcatenation"],
    make: |_| Box::new(AmbiguousOperatorPrecedence),
    ..CopDef::new("Lint/AmbiguousOperatorPrecedence")
};

struct AmbiguousOperatorPrecedence;

const MSG: &str = "Wrap expressions with varying precedence with parentheses to avoid ambiguity.";
const PRECEDENCE: [&[&str]; 8] = [
    &["**"],
    &["*", "/", "%"],
    &["+", "-"],
    &["<<", ">>"],
    &["&"],
    &["|", "^"],
    &["&&"],
    &["||"],
];

fn precedence(node: Node<'_>) -> Option<usize> {
    let operator = match node.kind() {
        Kind::Send => node.method_name(),
        kind if kind.is_operator_keyword() => node.operator_text(),
        _ => return None,
    };
    PRECEDENCE
        .iter()
        .position(|operators| operators.contains(&operator))
}

fn is_ambiguous(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if node.is(Kind::And) {
        return parent.is(Kind::Or);
    }
    !node.is_parenthesized()
        && node.loc_dot().is_none()
        && precedence(node)
            .zip(precedence(parent))
            .is_some_and(|(inner, outer)| outer > inner)
}

impl<'a> Cop<'a> for AmbiguousOperatorPrecedence {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_ambiguous(node) {
            cx.add(node, MSG, |fix| fix.wrap(node, "(", ")"));
        }
    }
}
