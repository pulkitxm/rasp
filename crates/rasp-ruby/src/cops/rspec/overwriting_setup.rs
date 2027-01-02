use std::borrow::Cow;

use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::cops::rspec::language::{HELPERS, Language, SUBJECTS};
use crate::cops::rspec::scope::body_statements;
use crate::kind::Kind;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(OverwritingSetup),
    ..CopDef::new("RSpec/OverwritingSetup")
};

struct OverwritingSetup;

fn setup_name<'a>(language: &Language, node: Node<'a>) -> Option<Cow<'a, str>> {
    let call = node
        .send_node()
        .filter(|call| node.is(Kind::Block) && language.is_own_call(*call, HELPERS.or(SUBJECTS)))?;
    if !call.has_arguments() {
        return Some(Cow::Borrowed("subject"));
    }
    let name = only_argument(call)?;
    match name.kind() {
        Kind::Sym => name.sym(0).map(Cow::Borrowed),
        Kind::Str => Some(str_text(name)),
        _ => None,
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example_group_with_body(node) {
        return;
    }
    let mut names = FxHashSet::default();
    for child in body_statements(node) {
        if let Some(name) = setup_name(language, child)
            && !names.insert(name.clone())
        {
            cx.offense(child, format!("`{name}` is already defined."));
        }
    }
}

impl<'a> Cop<'a> for OverwritingSetup {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
