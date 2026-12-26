use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::is_inside_example;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    make: |_| Box::new(SkipBlockInsideExample),
    ..CopDef::new("RSpec/SkipBlockInsideExample")
};

struct SkipBlockInsideExample;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if node.is_method("skip") && is_inside_example(Language::of(cx), node) {
        cx.offense(node, "Don't pass a block to `skip` inside examples.");
    }
}

impl<'a> Cop<'a> for SkipBlockInsideExample {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
