use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::{EXAMPLE_GROUPS, EXAMPLES, INCLUDED_EXAMPLES, Language};
use crate::cops::rspec::move_node::move_before;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    incompatible: &["RSpec/ScatteredLet"],
    make: |_| Box::new(LetBeforeExamples),
    ..CopDef::new("RSpec/LetBeforeExamples")
};

struct LetBeforeExamples;

fn is_example_or_group(language: &Language, node: Node<'_>) -> bool {
    match node.send_node() {
        Some(call) => {
            node.is(Kind::Block) && language.is_own_call(call, EXAMPLE_GROUPS.or(EXAMPLES))
        }
        None => language.is_own_call(node, INCLUDED_EXAMPLES),
    }
}

fn includes_examples(node: Node<'_>) -> bool {
    let call = node.send_node().filter(|_| node.is(Kind::Block));
    is_own(call.unwrap_or(node), &["include_examples"])
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_example_group(node) {
        return None;
    }
    let body = node.body().filter(|body| body.is(Kind::Begin))?;
    let mut siblings = body.child_nodes();
    let first_example = siblings.find(|child| is_example_or_group(language, *child))?;
    let is_movable = !body.child_nodes().any(includes_examples);
    for declaration in siblings.filter(|child| language.is_let(*child)) {
        let message = "Move `let` before the examples in the group.";
        cx.add(declaration, message, |fix| {
            if is_movable {
                move_before(cx, fix, declaration, first_example);
            }
        });
    }
    Some(())
}

impl<'a> Cop<'a> for LetBeforeExamples {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
