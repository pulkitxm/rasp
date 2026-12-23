use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::is_rspec;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["describe"],
    make: |_| Box::new(DescribeSymbol),
    ..CopDef::new("RSpec/DescribeSymbol")
};

struct DescribeSymbol;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let described = node.first_argument().filter(|name| name.is(Kind::Sym))?;
    if is_rspec(node.receiver()) {
        cx.offense(described, "Avoid describing symbols.");
    }
    Some(())
}

impl<'a> Cop<'a> for DescribeSymbol {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
