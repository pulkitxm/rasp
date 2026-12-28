use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["contain_exactly"],
    autocorrect: true,
    make: |_| Box::new(ContainExactly),
    ..CopDef::new("RSpec/ContainExactly")
};

struct ContainExactly;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let array = only_argument(node)
        .filter(|splat| splat.is(Kind::Splat))?
        .node(0)?;
    let message = "Prefer `match_array` when matching array values.";
    cx.add(node, message, |fix| {
        fix.replace(node, format!("match_array({})", array.source()));
    });
    Some(())
}

impl<'a> Cop<'a> for ContainExactly {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
