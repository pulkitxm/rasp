use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    make: |_| Box::new(UselessConstantScoping),
    ..CopDef::new("Lint/UselessConstantScoping")
};

struct UselessConstantScoping;

const MSG: &str = "Useless `private` access modifier for constant scope.";

fn is_after_private(node: Node<'_>) -> bool {
    node.left_siblings()
        .into_iter()
        .rev()
        .filter_map(Child::node)
        .find(|sibling| sibling.is_bare_access_modifier())
        .is_some_and(|modifier| modifier.is_command("private"))
}

fn is_name(node: Node<'_>, name: &str) -> bool {
    match node.kind() {
        Kind::Sym => node.sym(0) == Some(name),
        Kind::Str => node.str_value() == Some(name),
        _ => false,
    }
}

fn is_private_constant(node: Node<'_>) -> bool {
    node.right_siblings()
        .into_iter()
        .filter_map(Child::node)
        .filter(|sibling| sibling.is(Kind::Send) && sibling.is_command("private_constant"))
        .flat_map(Node::arguments)
        .any(|argument| is_name(argument, node.short_name()))
}

impl<'a> Cop<'a> for UselessConstantScoping {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_after_private(node)
            && !is_private_constant(node)
            && !node.expression().is_some_and(Node::is_class_constructor)
        {
            cx.offense(node, MSG);
        }
    }
}
