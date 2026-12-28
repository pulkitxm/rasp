use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["before", "after"],
    make: |_| Box::new(BeforeAfterAll),
    ..CopDef::new("RSpec/BeforeAfterAll")
};

struct BeforeAfterAll;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let scope = only_argument(node).filter(|scope| scope.is(Kind::Sym))?;
    if matches!(scope.sym(0)?, "all" | "context") {
        let hook = node.source();
        let message = format!(
            "Beware of using `{hook}` as it may cause state to leak between tests. \
             If you are using `rspec-rails`, and `use_transactional_fixtures` is enabled, \
             then records created in `{hook}` are not automatically rolled back."
        );
        cx.offense(node, message);
    }
    Some(())
}

impl<'a> Cop<'a> for BeforeAfterAll {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
