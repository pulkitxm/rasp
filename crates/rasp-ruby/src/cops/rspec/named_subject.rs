use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::{Language, SHARED_EXAMPLES};
use crate::cops::rspec::subjects::NearestSubject;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(NamedSubject(NearestSubject::new(false))),
    ..CopDef::new("RSpec/NamedSubject")
};

struct NamedSubject<'a>(NearestSubject<'a>);

fn is_in_shared_examples(language: &Language, node: Node<'_>) -> bool {
    node.ancestors().any(|outer| {
        outer.is(Kind::Block)
            && outer
                .send_node()
                .is_some_and(|call| language.is_rspec_call(call, SHARED_EXAMPLES))
    })
}

impl<'a> NamedSubject<'a> {
    fn is_named(&mut self, language: &Language, usage: Node<'a>) -> bool {
        self.0
            .of(language, usage)
            .and_then(Node::send_node)
            .is_some_and(Node::has_arguments)
    }
}

impl<'a> Cop<'a> for NamedSubject<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let language = Language::of(cx);
        if !(language.is_example(node) || language.is_hook(node)) {
            return;
        }
        if cx.config.truthy("IgnoreSharedExamples") && is_in_shared_examples(language, node) {
            return;
        }
        for usage in node.each_node() {
            if is_own(usage, &["subject"])
                && !usage.has_arguments()
                && (cx.is_style("always")
                    || (cx.is_style("named_only") && self.is_named(language, usage)))
                && let Some(selector) = usage.loc_selector()
            {
                let message = "Name your test subject if you need to reference it explicitly.";
                cx.offense(selector, message);
            }
        }
    }
}
