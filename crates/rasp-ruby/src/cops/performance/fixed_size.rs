use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["count", "length", "size"],
    make: |_| Box::new(FixedSize),
    ..CopDef::new("Performance/FixedSize")
};

struct FixedSize;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let receiver = node.receiver()?;
    let has = |kind| receiver.child_nodes().any(|child| child.is(kind));
    let is_static = match receiver.kind() {
        Kind::Str | Kind::Sym => true,
        Kind::Array => !has(Kind::Splat),
        Kind::Hash => !has(Kind::Kwsplat),
        _ => false,
    };
    let is_constant = |ancestor: Node<'_>| ancestor.is(Kind::Casgn) || ancestor.is_any_block();
    if is_static
        && node
            .first_argument()
            .is_none_or(|first| first.is(Kind::Str))
        && !node.ancestors().any(is_constant)
    {
        cx.offense(node, "Do not compute the size of statically sized objects.");
    }
    Some(())
}

impl<'a> Cop<'a> for FixedSize {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
