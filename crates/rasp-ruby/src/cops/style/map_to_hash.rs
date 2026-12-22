use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::map_conversion::{conversion_range, mapping_call};
use crate::kind::Kind;
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["to_h"],
    min_ruby: 26,
    autocorrect: true,
    make: |_| Box::new(MapToHash),
    ..CopDef::new("Style/MapToHash")
};

struct MapToHash;

fn destructuring_argument<'a>(map: Node<'a>) -> Option<Node<'a>> {
    let block = map.parent().filter(|parent| parent.is(Kind::Block))?;
    match *block.arguments() {
        [argument]
            if argument.is(Kind::Mlhs)
                && argument.child_count() > 0
                && argument.child_nodes().all(|name| name.is(Kind::Arg)) =>
        {
            Some(argument)
        }
        _ => None,
    }
}

impl<'a> Cop<'a> for MapToHash {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((map, dot)) = mapping_call(node).zip(node.loc_dot()) else {
            return;
        };
        let (Some(selector), Some(conversion)) = (map.loc_selector(), conversion_range(node))
        else {
            return;
        };
        let message = format!(
            "Pass a block to `to_h` instead of calling `{}{}to_h`.",
            selector.source(),
            dot.source()
        );
        cx.add(selector, message, |fix| {
            fix.remove(conversion);
            if let Some(map_dot) = map.loc_dot() {
                fix.replace(map_dot, dot.source());
            }
            fix.replace(selector, "to_h");
            if let Some(argument) = destructuring_argument(map)
                && let Some(names) = contents_range(argument)
            {
                fix.replace(argument, names.source());
            }
        });
    }
}
