use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_element::inspect_element;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["intersect?"],
    autocorrect: true,
    make: |_| Box::new(ArrayIntersectWithSingleElement),
    ..CopDef::new("Style/ArrayIntersectWithSingleElement")
};

struct ArrayIntersectWithSingleElement;

impl<'a> Cop<'a> for ArrayIntersectWithSingleElement {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let array = node.first_argument().filter(|array| {
            node.child_count() == 3 && array.is(Kind::Array) && array.child_count() == 1
        });
        let (Some(array), Some(selector)) = (array, node.loc_selector()) else {
            return;
        };
        let Some(element) = array.node(0).filter(|e| !e.is(Kind::Splat)) else {
            return;
        };
        cx.add(
            node.range().with_begin(selector.begin_pos()),
            "Use `include?(element)` instead of `intersect?([element])`.",
            |fix| {
                fix.replace(selector, "include?");
                if !array.is_percent_literal() {
                    fix.replace(array, element.source());
                } else if let Some(literal) = inspect_element(element) {
                    fix.replace(array, literal);
                } else {
                    cx.abort();
                }
            },
        );
    }
}
