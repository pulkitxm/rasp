use rustc_hash::FxHashMap;

use super::exploration::{is_test_class, test_cases};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(DuplicateTestRun::default()),
    ..CopDef::new("Minitest/DuplicateTestRun")
};

#[derive(Default)]
struct DuplicateTestRun<'a> {
    has_tests: FxHashMap<u32, bool>,
    classes: FxHashMap<u32, FxHashMap<Node<'a>, Node<'a>>>,
}

fn classes_by_name(scope: Node<'_>) -> FxHashMap<Node<'_>, Node<'_>> {
    let mut classes = FxHashMap::default();
    for class in scope.child_nodes().filter(|child| child.is(Kind::Class)) {
        if let Some(name) = class.node(0) {
            classes.entry(name).or_insert(class);
        }
    }
    classes
}

impl<'a> DuplicateTestRun<'a> {
    fn has_tests(&mut self, class: Node<'a>) -> bool {
        *self
            .has_tests
            .entry(class.id())
            .or_insert_with(|| !test_cases(class).is_empty())
    }

    fn parent_class(&mut self, class: Node<'a>) -> Option<Node<'a>> {
        let scope = class.parent()?;
        let classes = self.classes.entry(scope.id());
        let classes = classes.or_insert_with(|| classes_by_name(scope));
        classes.get(&class.node(1)?).copied()
    }
}

impl<'a> Cop<'a> for DuplicateTestRun<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_test_class(node)
            && self.has_tests(node)
            && let Some(parent) = self.parent_class(node)
            && self.has_tests(parent)
        {
            let message =
                "Subclasses with test methods causes the parent' tests to run them twice.";
            cx.offense(node, message);
        }
    }
}
