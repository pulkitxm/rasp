use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines_around_body::{check_body, check_extra};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundMethodBody),
    ..CopDef::new("Layout/EmptyLinesAroundMethodBody")
};

struct EmptyLinesAroundMethodBody;

impl<'a> Cop<'a> for EmptyLinesAroundMethodBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_endless() {
            let (Some(body), Some(assignment)) = (node.body(), node.loc(LocKey::Assignment)) else {
                return;
            };
            let next = assignment.line() + 1;
            if body.first_line() > next {
                let message = "Extra empty line detected at method body beginning.";
                check_extra(cx, next, message.to_owned());
            }
        } else {
            let arguments = node.args_node().and_then(Node::expr);
            let first_line = arguments.map(|range| range.last_line());
            let style = "no_empty_lines";
            check_body(cx, "method", style, node, node.body(), first_line);
        }
    }
}
