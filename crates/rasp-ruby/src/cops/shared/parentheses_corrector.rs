use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, with_surrounding_space};

crate::regexes! {
    CLOSING_BEFORE_COMMA = r"\A\s*\)\s*,";
}

pub fn correct_parentheses<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(open), Some(close)) = (node.loc_begin(), node.loc_end()) else {
        cx.abort();
        return;
    };
    fix.remove(with_surrounding_space(open, Space::RIGHT.all_whitespace()));
    remove_close(fix, node, close);
    remove_orphaned_comma(cx, fix, node, close);
    if let Some(question) = node.parent().and_then(|p| p.loc(LocKey::Question))
        && node.range().last_column() == question.column()
    {
        fix.insert_after(close, " ");
    }
}

#[must_use]
pub fn is_heredoc_stranding_code_after_close(node: Node<'_>) -> bool {
    node.loc_end().is_some_and(|close| {
        let after = text_after(close);
        has_heredoc_body_before(node, close)
            && !after.is_empty()
            && !after.starts_with(['.', ','])
            && !after.starts_with("&.")
    })
}

fn text_after(close: Range<'_>) -> &str {
    close
        .src
        .slice(close.end_pos(), close.src.line_end(close.line()))
        .lstrip()
}

fn has_heredoc_body_before(node: Node<'_>, close: Range<'_>) -> bool {
    node.last_child().node().is_some_and(|last| {
        last.each_node().any(|n| {
            n.loc(LocKey::HeredocEnd)
                .is_some_and(|end| end.end_pos() <= close.begin_pos())
        })
    })
}

fn has_comment_before(node: Node<'_>, close: Range<'_>) -> bool {
    node.last_child().node().is_some_and(|last| {
        close
            .src
            .slice(last.end_pos(), close.begin_pos())
            .split_once('#')
            .is_some_and(|(_, comment)| comment.contains('\n'))
    })
}

fn remove_close<'a>(fix: &mut Corrector<'a>, node: Node<'a>, close: Range<'a>) {
    let after = text_after(close);
    if has_heredoc_body_before(node, close) && (after.starts_with('.') || after.starts_with("&.")) {
        fix.replace(with_surrounding_space(close, Space::LEFT), "\n");
        return;
    }
    let is_chained = !after.is_empty() && !after.starts_with('#');
    let space = if is_chained && has_comment_before(node, close) {
        Space::LEFT.no_newlines()
    } else {
        Space::LEFT
    };
    fix.remove(with_surrounding_space(close, space));
}

fn remove_orphaned_comma<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    close: Range<'a>,
) {
    if !CLOSING_BEFORE_COMMA.is_match(close.source_line()) {
        return;
    }
    let Some(last) = node.child_nodes().next_back() else {
        cx.abort();
        return;
    };
    let range = with_surrounding_space(close, Space::LEFT.all_whitespace().with_continuations());
    if !last.is_heredoc() {
        fix.remove(range);
        return;
    }
    let after = close
        .src
        .slice(close.end_pos(), close.src.line_end(close.line()));
    let comma = after.char_len() - after.lstrip().char_len() + 1;
    fix.remove(range.with_end(range.end_pos() + comma));
    fix.insert_after(last, ",");
}
