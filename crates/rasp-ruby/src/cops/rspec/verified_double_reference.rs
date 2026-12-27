use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "class_double",
        "class_spy",
        "instance_double",
        "instance_spy",
        "mock_model",
        "object_double",
        "object_spy",
        "stub_model",
    ],
    autocorrect: true,
    make: |_| Box::new(VerifiedDoubleReference),
    ..CopDef::new("RSpec/VerifiedDoubleReference")
};

struct VerifiedDoubleReference;

crate::regexes! {
    CONSTANT = r"\A(?:::)?[[:upper:]][[:word:]]*(?:::[[:upper:]][[:word:]]*)*\z";
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let class = node
        .first_argument()
        .filter(|class| node.receiver().is_none() && class.is(Kind::Str))?;
    let message = "Use a constant class reference for verified doubles. \
                   String references are not verifying unless the class is loaded.";
    let name = str_text(class);
    cx.add(class, message, |fix| {
        if CONSTANT.is_match(&name) {
            fix.replace(class, &name);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for VerifiedDoubleReference {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
