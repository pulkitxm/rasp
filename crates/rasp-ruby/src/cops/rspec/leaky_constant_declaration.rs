use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn, Kind::Class, Kind::Module],
    make: |_| Box::new(LeakyConstantDeclaration),
    ..CopDef::new("RSpec/LeakyConstantDeclaration")
};

struct LeakyConstantDeclaration;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let (outer, message) = match node.kind() {
        Kind::Class => (
            node.node(0)?.namespace(),
            "Stub class constant instead of declaring explicitly.",
        ),
        Kind::Module => (
            node.node(0)?.namespace(),
            "Stub module constant instead of declaring explicitly.",
        ),
        _ => (
            node.node(0),
            "Stub constant instead of declaring explicitly.",
        ),
    };
    let language = Language::of(cx);
    let is_leaking = outer.is_none()
        && node
            .ancestors()
            .any(|block| block.is(Kind::Block) && language.is_spec_group(block));
    if is_leaking {
        cx.offense(node, message);
    }
    Some(())
}

impl<'a> Cop<'a> for LeakyConstantDeclaration {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
