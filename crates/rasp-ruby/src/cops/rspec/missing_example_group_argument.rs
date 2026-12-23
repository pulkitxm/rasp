use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(MissingExampleGroupArgument),
    ..CopDef::new("RSpec/MissingExampleGroupArgument")
};

struct MissingExampleGroupArgument;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if Language::of(cx).is_example_group(node) && !node.send_node()?.has_arguments() {
        let message = format!(
            "The first argument to `{}` should not be empty.",
            node.method_name()
        );
        cx.offense(node, message);
    }
    Some(())
}

impl<'a> Cop<'a> for MissingExampleGroupArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
