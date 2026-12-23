use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["eq"],
    autocorrect: true,
    make: |_| Box::new(BeEq),
    ..CopDef::new("RSpec/BeEq")
};

struct BeEq;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expected = only_argument(node).filter(|_| node.receiver().is_none())?;
    if expected.is_any(&[Kind::True, Kind::False, Kind::Nil]) {
        let selector = node.loc_selector()?;
        cx.add(selector, "Prefer `be` over `eq`.", |fix| {
            fix.replace(selector, "be")
        });
    }
    Some(())
}

impl<'a> Cop<'a> for BeEq {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
