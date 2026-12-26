use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::hook::hook_scope;
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Gvasgn],
    make: |_| Box::new(ExpectOutput),
    ..CopDef::new("RSpec/ExpectOutput")
};

struct ExpectOutput;

fn is_run_per_example(language: &Language, node: Node<'_>) -> bool {
    for outer in node.ancestors() {
        if language.is_example_group(outer) {
            return false;
        }
        if language.is_example(outer) {
            return true;
        }
        if language.is_hook(outer) {
            return hook_scope(outer) == Some("each");
        }
    }
    false
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let name = node.sym(0)?;
    if !matches!(name, "$stdout" | "$stderr") || !is_run_per_example(Language::of(cx), node) {
        return None;
    }
    let stream = name.trim_start_matches('$');
    let message =
        format!("Use `expect {{ ... }}.to output(...).to_{stream}` instead of mutating {name}.");
    cx.offense(node.loc_name()?, message);
    Some(())
}

impl<'a> Cop<'a> for ExpectOutput {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
