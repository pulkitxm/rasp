use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::{
    insert_blank_line_after, is_enable_directive, is_followed_by_blank_line,
};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterGuardClause),
    ..CopDef::new("Layout/EmptyLineAfterGuardClause")
};

struct EmptyLineAfterGuardClause;

crate::regexes! {
    SIMPLECOV = r"\A#\s*(?::nocov:|simplecov\s*:\s*(?:disable|enable)\b)";
}

fn is_allowed_comment(cx: &Cx<'_>, line: usize) -> bool {
    is_enable_directive(cx, line)
        || cx
            .comment_at_line(line)
            .is_some_and(|comment| SIMPLECOV.is_match(comment.text()))
}

fn has_guard_clause(node: Node<'_>) -> bool {
    node.if_branch().is_some_and(|branch| {
        branch.is_guard_clause()
            || branch.is_any(&[Kind::Return, Kind::Break, Kind::Next])
            || (branch.is(Kind::Send)
                && branch.receiver().is_none()
                && branch.is_method_in(&["raise", "fail"]))
    })
}

fn has_arguments_reader(node: Node<'_>) -> bool {
    node.is_dispatch()
        || node.is_any_block()
        || node.is_any_def()
        || node.is_any(&[Kind::Return, Kind::Break, Kind::Next])
}

fn heredoc_candidate<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    if !node.is(Kind::If) {
        return Some(node);
    }
    let Some(branch) = node.if_branch() else {
        cx.abort();
        return None;
    };
    if branch.is(Kind::And) {
        branch.node(0)
    } else if node.condition()?.descendants().any(Node::is_heredoc) {
        node.condition()
    } else {
        branch.last_child().node()
    }
}

fn last_heredoc_argument<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    let mut found = heredoc_candidate(cx, node)?;
    while found.is(Kind::Begin) {
        found = found.node(0)?;
    }
    if found.is_heredoc() {
        return Some(found);
    }
    if !has_arguments_reader(found) {
        return None;
    }
    found
        .arguments()
        .into_iter()
        .chain(found.receiver())
        .find_map(|argument| last_heredoc_argument(cx, argument))
}

impl<'a> Cop<'a> for EmptyLineAfterGuardClause {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_statement = node
            .parent()
            .is_some_and(|p| p.is_any(&[Kind::Begin, Kind::Kwbegin]));
        let Some(next) = node.right_sibling().node().filter(|_| is_statement) else {
            return;
        };
        if !node.if_branch().is_some_and(Node::is_guard_clause)
            || (next.is(Kind::If) && has_guard_clause(next))
            || node.last_line() == next.first_line()
        {
            return;
        }
        let heredoc = node
            .is_modifier_form()
            .then(|| last_heredoc_argument(cx, node))
            .flatten();
        if cx.is_aborted() {
            return;
        }
        let parts = heredoc.and_then(|heredoc| {
            Some((
                heredoc.loc(LocKey::HeredocBody)?,
                heredoc.loc(LocKey::HeredocEnd)?,
            ))
        });
        let (range, offense, last_line) = match parts {
            Some((body, end)) => (
                body,
                end,
                node.last_line() + body.last_line() - body.line() + 1,
            ),
            None => (
                node.range(),
                node.loc_end().unwrap_or(node.range()),
                node.last_line(),
            ),
        };
        if !is_followed_by_blank_line(cx, last_line, is_allowed_comment) {
            cx.add(offense, "Add empty line after guard clause.", |fix| {
                let lines = by_whole_lines(range, false);
                insert_blank_line_after(cx, fix, lines, is_allowed_comment);
            });
        }
    }
}
