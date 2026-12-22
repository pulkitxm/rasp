use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::comments_help::is_allowed_by_comments;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def],
    autocorrect: true,
    make: |_| Box::new(RedundantInitialize),
    ..CopDef::new("Style/RedundantInitialize")
};

struct RedundantInitialize;

fn statement_of(node: Node<'_>) -> Node<'_> {
    node.parent()
        .filter(|parent| {
            parent.is(Kind::Send)
                && parent.is_method("private")
                && parent.receiver().is_none()
                && parent.child_count() == 3
        })
        .unwrap_or(node)
}

fn is_same(node: Option<Node<'_>>, other: Node<'_>) -> bool {
    node.is_some_and(|node| node.same(other))
}

fn is_value_discarded<'a>(parent: Node<'a>, node: Node<'a>) -> bool {
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin => !is_same(parent.last_child().node(), node),
        Kind::Ensure => is_same(parent.node(1), node),
        Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::Def
        | Kind::Defs
        | Kind::While
        | Kind::Until
        | Kind::For => is_same(parent.body(), node),
        _ => false,
    }
}

fn is_value_passed_on<'a>(parent: Node<'a>, node: Node<'a>) -> bool {
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin | Kind::Rescue | Kind::Ensure => true,
        Kind::If | Kind::Case | Kind::CaseMatch => !is_same(parent.condition(), node),
        Kind::When | Kind::InPattern | Kind::Resbody => is_same(parent.body(), node),
        _ => false,
    }
}

fn is_statement(node: Node<'_>) -> bool {
    node.parent().is_none_or(|parent| {
        is_value_discarded(parent, node)
            || (is_value_passed_on(parent, node) && is_statement(parent))
    })
}

fn has_own_lines<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let lines = by_whole_lines(node, false);
    let code = match cx.comment_at_line(node.last_line()) {
        Some(comment) => lines
            .begin()
            .join(comment.range.begin())
            .source()
            .strip_ws(),
        None => {
            let code = lines.source().strip_ws();
            code.strip_suffix(';').unwrap_or(code).rstrip()
        }
    };
    code == node.source()
}

fn heredocs<'a>(node: Node<'a>) -> impl Iterator<Item = Node<'a>> {
    node.each_node()
        .filter(|n| n.is_any_str() && n.is_heredoc())
}

fn separator_range<'a>(node: Node<'a>) -> Option<Range<'a>> {
    let range = node.range();
    if let Some(next) = node
        .right_sibling()
        .node()
        .filter(|next| next.first_line() == node.last_line())
    {
        return Some(range.join(next.range().begin()));
    }
    let previous = node
        .left_sibling()
        .node()
        .filter(|previous| previous.last_line() == node.first_line())?;
    Some(previous.range().end().join(range))
}

fn shared_line_range<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let has_body_after = heredocs(node).any(|heredoc| {
        heredoc
            .loc(LocKey::HeredocEnd)
            .is_some_and(|end| end.end_pos() > node.end_pos())
    });
    if has_body_after || !node.parent()?.is_any(&[Kind::Begin, Kind::Kwbegin]) {
        return None;
    }
    let range = separator_range(node)?;
    let has_foreign_body = heredocs(cx.root?).any(|heredoc| {
        !node.range().contains(heredoc.range())
            && heredoc
                .loc(LocKey::HeredocBody)
                .is_some_and(|body| range.overlaps(body))
    });
    (!has_foreign_body).then_some(range)
}

fn removal_range<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let statement = statement_of(node);
    if !is_statement(statement) {
        return None;
    }
    if !has_own_lines(cx, statement) {
        return shared_line_range(cx, statement);
    }
    Some(if cx.is_line_with_comment(statement.last_line()) {
        with_surrounding_space(statement, Space::RIGHT)
    } else {
        by_whole_lines(statement, true)
    })
}

fn has_same_arguments<'a>(arguments: &[Node<'a>], call: Node<'a>) -> bool {
    if call.is(Kind::Zsuper) {
        return true;
    }
    let passed = call.arguments();
    arguments.len() == passed.len()
        && arguments
            .iter()
            .zip(passed)
            .all(|(argument, passed)| argument.child(0) == passed.child(0))
}

fn message(node: Node<'_>) -> Option<&'static str> {
    let arguments = node.arguments();
    let Some(body) = node.body() else {
        return arguments
            .is_empty()
            .then_some("Remove unnecessary empty `initialize` method.");
    };
    (body.is_any(&[Kind::Super, Kind::Zsuper])
        && arguments.iter().all(|argument| argument.is(Kind::Arg))
        && has_same_arguments(&arguments, body))
    .then_some("Remove unnecessary `initialize` method.")
}

impl<'a> Cop<'a> for RedundantInitialize {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_method("initialize") || is_allowed_by_comments(cx, node) {
            return;
        }
        if let (Some(message), Some(range)) = (message(node), removal_range(cx, node)) {
            cx.add(node, message, |fix| fix.remove(range));
        }
    }
}
