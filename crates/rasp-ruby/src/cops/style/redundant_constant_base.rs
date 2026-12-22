use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Cbase],
    autocorrect: true,
    make: |_| Box::new(RedundantConstantBase),
    ..CopDef::new("Style/RedundantConstantBase")
};

struct RedundantConstantBase;

fn is_in_superclass<'a>(node: Node<'a>, class: Node<'a>) -> bool {
    class.is(Kind::Class)
        && class
            .node(1)
            .is_some_and(|superclass| superclass.descendants().any(|n| n.same(node)))
}

impl<'a> Cop<'a> for RedundantConstantBase {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_nested = node
            .ancestors()
            .filter(|ancestor| ancestor.is_any(&[Kind::Class, Kind::Module]))
            .any(|ancestor| !is_in_superclass(node, ancestor));
        if !is_nested && !cx.all.cop_enabled("Lint/ConstantResolution") {
            cx.add(node, "Remove redundant `::`.", |fix| fix.remove(node));
        }
    }
}
