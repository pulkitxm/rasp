use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["send", "__send__"],
    make: |_| Box::new(RemoveConst),
    ..CopDef::new("RSpec/RemoveConst")
};

struct RemoveConst;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if let [method, _] = node.arguments()[..]
        && method.is(Kind::Sym)
        && method.sym(0) == Some("remove_const")
    {
        let message = "Do not use remove_const in specs. Consider using e.g. `stub_const`.";
        cx.offense(node, message);
    }
}

impl<'a> Cop<'a> for RemoveConst {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
