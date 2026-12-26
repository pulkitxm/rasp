use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: RUNNERS,
    autocorrect: true,
    make: |_| Box::new(EmptyOutput),
    ..CopDef::new("RSpec/EmptyOutput")
};

struct EmptyOutput;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let block = node.receiver().filter(|block| block.is(Kind::Block))?;
    block
        .send_node()
        .filter(|call| is_own(*call, &["expect"]) && !call.has_arguments())?;
    let matcher = only_argument(node).filter(|matcher| matcher.is(Kind::Send))?;
    let output = matcher
        .receiver()
        .filter(|output| is_own(*output, &["output"]))?;
    only_argument(output).filter(|text| text.is(Kind::Str) && str_text(*text).is_empty())?;
    let runner = if node.is_method("to") { "not_to" } else { "to" };
    let selector = node.loc_selector()?;
    let message = format!("Use `{runner}` instead of matching on an empty output.");
    cx.add(output, message, |fix| {
        fix.replace(selector, runner);
        fix.replace(output, "output");
    });
    Some(())
}

impl<'a> Cop<'a> for EmptyOutput {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
