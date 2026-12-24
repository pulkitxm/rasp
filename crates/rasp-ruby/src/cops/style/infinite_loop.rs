use crate::alignment::leading_whitespace;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::variables::Variable;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::WhilePost, Kind::UntilPost, Kind::While, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(InfiniteLoop),
    ..CopDef::new("Style/InfiniteLoop")
};

struct InfiniteLoop;

fn is_needed_after_loop(variable: &Variable<'_>, range: Range<'_>) -> bool {
    let mut assignments = variable
        .assignments
        .iter()
        .map(|assignment| assignment.node.range());
    assignments
        .clone()
        .any(|at| at != range && range.contains(at))
        && !assignments.any(|at| at.end_pos() < range.begin_pos())
        && variable
            .references
            .iter()
            .any(|reference| reference.begin_pos() > range.end_pos())
}

fn modifier_replacement<'a>(cx: &Cx<'a>, node: Node<'a>, body: Node<'a>) -> String {
    if node.is_single_line() {
        return format!("loop {{ {} }}", body.source());
    }
    let indentation = leading_whitespace(body.range().source_line());
    let inner = cx.indentation(node);
    let lines: Vec<_> = body
        .source()
        .split('\n')
        .map(|line| format!("{inner}{line}"))
        .collect();
    format!(
        "loop do\n{indentation}{}\n{indentation}end",
        lines.join("\n")
    )
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(keyword), Some(condition)) = (node.loc_keyword(), node.condition()) else {
        return;
    };
    let body = node.body();
    if node.kind().is_post_condition_loop() {
        if let Some(body) = body
            && let (Some(begin), Some(end)) = (body.loc_begin(), body.loc_end())
        {
            fix.replace(begin, "loop do");
            fix.remove(end.end().join(node.range().end()));
        }
    } else if node.is_modifier_form() {
        if let Some(body) = body {
            fix.replace(node, modifier_replacement(cx, node, body));
        }
    } else {
        let end = node
            .loc_begin()
            .filter(|_| node.is_do())
            .unwrap_or_else(|| condition.range());
        fix.replace(keyword.with_end(end.end_pos()), "loop do");
    }
}

impl<'a> Cop<'a> for InfiniteLoop {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_infinite = node.condition().is_some_and(|condition| {
            if node.is_any(&[Kind::While, Kind::WhilePost]) {
                condition.kind().is_truthy_literal()
            } else {
                condition.kind().is_falsey_literal()
            }
        });
        let Some(keyword) = node.loc_keyword().filter(|_| is_infinite) else {
            return;
        };
        let range = node.range();
        if cx
            .variables()
            .all
            .iter()
            .any(|variable| is_needed_after_loop(variable, range))
        {
            return;
        }
        cx.add(keyword, "Use `Kernel#loop` for infinite loops.", |fix| {
            correct(cx, fix, node);
        });
    }
}
