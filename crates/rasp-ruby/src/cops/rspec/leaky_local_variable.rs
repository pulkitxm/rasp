use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{EXAMPLES, INCLUDES, Language};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(LeakyLocalVariable),
    ..CopDef::new("RSpec/LeakyLocalVariable")
};

struct LeakyLocalVariable;

fn is_example_scope(language: &Language, node: Node<'_>) -> bool {
    language.is_subject(node)
        || language.is_let(node)
        || language.is_hook(node)
        || language.is_example(node)
        || language.is_include(node)
}

fn is_in_example_scope(language: &Language, node: Node<'_>) -> bool {
    node.ancestors()
        .any(|outer| is_example_scope(language, outer))
}

fn is_in_spec_group(language: &Language, node: Node<'_>) -> bool {
    node.ancestors()
        .any(|outer| outer.is(Kind::Block) && language.is_spec_group(outer))
}

fn is_only_in_first_argument(inclusion: Node<'_>, variable: Node<'_>) -> bool {
    inclusion.arguments().into_iter().skip(1).all(|argument| {
        argument.is_any(&[Kind::Dstr, Kind::Dsym])
            || argument.each_node().all(|inner| inner != variable)
    })
}

fn is_allowed_reference(language: &Language, reference: Node<'_>) -> bool {
    let mut path = reference;
    for outer in reference.ancestors() {
        let is_argument =
            outer.is(Kind::Send) && !outer.receiver().is_some_and(|own| own.same(path));
        if is_argument
            && (language.has(outer.method_name(), EXAMPLES)
                || (language.is_own_call(outer, INCLUDES)
                    && is_only_in_first_argument(outer, reference)))
        {
            return true;
        }
        path = outer;
    }
    false
}

fn check(cx: &Cx<'_>) {
    let language = Language::of(cx);
    for variable in &cx.variables().all {
        for assignment in &variable.assignments {
            let is_leaking = |reference: &Node<'_>| {
                is_in_spec_group(language, *reference)
                    && is_in_example_scope(language, *reference)
                    && !is_allowed_reference(language, *reference)
            };
            if !is_in_example_scope(language, assignment.node)
                && assignment.references.iter().any(is_leaking)
            {
                let message =
                    "Do not use local variables defined outside of examples inside of them.";
                cx.offense(assignment.node, message);
            }
        }
    }
}

impl<'a> Cop<'a> for LeakyLocalVariable {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
