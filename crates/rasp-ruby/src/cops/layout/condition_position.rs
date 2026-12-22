use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::While, Kind::If, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(ConditionPosition),
    ..CopDef::new("Layout/ConditionPosition")
};

struct ConditionPosition;

impl<'a> Cop<'a> for ConditionPosition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(keyword), Some(condition)) = (node.loc_keyword(), node.condition()) else {
            return;
        };
        let range = condition.range();
        if node.is_ternary() || node.is_modifier_form() || keyword.same_line(range) {
            return;
        }
        let name = keyword.source();
        let message = format!("Place the condition on the same line as `{name}`.");
        cx.add(range, message, |fix| {
            fix.insert_after(keyword, format!(" {}", range.source()));
            let body = node
                .body()
                .filter(|body| body.first_line() == range.last_line());
            fix.remove(match body {
                Some(body) => range.with_end(body.begin_pos()),
                None => by_whole_lines(range, true),
            });
        });
    }
}
