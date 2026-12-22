use super::flat::continued;
use super::{Lint, Severity};
use crate::ast::WordPart;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Redirect(redir) = tree.node(id) else {
            continue;
        };
        let start = match redir.op {
            Token::RdrAll | Token::RdrAllClob | Token::AppAll | Token::AppAllClob => 1,
            Token::RdrOut
            | Token::AppOut
            | Token::RdrIn
            | Token::RdrInOut
            | Token::RdrClob
            | Token::AppClob => 0,
            _ => continue,
        };
        let [WordPart::Lit(lit)] = redir.word.parts.as_slice() else {
            continue;
        };
        let number = lit.value.chars().all(|c| c.is_ascii_digit() || c == '\\')
            && lit.value.contains(|c: char| c.is_ascii_digit())
            && !lit.value.contains("\\\\");
        if !number || tests(lint, id) {
            continue;
        }
        let start = redir.op_pos.offset() as usize + start;
        lint.span(
            2210,
            Severity::Warning,
            (start, continued(tree, tree.span(id).1)),
            "This redirects to a file with a number as its name. Use `>&1` for a descriptor, or `-gt` to compare.",
        );
    }
}

fn tests(lint: &Lint<'_, '_>, id: usize) -> bool {
    let tree = lint.tree;
    tree.parent(id)
        .and_then(|stmt| {
            tree.children(stmt)
                .find(|id| matches!(tree.node(*id), Node::Command(_)))
        })
        .is_some_and(|command| {
            let bracket = tree.words(command).next().is_some_and(
                |(_, word)| matches!(word.parts.as_slice(), [WordPart::Lit(lit)] if lit.value == "["),
            );
            bracket && tree.span(id).0 < tree.span(command).1
        })
}
