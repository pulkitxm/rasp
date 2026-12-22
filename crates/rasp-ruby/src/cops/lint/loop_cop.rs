use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, spaces, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::WhilePost, Kind::UntilPost],
    autocorrect: true,
    make: |_| Box::new(Loop),
    ..CopDef::new("Lint/Loop")
};

struct Loop;

const MSG: &str = "Use `Kernel#loop` with `break` rather than `begin/end/until`(or `while`).";

impl<'a> Cop<'a> for Loop {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(keyword), Some(condition), Some(body)) =
            (node.loc_keyword(), node.condition(), node.body())
        else {
            return;
        };
        let (Some(begin), Some(end)) = (body.loc_begin(), body.loc_end()) else {
            return;
        };
        let guard = if node.is(Kind::WhilePost) {
            "unless"
        } else {
            "if"
        };
        let indent = spaces(node.column());
        let break_line = format!("break {guard} {}\n{indent}", condition.source());
        cx.add(keyword, MSG, |fix| {
            fix.replace(begin, "loop do");
            fix.remove(end.end().join(node.range().end()));
            if body.is_single_line() {
                let space = with_surrounding_space(end, Space::LEFT.no_newlines());
                let indent = spaces(node.column() + cx.indentation_width());
                fix.replace(
                    space.with_end(end.begin_pos()),
                    format!("\n{indent}{break_line}"),
                );
            } else {
                fix.insert_before(end, break_line);
            }
        });
    }
}
