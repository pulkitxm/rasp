use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    make: |_| Box::new(ConstantName),
    ..CopDef::new("Naming/ConstantName")
};

crate::regexes! {
    SNAKE_CASE = r"^[[:digit:][:upper:]_]+$";
}

struct ConstantName;

fn is_literal_or_wrapped(node: Node<'_>) -> bool {
    node.is_literal()
        || (node.is(Kind::Begin)
            && node.child_count() == 1
            && node.node(0).is_some_and(Node::is_literal))
}

fn is_class_or_struct_new(node: Node<'_>) -> bool {
    node.is_method("new")
        && node
            .receiver()
            .is_some_and(|r| r.is(Kind::Const) && matches!(r.short_name(), "Class" | "Struct"))
}

fn is_allowed_value(value: Node<'_>) -> bool {
    match value.kind() {
        Kind::Block | Kind::Const | Kind::Casgn => true,
        Kind::Send => {
            !value.receiver().is_some_and(is_literal_or_wrapped) || is_class_or_struct_new(value)
        }
        Kind::If => value
            .branches()
            .into_iter()
            .flatten()
            .any(|branch| branch.is(Kind::Const)),
        _ => false,
    }
}

impl<'a> Cop<'a> for ConstantName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let value = match node.parent().filter(|parent| parent.is(Kind::OrAsgn)) {
            Some(parent) => parent.expression(),
            None => node.expression(),
        };
        if !value.is_some_and(is_allowed_value)
            && !SNAKE_CASE.is_match(node.short_name())
            && let Some(name) = node.loc_name()
        {
            cx.offense(name, "Use SCREAMING_SNAKE_CASE for constants.");
        }
    }
}
