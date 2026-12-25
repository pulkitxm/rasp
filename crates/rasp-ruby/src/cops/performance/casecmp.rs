use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "eql?", "!="],
    autocorrect: true,
    make: |_| Box::new(Casecmp),
    ..CopDef::new("Performance/Casecmp")
};

crate::patterns! {
    LEFT = r"(send (send _ {:downcase :upcase}) _ {str (send _ {:downcase :upcase} ...) (begin str)})";
    RIGHT = r"(send {str (send _ {:downcase :upcase} ...) (begin str)} _ (send _ {:downcase :upcase}))";
    BOTH = r"(send (send _ {:downcase :upcase}) _ (send _ {:downcase :upcase}))";
}

struct Casecmp;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let (left, right) = (node.receiver()?, node.first_argument()?);
    let (changed, other) = if BOTH.matches(node) {
        (left, right.receiver()?)
    } else if LEFT.matches(node) {
        (left, right)
    } else if RIGHT.matches(node) {
        (right, left)
    } else {
        return None;
    };
    let bang = if node.is_method("!=") { "!" } else { "" };
    let (variable, text) = (changed.receiver()?.source(), other.source());
    let better = if other.is(Kind::Send) || !other.is_parenthesized() {
        format!("{bang}{variable}.casecmp({text}).zero?")
    } else {
        format!("{bang}{variable}.casecmp{text}.zero?")
    };
    cx.add(
        node,
        format!("Use `{better}` instead of `{}`.", node.source()),
        |fix| fix.replace(node, &better),
    );
    Some(())
}

impl<'a> Cop<'a> for Casecmp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
