use super::lost_comments::keeps_comments;
use super::rbs_comment::is_blank;
use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::rewriter::Corrector;
use crate::source::Range;

struct Heredoc<'a> {
    body: Range<'a>,
    end: Range<'a>,
}

fn heredocs_behind<'a>(value: Node<'a>) -> Vec<Heredoc<'a>> {
    let heredoc = |node: Node<'a>| {
        node.is_heredoc().then(|| {
            Some(Heredoc {
                body: node.loc(LocKey::HeredocBody)?,
                end: node.loc(LocKey::HeredocEnd)?,
            })
        })?
    };
    let mut heredocs: Vec<_> = value.each_node().filter_map(heredoc).collect();
    heredocs.retain(|heredoc| heredoc.end.end_pos() > value.end_pos());
    heredocs.sort_by_key(|heredoc| heredoc.body.begin_pos());
    heredocs
}

pub(super) fn unwrap<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    assertion: Node<'a>,
    value: Node<'a>,
) {
    if !keeps_comments(cx, assertion, value) {
        return;
    }
    let heredocs = heredocs_behind(value);
    let Some(last) = heredocs.iter().map(|heredoc| heredoc.end.end_pos()).max() else {
        return fix.replace(assertion, value.source());
    };
    let line = cx.src.line_range(assertion.last_line());
    let rest = cx
        .src
        .slice(assertion.end_pos(), line.end_pos().max(assertion.end_pos()));
    let comment = rest.trim_start_matches(is_blank).trim_end();
    if !comment.is_empty() && !comment.starts_with('#') {
        return;
    }
    let mut text = value.source().to_owned();
    if !comment.is_empty() {
        text += &format!(" {comment}");
    }
    for heredoc in heredocs {
        text += &format!("\n{}{}", heredoc.body.source(), heredoc.end.source());
    }
    let end = last.max(assertion.end_pos());
    fix.replace(assertion.range().with_end(end), text);
}
