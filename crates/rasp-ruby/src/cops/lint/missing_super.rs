use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |_| Box::new(MissingSuper),
    ..CopDef::new("Lint/MissingSuper")
};

struct MissingSuper;

const CONSTRUCTOR_MSG: &str = "Call `super` to initialize state of the parent class.";
const CALLBACK_MSG: &str = "Call `super` to invoke callback defined in the parent class.";
const CALLBACKS: &[&str] = &[
    "inherited",
    "method_added",
    "method_removed",
    "method_undefined",
    "singleton_method_added",
    "singleton_method_removed",
    "singleton_method_undefined",
];

fn is_callback(node: Node<'_>) -> bool {
    node.is_method_in(CALLBACKS)
        && node
            .ancestor_of(&[Kind::Class, Kind::Sclass, Kind::Module])
            .is_some()
}

fn class_new_parent(block: Node<'_>) -> Option<Node<'_>> {
    let send = block.send_node()?;
    (send.is(Kind::Send)
        && send.child_count() == 3
        && send.is_method("new")
        && send.receiver()?.is_global_const("Class"))
    .then(|| send.node(2))
    .flatten()
}

fn has_stateful_parent(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let block = node.ancestors().find(|ancestor| ancestor.is_any_block());
    let parent = match block {
        Some(block) => class_new_parent(block),
        None => node
            .ancestor_of(&[Kind::Class])
            .and_then(|class| class.node(1)),
    };
    parent.is_some_and(|parent| {
        parent.const_name().is_none_or(|name| {
            !matches!(name.as_str(), "BasicObject" | "Object")
                && !cx.config.strings("AllowedParentClasses").contains(&name)
        })
    })
}

impl<'a> Cop<'a> for MissingSuper {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let message = if node.is(Kind::Def)
            && node.is_method("initialize")
            && has_stateful_parent(cx, node)
        {
            CONSTRUCTOR_MSG
        } else if is_callback(node) {
            CALLBACK_MSG
        } else {
            return;
        };
        if node
            .descendants_of(&[Kind::Super, Kind::Zsuper])
            .next()
            .is_none()
        {
            cx.offense(node, message);
        }
    }
}
