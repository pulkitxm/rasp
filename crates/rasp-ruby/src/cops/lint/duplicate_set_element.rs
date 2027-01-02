use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]", "new", "to_set"],
    autocorrect: true,
    make: |_| Box::new(DuplicateSetElement),
    ..CopDef::new("Lint/DuplicateSetElement")
};

struct DuplicateSetElement;

fn set_elements(node: Node<'_>) -> Option<Vec<Node<'_>>> {
    let receiver = node.receiver()?;
    let array = if node.is_method("to_set") {
        (!node.has_arguments()).then_some(receiver)
    } else if !node.is(Kind::Send)
        || !(receiver.is_global_const("Set") || receiver.is_global_const("SortedSet"))
    {
        None
    } else if node.is_method("[]") {
        return Some(node.arguments());
    } else {
        node.node(2).filter(|_| node.child_count() == 3)
    };
    array
        .filter(|array| array.is(Kind::Array))
        .map(|array| array.child_nodes().collect())
}

impl<'a> Cop<'a> for DuplicateSetElement {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(elements), Some(receiver)) = (set_elements(node), node.receiver()) else {
            return;
        };
        let class_name = receiver.const_name().unwrap_or_else(|| "Set".to_owned());
        let message = format!("Remove the duplicate element in {class_name}.");
        let mut seen = FxHashSet::default();
        for (index, &element) in elements.iter().enumerate() {
            let is_comparable =
                element.is_literal() || element.is(Kind::Const) || element.kind().is_variable();
            if !is_comparable || seen.insert(element) {
                continue;
            }
            let previous = elements[index - 1];
            cx.add(element, message.as_str(), |fix| {
                fix.remove(previous.range().end().join(element.range().end()));
            });
        }
    }
}
