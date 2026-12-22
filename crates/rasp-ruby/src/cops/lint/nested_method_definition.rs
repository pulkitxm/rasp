use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |cx| Box::new(NestedMethodDefinition(AllowedPatterns::new(cx))),
    ..CopDef::new("Lint/NestedMethodDefinition")
};

struct NestedMethodDefinition(AllowedPatterns);

const MSG: &str = "Method definitions must not be nested. Use `lambda` instead.";
const SCOPING_METHODS: &[&str] = &[
    "instance_eval",
    "class_eval",
    "module_eval",
    "instance_exec",
    "class_exec",
    "module_exec",
];

impl NestedMethodDefinition {
    fn is_scope(&self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        if node.is(Kind::Sclass) {
            return true;
        }
        let name = node.method_name();
        node.is_any_block()
            && ((node.is_method_in(SCOPING_METHODS)
                && node.send_node().is_some_and(|send| send.is(Kind::Send)))
                || node.is_class_constructor()
                || is_allowed_method(cx.config, name)
                || self.0.matches(cx, name))
    }
}

fn is_allowed_subject(node: Node<'_>) -> bool {
    node.is(Kind::Defs)
        && node.node(0).is_some_and(|subject| {
            subject.kind().is_variable() || subject.is(Kind::Const) || subject.is_call()
        })
}

impl<'a> Cop<'a> for NestedMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_allowed_subject(node)
            && node.ancestors().any(Node::is_any_def)
            && !node.ancestors().any(|ancestor| self.is_scope(cx, ancestor))
        {
            cx.offense(node, MSG);
        }
    }
}
