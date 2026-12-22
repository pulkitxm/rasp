use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(TrailingMethodEndStatement),
    ..CopDef::new("Style/TrailingMethodEndStatement")
};

struct TrailingMethodEndStatement;

impl<'a> Cop<'a> for TrailingMethodEndStatement {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(end), Some(body)) = (node.loc_end(), node.body()) else {
            return;
        };
        if node.is_single_line() || body.last_line() != end.last_line() {
            return;
        }
        let message = "Place the end statement of a multi-line method on its own line.";
        cx.add(end, message, |fix| {
            let indentation = spaces(node.loc_keyword().map_or(0, Range::column));
            fix.insert_before(end, format!("\n{indentation}"));
        });
    }
}
