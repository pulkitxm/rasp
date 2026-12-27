use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::cops::rspec::language::Language;
use crate::kind::Kind;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(ExampleWithoutDescription),
    ..CopDef::new("RSpec/ExampleWithoutDescription")
};

struct ExampleWithoutDescription;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !Language::of(cx).is_example(node) {
        return None;
    }
    let call = node.send_node()?;
    if call.has_arguments() {
        let description = only_argument(call).filter(|text| text.is(Kind::Str))?;
        if str_text(description).is_empty() {
            let message = "Omit the argument when you want to have auto-generated description.";
            cx.offense(description, message);
        }
        return None;
    }
    let is_multiline = node.is_multiline();
    let is_disallowed =
        cx.is_style("disallow") || (cx.is_style("single_line_only") && is_multiline);
    if is_disallowed && !(call.is_method("specify") && is_multiline) {
        cx.offense(call, "Add a description.");
    }
    Some(())
}

impl<'a> Cop<'a> for ExampleWithoutDescription {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
