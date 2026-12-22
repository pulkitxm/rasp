use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["join"],
    autocorrect: true,
    make: |_| Box::new(MapJoin),
    ..CopDef::new("Style/MapJoin")
};

struct MapJoin;

crate::patterns! {
    MAP_TO_S = r"{
      (call _ {:map :collect} (block_pass (sym :to_s)))
      (block (call _ {:map :collect}) (args (arg _x)) (send (lvar _x) :to_s))
      (numblock (call _ {:map :collect}) 1 (send (lvar :_1) :to_s))
      (itblock (call _ {:map :collect}) :it (send (lvar :it) :to_s))
    }";
}

impl<'a> Cop<'a> for MapJoin {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((map, join_dot)) = node.receiver().zip(node.loc_dot()) else {
            return;
        };
        let call = map.send_node().unwrap_or(map);
        let Some(selector) = call.loc_selector().filter(|_| MAP_TO_S.matches(map)) else {
            return;
        };
        let message = format!(
            "Remove redundant `{}(&:to_s)` before `join`.",
            call.method_name()
        );
        cx.add(selector, message, |fix| {
            let range = match call.receiver().zip(call.loc_dot()) {
                Some((receiver, dot)) if receiver.last_line() < dot.line() => {
                    receiver.range().end().with_end(map.end_pos())
                }
                Some((_, dot)) => dot.with_end(map.end_pos()),
                None => map.range().with_end(join_dot.end_pos()),
            };
            fix.replace(range, "");
        });
    }
}
