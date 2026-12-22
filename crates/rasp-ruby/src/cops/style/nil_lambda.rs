use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(NilLambda),
    ..CopDef::new("Style/NilLambda")
};

struct NilLambda;

fn is_nil_return(body: Node<'_>) -> bool {
    body.is(Kind::Nil)
        || (body.is_any(&[Kind::Return, Kind::Next, Kind::Break])
            && body.child_count() == 1
            && body.node(0).is_some_and(|value| value.is(Kind::Nil)))
}

impl<'a> Cop<'a> for NilLambda {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node
            .body()
            .filter(|&body| node.is_lambda_or_proc() && is_nil_return(body))
        else {
            return;
        };
        let is_lambda = node.is_lambda();
        if !is_lambda && body.is_any(&[Kind::Return, Kind::Break]) {
            return;
        }
        let kind = if is_lambda { "lambda" } else { "proc" };
        let message = format!("Use an empty {kind} instead of always returning nil.");
        cx.add(node, message, |fix| {
            let range = body.range();
            if node.is_single_line() {
                let space = if node.is_braces() { "" } else { " " };
                fix.replace(with_surrounding_space(range, Space::BOTH), space);
            } else if by_whole_lines(range, false).source().strip_ws() == range.source() {
                fix.remove(by_whole_lines(range, true));
            } else {
                let space = if range.begins_its_line() {
                    Space::RIGHT
                } else {
                    Space::LEFT
                };
                fix.remove(with_surrounding_space(range, space.no_newlines()));
            }
        });
    }
}
