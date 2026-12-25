use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defined],
    make: |_| Box::new(UselessDefined),
    ..CopDef::new("Lint/UselessDefined")
};

struct UselessDefined;

impl<'a> Cop<'a> for UselessDefined {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = match node.first_argument().map(Node::kind) {
            Some(Kind::Str | Kind::Dstr) => "string",
            Some(Kind::Sym | Kind::Dsym) => "symbol",
            _ => return,
        };
        let message =
            format!("Calling `defined?` with a {name} argument will always return a truthy value.");
        cx.offense(node, message);
    }
}
