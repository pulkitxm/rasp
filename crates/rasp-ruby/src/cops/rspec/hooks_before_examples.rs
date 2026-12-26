use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{EXAMPLE_GROUPS, EXAMPLES, INCLUDED_EXAMPLES, Language};
use crate::cops::rspec::move_node::move_before;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(HooksBeforeExamples),
    ..CopDef::new("RSpec/HooksBeforeExamples")
};

struct HooksBeforeExamples;

fn is_example_or_group(language: &Language, node: Node<'_>) -> bool {
    let Some(call) = node.send_node() else {
        return language.is_own_call(node, INCLUDED_EXAMPLES);
    };
    language.is_rspec_call(call, EXAMPLE_GROUPS) || language.is_own_call(call, EXAMPLES)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_example_group(node) {
        return None;
    }
    let body = node.body().filter(|body| body.is(Kind::Begin))?;
    let mut siblings = body.child_nodes();
    let first_example = siblings.find(|child| is_example_or_group(language, *child))?;
    for hook in siblings.filter(|child| language.is_hook(*child)) {
        let message = format!(
            "Move `{}` above the examples in the group.",
            hook.method_name()
        );
        cx.add(hook, message, |fix| {
            move_before(cx, fix, hook, first_example)
        });
    }
    Some(())
}

impl<'a> Cop<'a> for HooksBeforeExamples {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
