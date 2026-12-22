use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Send,
        Kind::Def,
        Kind::Block,
    ],
    methods: &["define_method"],
    make: |_| Box::new(TopLevelMethodDefinition),
    ..CopDef::new("Style/TopLevelMethodDefinition")
};

struct TopLevelMethodDefinition;

fn is_at_top_level(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.is(Kind::Begin))
        .unwrap_or(node)
        .is_root()
}

fn is_method_definition(block: Node<'_>) -> bool {
    block.send_node().is_some_and(|call| {
        call.is(Kind::Send) && call.is_method("define_method") && call.child_count() == 3
    })
}

impl<'a> Cop<'a> for TopLevelMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_at_top_level(node) && (!node.is_any_block() || is_method_definition(node)) {
            cx.offense(node, "Do not define methods at the top-level.");
        }
    }
}
