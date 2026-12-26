use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::subjects::NearestSubject;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["is_expected", "should", "should_not"],
    make: |_| Box::new(ImplicitBlockExpectation(NearestSubject::new(true))),
    ..CopDef::new("RSpec/ImplicitBlockExpectation")
};

struct ImplicitBlockExpectation<'a>(NearestSubject<'a>);

fn is_lambda(block: Node<'_>) -> bool {
    let Some(call) = block
        .send_node()
        .filter(|call| block.is(Kind::Block) && !call.has_arguments())
    else {
        return false;
    };
    let is_new_proc = call.is(Kind::Send)
        && call.is_method("new")
        && call.receiver().is_some_and(|class| {
            class.is(Kind::Const) && class.namespace().is_none() && class.short_name() == "Proc"
        });
    is_new_proc || is_own(call, &["proc", "lambda"])
}

impl<'a> Cop<'a> for ImplicitBlockExpectation<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_none()
            && let Some(subject) = self.0.of(Language::of(cx), node)
            && subject.body().is_some_and(is_lambda)
        {
            cx.offense(node, "Avoid implicit block expectations.");
        }
    }
}
