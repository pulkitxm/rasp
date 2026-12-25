use crate::alignment::align_end;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::end_alignment::*;
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(DefEndAlignment),
    ..CopDef::new("Layout/DefEndAlignment")
};

struct DefEndAlignment;

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, start_of_line: Range<'a>, keyword: Range<'a>) {
    check_end_kw_alignment(
        cx,
        node,
        &[("def", keyword), ("start_of_line", start_of_line)],
        |fix, style| {
            let target = if style == "start_of_line" {
                outermost_def_modifier(node)
            } else {
                node
            };
            align_end(cx, fix, node, Some(target.range()));
        },
    );
}

fn outermost_def_modifier(node: Node<'_>) -> Node<'_> {
    node.ancestors()
        .filter(|n| n.is(Kind::Send))
        .take_while(|n| n.def_modifier().is_some_and(|def| def.same(node)))
        .last()
        .unwrap_or(node)
}

impl<'a> Cop<'a> for DefEndAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_def() {
            if let Some(keyword) = node.loc_keyword() {
                check(cx, node, keyword, keyword);
            }
            return;
        }
        if node.def_modifier().is_none() {
            return;
        }
        let Some(def) = node.descendants().find(|n| n.is_any_def()) else {
            return;
        };
        let (false, Some(keyword)) = (def.is_single_line(), def.loc_keyword()) else {
            return;
        };
        check(
            cx,
            def,
            cx.range(node.begin_pos(), keyword.end_pos()),
            keyword,
        );
        cx.ignore_node(def);
    }
}
