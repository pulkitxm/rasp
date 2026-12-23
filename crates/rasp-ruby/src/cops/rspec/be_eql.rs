use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["to"],
    autocorrect: true,
    make: |_| Box::new(BeEql),
    ..CopDef::new("RSpec/BeEql")
};

struct BeEql;

const IDENTICAL: &[Kind] = &[
    Kind::True,
    Kind::False,
    Kind::Int,
    Kind::Float,
    Kind::Sym,
    Kind::Nil,
];

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let matcher = only_argument(node).filter(|matcher| is_own(*matcher, &["eql"]))?;
    if only_argument(matcher)?.is_any(IDENTICAL) {
        let selector = matcher.loc_selector()?;
        cx.add(selector, "Prefer `be` over `eql`.", |fix| {
            fix.replace(selector, "be")
        });
    }
    Some(())
}

impl<'a> Cop<'a> for BeEql {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
