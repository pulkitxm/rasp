use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{
    EXAMPLES, HELPERS, HOOKS, INCLUDED_CONTEXTS, INCLUDED_EXAMPLES, Language, Roles,
    SHARED_CONTEXTS, SHARED_EXAMPLES, SHARED_GROUPS, SUBJECTS,
};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(SharedContext),
    ..CopDef::new("RSpec/SharedContext")
};

struct SharedContext;

const CONTEXT: Roles = SUBJECTS.or(HELPERS).or(INCLUDED_CONTEXTS).or(HOOKS);

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    let call = node
        .send_node()
        .filter(|call| language.is_rspec_call(*call, SHARED_GROUPS))?;
    let has = |roles| {
        node.each_node()
            .any(|inner| language.is_own_call(inner, roles))
    };
    let (has_examples, has_context) = (has(INCLUDED_EXAMPLES.or(EXAMPLES)), has(CONTEXT));
    let selector = call.loc_selector()?;
    let is_strict = cx.config.truthy("Strict");
    let is_context = language.has(call.method_name(), SHARED_CONTEXTS);
    if is_context && has_examples && (is_strict || !has_context) {
        let message = if is_strict {
            "Use `shared_examples` when you define examples."
        } else {
            "Use `shared_examples` when you don't define context."
        };
        cx.add(call, message, |fix| {
            if !has_context {
                fix.replace(selector, "shared_examples");
            }
        });
    }
    if language.has(call.method_name(), SHARED_EXAMPLES) && has_context && !has_examples {
        let message = "Use `shared_context` when you don't define examples.";
        cx.add(call, message, |fix| fix.replace(selector, "shared_context"));
    }
    Some(())
}

impl<'a> Cop<'a> for SharedContext {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
