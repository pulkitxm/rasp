use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::cops::rspec::place::ends_statement_line;
use crate::directive::Directive;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};

#[must_use]
pub fn final_end(node: Node<'_>) -> Range<'_> {
    let end = node.loc_end().unwrap_or_else(|| node.range().end());
    node.each_node()
        .filter(|inner| inner.is_any_str() && inner.is_heredoc())
        .filter_map(|heredoc| heredoc.loc(LocKey::HeredocEnd))
        .fold(end, |last, heredoc| {
            if heredoc.line() > last.line() {
                heredoc
            } else {
                last
            }
        })
}

#[must_use]
pub fn is_last_child(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.is(Kind::Begin))
        .and_then(|parent| parent.last_child().node())
        .is_none_or(|last| last.same(node))
}

fn stripped_line<'a>(cx: &Cx<'a>, line: usize) -> Range<'a> {
    let range = cx.src.line_range(line);
    let blank = range
        .source()
        .chars()
        .take_while(|c| c.is_ascii_whitespace() || *c == '\0')
        .count();
    range.with_begin(range.begin_pos() + blank)
}

#[must_use]
pub fn missing_separating_line<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let final_line = final_end(node).line();
    let (mut line, mut offending) = (final_line, final_line);
    while cx.is_line_with_comment(line + 1) {
        line += 1;
        let comment = cx.comment_at_line(line);
        if comment.is_some_and(|comment| Directive::new(comment).is_enabled()) {
            offending = line;
        }
    }
    let is_separated = line >= cx.src.line_count() || cx.line(line + 1).is_blank();
    (!is_separated).then(|| stripped_line(cx, offending))
}

pub fn insert_empty_line<'a>(fix: &mut Corrector<'a>, after: Range<'a>) {
    fix.insert_after(after.end(), "\n");
}

pub fn check_empty_line_after<'a>(cx: &Cx<'a>, node: Node<'a>, position: &str) {
    if is_last_child(node) {
        return;
    }
    if let Some(range) = missing_separating_line(cx, node) {
        let message = format!(
            "Add an empty line after {position}`{}`.",
            node.method_name()
        );
        cx.add(range, message, |fix| {
            if ends_statement_line(node) {
                insert_empty_line(fix, range);
            }
        });
    }
}

#[must_use]
pub fn are_consecutive_one_liners<'a>(
    node: Node<'a>,
    is_same_sort: impl Fn(Node<'a>) -> bool,
) -> bool {
    node.is_single_line()
        && node
            .right_sibling()
            .node()
            .is_some_and(|next| next.is_single_line() && is_same_sort(next))
}
