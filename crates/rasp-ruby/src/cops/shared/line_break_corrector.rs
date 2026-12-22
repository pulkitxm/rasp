use crate::ast::Node;
use crate::cop::Cx;
use crate::file::Comment;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::spaces;

fn keyword_column(node: Node<'_>) -> usize {
    node.loc_keyword().map_or(0, Range::column)
}

pub fn break_line_before<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    range: Range<'a>,
    indent_steps: usize,
) {
    let indentation = keyword_column(node) + indent_steps * cx.indentation_width();
    fix.insert_before(range, format!("\n{}", spaces(indentation)));
}

pub fn move_comment<'a>(fix: &mut Corrector<'a>, node: Node<'a>, comment: Option<Comment<'a>>) {
    if let Some(comment) = comment {
        let indentation = spaces(keyword_column(node));
        fix.insert_before(node, format!("{}\n{indentation}", comment.text()));
        fix.remove(comment.range);
    }
}

fn first_part_of(body: Node<'_>) -> Option<Node<'_>> {
    if body.is(Kind::Begin) {
        body.node(0)
    } else {
        Some(body)
    }
}

fn correct_trailing_body<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    body: Node<'a>,
    first: Node<'a>,
) {
    break_line_before(cx, fix, node, first.range(), 1);
    move_comment(fix, node, cx.comment_at_line(node.first_line()));
    let semicolon = cx.tokens.iter().find(|token| {
        token.is_semicolon()
            && token.end as usize > node.begin_pos()
            && cx.token_line(token) == body.first_line()
            && cx.token_column(token) < body.column()
    });
    if let Some(semicolon) = semicolon {
        fix.remove(semicolon.range(cx.src));
    }
}

pub fn check_trailing_body<'a>(cx: &Cx<'a>, node: Node<'a>, message: &str) {
    let Some(body) = node.last_child().node() else {
        return;
    };
    if node.is_single_line() || body.first_line() != node.first_line() {
        return;
    }
    match first_part_of(body) {
        Some(first) => {
            cx.add(first, message, |fix| {
                correct_trailing_body(cx, fix, node, body, first);
            });
        }
        None => cx.abort(),
    }
}
