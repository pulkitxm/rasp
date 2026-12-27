use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: RUNNERS,
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(BeEmpty),
    ..CopDef::new("RSpec/BeEmpty")
};

struct BeEmpty;

fn is_empty_array_matcher(node: Node<'_>) -> bool {
    if is_own(node, &["contain_exactly"]) {
        return !node.has_arguments();
    }
    is_own(node, &["match_array"])
        && only_argument(node)
            .is_some_and(|array| array.is(Kind::Array) && array.child_count() == 0)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expect = node
        .receiver()
        .filter(|actual| is_own(*actual, &["expect"]))?;
    only_argument(expect)?;
    let matcher = node
        .first_argument()
        .filter(|matcher| is_empty_array_matcher(*matcher))?;
    if node.arguments().len() <= 2 {
        let message = "Use `be_empty` matchers for checking an empty array.";
        cx.add(matcher, message, |fix| fix.replace(matcher, "be_empty"));
    }
    Some(())
}

impl<'a> Cop<'a> for BeEmpty {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
