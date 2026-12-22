use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Class],
    methods: &["new"],
    autocorrect: true,
    make: |_| Box::new(InheritException),
    ..CopDef::new("Lint/InheritException")
};

struct InheritException;

fn is_exception(node: Node<'_>) -> bool {
    node.const_name().as_deref() == Some("Exception")
}

fn inherits_sibling_exception(class: Node<'_>, parent: Node<'_>) -> bool {
    !parent.is_absolute_const()
        && class
            .left_siblings()
            .into_iter()
            .filter_map(|sibling| sibling.node())
            .filter(|sibling| sibling.is_any(&[Kind::Class, Kind::Module, Kind::Sclass]))
            .filter_map(|sibling| sibling.node(0))
            .any(is_exception)
}

fn class_new_parent(node: Node<'_>) -> Option<Node<'_>> {
    let class = node.receiver()?;
    let parent = node.node(2)?;
    (node.child_count() == 3
        && class.is_global_const("Class")
        && parent.is(Kind::Const)
        && parent.namespace().is_none_or(|space| space.is(Kind::Cbase)))
    .then_some(parent)
}

impl<'a> Cop<'a> for InheritException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let parent = if node.is(Kind::Class) {
            node.node(1).filter(|parent| {
                is_exception(*parent) && !inherits_sibling_exception(node, *parent)
            })
        } else {
            class_new_parent(node).filter(|parent| is_exception(*parent))
        };
        let Some(parent) = parent else {
            return;
        };
        let prefer = if cx.is_style("runtime_error") {
            "RuntimeError"
        } else {
            "StandardError"
        };
        let message = format!("Inherit from `{prefer}` instead of `Exception`.");
        cx.add(parent, message, |fix| fix.replace(parent, prefer));
    }
}
