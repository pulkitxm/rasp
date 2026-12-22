use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::single_line::is_suitable_as_single_line;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(SingleLineDoEndBlock),
    ..CopDef::new("Style/SingleLineDoEndBlock")
};

struct SingleLineDoEndBlock;

fn is_followed_by_code(end: Range<'_>) -> bool {
    let line_end = end.src.line_end(end.last_line());
    let rest = end.src.slice(end.end_pos(), line_end).strip_ws();
    !rest.is_empty() && !rest.starts_with('#')
}

fn heredoc_end(node: Node<'_>) -> Option<Range<'_>> {
    node.loc(LocKey::HeredocEnd)
}

fn last_heredoc_end<'a>(nodes: impl Iterator<Item = Node<'a>>) -> Option<Range<'a>> {
    nodes
        .filter_map(heredoc_end)
        .max_by_key(|end| end.begin_pos())
}

fn heredoc_opened_before<'a>(cx: &Cx<'a>, node: Node<'a>, position: usize) -> Option<Range<'a>> {
    let line = node.first_line();
    last_heredoc_end(
        cx.root?
            .each_node()
            .filter(|found| found.end_pos() <= position && found.is_heredoc())
            .filter(|found| found.first_line() == line),
    )
}

fn do_line<'a>(node: Node<'a>, begin: Range<'a>) -> Range<'a> {
    let is_lambda = node.send_node().is_some_and(Node::is_lambda_literal);
    node.args_node()
        .filter(|args| args.child_count() > 0 && !is_lambda)
        .map_or(begin, Node::range)
}

impl<'a> Cop<'a> for SingleLineDoEndBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        let is_single_line_preferred = || {
            let config = cx.all.for_enabled_cop("Layout/RedundantLineBreak");
            config.truthy("InspectBlocks") && is_suitable_as_single_line(cx, node)
        };
        if node.is_multiline() || node.is_braces() || is_single_line_preferred() {
            return;
        }
        cx.add(node, "Prefer multiline `do`...`end` block.", |fix| {
            let line = do_line(node, begin);
            let trailing = node
                .body()
                .and_then(|body| last_heredoc_end(body.each_node()));
            let is_followed = is_followed_by_code(end);
            if let Some(heredoc) = heredoc_opened_before(cx, node, begin.begin_pos()) {
                if is_followed {
                    return;
                }
                fix.remove(line.end().join(end));
                if let Some(body) = node.body() {
                    fix.insert_after(heredoc, format!("\n{}", body.source()));
                }
                fix.insert_after(trailing.unwrap_or(heredoc), "\nend");
            } else if let Some(heredoc) = trailing {
                if !is_followed {
                    fix.insert_after(line, "\n");
                    fix.remove(end);
                    fix.insert_after(heredoc, "\nend");
                }
            } else {
                fix.insert_after(line, "\n");
                fix.insert_before(end, "\n");
            }
        });
    }
}
