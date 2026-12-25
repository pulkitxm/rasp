use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines_around_body::{block_body_start_line, check_extra};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Block,
        Kind::Kwbegin,
        Kind::Def,
    ],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundExceptionHandlingKeywords),
    ..CopDef::new("Layout/EmptyLinesAroundExceptionHandlingKeywords")
};

struct EmptyLinesAroundExceptionHandlingKeywords;

fn keywords(body: Node<'_>) -> Vec<Range<'_>> {
    match body.kind() {
        Kind::Rescue => {
            let branches = body.resbody_branches();
            let keywords = branches.into_iter().filter_map(Node::loc_keyword);
            body.loc_else().into_iter().chain(keywords).collect()
        }
        Kind::Ensure => {
            let inner = body.node(0).map(keywords).unwrap_or_default();
            body.loc_keyword().into_iter().chain(inner).collect()
        }
        _ => Vec::new(),
    }
}

fn last_body_line(body: Node<'_>) -> Option<usize> {
    if !body.is(Kind::Rescue) {
        return Some(body.last_line());
    }
    match body.loc_else() {
        Some(keyword) => Some(keyword.line()),
        None => body.resbody_branches().last().map(|b| b.first_line()),
    }
}

impl<'a> Cop<'a> for EmptyLinesAroundExceptionHandlingKeywords {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let body = if node.is(Kind::Kwbegin) {
            node.node(0)
        } else {
            node.body()
        };
        let (Some(body), Some(end)) = (body, node.loc_end()) else {
            return;
        };
        let end = end.line();
        let block_style = cx.all.for_enabled_cop("Layout/EmptyLinesAroundBlockBody");
        let start = block_body_start_line(node).filter(|_| {
            node.is_any_block() && block_style.str("EnforcedStyle") == Some("empty_lines")
        });
        for keyword in keywords(body) {
            let line = keyword.line();
            if line == node.first_line() || last_body_line(body) == Some(end) {
                continue;
            }
            let is_filled = |number: &usize| !cx.line(*number).strip_ws().is_empty();
            let message = |place: &str| {
                let keyword = keyword.source();
                format!("Extra empty line detected {place} the `{keyword}`.")
            };
            if start.is_none() || (line + 1..=end).find(is_filled) != Some(end) {
                check_extra(cx, line + 1, message("after"));
            }
            if start.is_none() || start != (start.unwrap_or(0)..line).rev().find(is_filled) {
                check_extra(cx, line - 1, message("before"));
            }
        }
    }
}
