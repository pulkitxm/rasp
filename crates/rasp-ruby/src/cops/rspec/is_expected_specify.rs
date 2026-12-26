use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["specify"],
    autocorrect: true,
    make: |_| Box::new(IsExpectedSpecify),
    ..CopDef::new("RSpec/IsExpectedSpecify")
};

struct IsExpectedSpecify;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let block = node
        .block_node()
        .filter(|block| block.is(Kind::Block) && block.is_single_line())?;
    let body = block
        .body()
        .filter(|body| body.is(Kind::Send) && !node.has_arguments())?;
    let actual = body.receiver().filter(|actual| actual.is(Kind::Send))?;
    if actual.is_method_in(&["is_expected", "are_expected"]) && !actual.has_arguments() {
        let selector = node.loc_selector()?;
        let message = "Use `it` instead of `specify`.";
        cx.add(selector, message, |fix| fix.replace(selector, "it"));
    }
    Some(())
}

impl<'a> Cop<'a> for IsExpectedSpecify {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
