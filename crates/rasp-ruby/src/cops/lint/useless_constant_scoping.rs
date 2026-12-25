use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    make: |_| Box::<UselessConstantScoping<'_>>::default(),
    ..CopDef::new("Lint/UselessConstantScoping")
};

#[derive(Default)]
struct Siblings<'a> {
    is_after_private: Vec<bool>,
    private: HashMap<&'a str, usize>,
}

#[derive(Default)]
struct UselessConstantScoping<'a> {
    siblings: HashMap<u32, Siblings<'a>>,
}

const MSG: &str = "Useless `private` access modifier for constant scope.";

fn name(argument: Node<'_>) -> Option<&str> {
    match argument.kind() {
        Kind::Sym => argument.sym(0),
        Kind::Str => argument.str_value(),
        _ => None,
    }
}

impl<'a> Siblings<'a> {
    fn new(parent: Node<'a>) -> Self {
        let mut siblings = Self::default();
        let mut is_private = false;
        for (index, child) in parent.children().enumerate() {
            siblings.is_after_private.push(is_private);
            let Some(node) = child.node() else {
                continue;
            };
            if node.is_bare_access_modifier() {
                is_private = node.is_command("private");
            }
            if node.is(Kind::Send) && node.is_command("private_constant") {
                let names = node.arguments().into_iter().filter_map(name);
                siblings.private.extend(names.map(|name| (name, index)));
            }
        }
        siblings
    }

    fn is_scoped_in_vain(&self, node: Node<'a>, index: usize) -> bool {
        let is_private_constant = || {
            let last = self.private.get(node.short_name());
            last.is_some_and(|last| *last > index)
        };
        self.is_after_private.get(index) == Some(&true) && !is_private_constant()
    }
}

impl<'a> Cop<'a> for UselessConstantScoping<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((parent, index)) = node.parent().zip(node.sibling_index()) else {
            return;
        };
        let siblings = self.siblings.entry(parent.id());
        let siblings = siblings.or_insert_with(|| Siblings::new(parent));
        if siblings.is_scoped_in_vain(node, index)
            && !node.expression().is_some_and(Node::is_class_constructor)
        {
            cx.offense(node, MSG);
        }
    }
}
