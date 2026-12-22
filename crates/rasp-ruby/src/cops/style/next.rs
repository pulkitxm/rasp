use crate::ast::{LocKey, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::signed;
use std::collections::HashMap;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Block,
        Kind::For,
        Kind::While,
        Kind::Until,
    ],
    autocorrect: true,
    incompatible: &["Style/SafeNavigation"],
    make: |_| Box::new(Next::default()),
    ..CopDef::new("Style/Next")
};

#[derive(Default)]
struct Next {
    removed_columns: HashMap<usize, i64>,
}

fn is_simple_if(cx: &Cx<'_>, node: Node<'_>) -> bool {
    if !node.is(Kind::If) || node.is_ternary() || node.has_else() {
        return false;
    }
    if node
        .child_nodes()
        .any(|child| child.is(Kind::If) && child.has_else())
    {
        return false;
    }
    let is_allowed = if node.is_modifier_form() {
        cx.is_style("skip_modifier_ifs")
    } else {
        !is_long_enough(cx, node)
    };
    !is_allowed
        && !node
            .if_branch()
            .is_some_and(|branch| branch.is_any(&[Kind::Break, Kind::Return]))
}

fn is_long_enough(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let min_length = cx
        .config
        .get("MinBodyLength")
        .filter(|value| value.truthy());
    let min_length = min_length.map_or(Some(1), Value::as_int);
    let Some(min_length) = min_length.filter(|length| *length > 0) else {
        cx.abort();
        return false;
    };
    node.loc_end()
        .zip(node.loc_keyword())
        .is_some_and(|(end, keyword)| signed(end.line() - keyword.line()) > min_length)
}

fn ending_condition<'a>(cx: &Cx<'a>, body: Node<'a>) -> Option<Node<'a>> {
    let last = body.last_child().node();
    let condition = if body.is(Kind::Begin) { last? } else { body };
    is_simple_if(cx, condition).then(|| last.filter(|node| node.is(Kind::If)).unwrap_or(body))
}

fn is_consecutive_conditional(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| parent.is(Kind::Begin))
        && node
            .left_sibling()
            .node()
            .is_some_and(|left| left.is(Kind::If))
}

fn next_code(node: Node<'_>, condition: Node<'_>) -> String {
    format!("next {} {}", node.inverse_keyword(), condition.source())
}

fn correct_modifier<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, condition: Node<'a>) {
    let Some(body) = node.if_branch().or_else(|| node.else_branch()) else {
        cx.abort();
        return;
    };
    let indentation = " ".repeat(node.column());
    fix.insert_before(
        node,
        format!("{}\n{indentation}", next_code(node, condition)),
    );
    fix.remove(cx.range(body.end_pos(), node.end_pos()));
}

fn end_range(end: Range<'_>) -> Option<Range<'_>> {
    let mut begin = end.begin_pos() - end.column();
    let rest = end
        .src
        .slice(end.end_pos(), end.src.line_end(end.last_line()));
    if rest.is_blank() {
        begin = begin.checked_sub(1)?;
    }
    Some(end.with_begin(begin))
}

fn string_content(node: Node<'_>) -> Option<Range<'_>> {
    node.loc(LocKey::HeredocBody)
        .or_else(|| Some(node.loc_begin()?.end().join(node.loc_end()?.begin())))
}

fn reindentable_lines<'a>(cx: &Cx<'a>, node: Node<'a>, end: Range<'a>) -> Vec<usize> {
    let strings: Vec<_> = node
        .each_node()
        .filter(|n| n.is_any_str())
        .filter_map(string_content)
        .collect();
    (node.first_line() + 1..end.line())
        .filter(|&line| {
            let start = cx.src.line_start(line);
            !cx.src.line(line).is_blank()
                && !strings
                    .iter()
                    .any(|range| (range.begin_pos()..range.end_pos()).contains(&start))
        })
        .collect()
}

impl Next {
    fn correct_block<'a>(
        &mut self,
        cx: &Cx<'a>,
        fix: &mut Corrector<'a>,
        node: Node<'a>,
        condition: Node<'a>,
    ) {
        let Some((end, end_range)) = node
            .loc_end()
            .and_then(|end| Some((end, end_range(end)?)))
            .filter(|_| !node.is_ternary())
        else {
            cx.abort();
            return;
        };
        let condition_end = node
            .loc_begin()
            .map_or_else(|| condition.end_pos(), Range::end_pos);
        fix.insert_before(node, next_code(node, condition));
        fix.remove(cx.range(node.begin_pos(), condition_end));
        fix.remove(end_range);
        self.reindent(
            cx,
            fix,
            &reindentable_lines(cx, node, end),
            condition.range().source_line().indentation(),
        );
    }

    fn reindent<'a>(
        &mut self,
        cx: &Cx<'a>,
        fix: &mut Corrector<'a>,
        lines: &[usize],
        target: usize,
    ) {
        let indentation = |line: &usize| cx.src.line(*line).indentation();
        let actual = lines.iter().map(indentation).min().unwrap_or(0);
        for &line in lines {
            let removed = self.removed_columns.entry(line).or_default();
            *removed += signed(actual) - signed(target);
            if let Ok(columns @ 1..) = usize::try_from(*removed) {
                fix.remove_leading(cx.src.line_range(line), columns);
            }
        }
    }
}

impl<'a> Cop<'a> for Next {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_block()
            && !node
                .send_node()
                .is_some_and(|send| send.is_call() && send.is_enumerator_method())
        {
            return;
        }
        let Some(offending) = node.body().and_then(|body| ending_condition(cx, body)) else {
            return;
        };
        if cx.config.truthy("AllowConsecutiveConditionals") && is_consecutive_conditional(offending)
        {
            return;
        }
        let Some(condition) = offending.condition() else {
            return;
        };
        let range = offending.range().with_end(condition.end_pos());
        cx.add(range, "Use `next` to skip iteration.", |fix| {
            if offending.is_modifier_form() {
                correct_modifier(cx, fix, offending, condition);
            } else {
                self.correct_block(cx, fix, offending, condition);
            }
        });
    }
}
