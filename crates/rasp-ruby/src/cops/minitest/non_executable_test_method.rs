use std::cell::OnceCell;
use std::collections::HashMap;

use super::exploration::{is_test_class, is_test_method};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def],
    make: |_| Box::new(NonExecutableTestMethod::default()),
    ..CopDef::new("Minitest/NonExecutableTestMethod")
};

const MESSAGE: &str = "Test method should be defined inside a test class to ensure execution.";

#[derive(Default)]
struct NonExecutableTestMethod {
    has_test_class: OnceCell<bool>,
    scopes: HashMap<u32, bool>,
}

fn is_possible_test_class(class: Node<'_>) -> bool {
    let parent = class.node(1).map(Node::source);
    is_test_class(class) && parent.is_some_and(|parent| parent.contains("Test"))
}

impl NonExecutableTestMethod {
    fn has_test_class(&self, root: Option<Node<'_>>) -> bool {
        *self.has_test_class.get_or_init(|| {
            let mut classes = root
                .into_iter()
                .flat_map(|root| root.descendants_of(&[Kind::Class]));
            classes.any(is_test_class)
        })
    }

    fn is_beside_test_class(&mut self, node: Node<'_>) -> bool {
        node.parent().is_some_and(|scope| {
            *self.scopes.entry(scope.id()).or_insert_with(|| {
                let mut classes = scope.child_nodes().filter(|child| child.is(Kind::Class));
                classes.any(is_possible_test_class)
            })
        })
    }
}

impl<'a> Cop<'a> for NonExecutableTestMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_inside = |node: Node<'_>| {
            let mut scopes = node.ancestors().filter(|scope| scope.is(Kind::Class));
            scopes.any(is_test_class)
        };
        if is_test_method(node)
            && self.has_test_class(cx.root)
            && self.is_beside_test_class(node)
            && !is_inside(node)
        {
            cx.offense(node, MESSAGE);
        }
    }
}
