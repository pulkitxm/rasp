use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::map_conversion::{conversion_range, mapping_call};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["to_set"],
    autocorrect: true,
    make: |_| Box::new(MapToSet),
    ..CopDef::new("Style/MapToSet")
};

struct MapToSet;

impl<'a> Cop<'a> for MapToSet {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(selector) = mapping_call(node).and_then(Node::loc_selector) else {
            return;
        };
        let Some(conversion) = conversion_range(node) else {
            return;
        };
        let message = format!(
            "Pass a block to `to_set` instead of calling `{}.to_set`.",
            selector.source()
        );
        cx.add(selector, message, |fix| {
            fix.remove(conversion);
            fix.replace(selector, "to_set");
        });
    }
}
