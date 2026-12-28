use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::cops::rspec::language::{EXAMPLE_GROUPS, EXAMPLES, Language};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(UndescriptiveLiteralsDescription),
    ..CopDef::new("RSpec/UndescriptiveLiteralsDescription")
};

struct UndescriptiveLiteralsDescription;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node
        .send_node()
        .filter(|call| Language::of(cx).is_rspec_call(*call, EXAMPLE_GROUPS.or(EXAMPLES)))?;
    let description = only_argument(call)?;
    if description.is_any(&[Kind::Xstr, Kind::Int, Kind::Regexp]) {
        cx.offense(description, "Description should be descriptive.");
    }
    Some(())
}

impl<'a> Cop<'a> for UndescriptiveLiteralsDescription {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
