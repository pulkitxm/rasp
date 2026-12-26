use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: RUNNERS,
    make: |_| Box::new(Be),
    ..CopDef::new("RSpec/Be")
};

struct Be;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let matcher = only_argument(node).filter(|matcher| is_own(*matcher, &["be"]))?;
    if !matcher.has_arguments() {
        cx.offense(
            matcher.loc_selector()?,
            "Don't use `be` without an argument.",
        );
    }
    Some(())
}

impl<'a> Cop<'a> for Be {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
