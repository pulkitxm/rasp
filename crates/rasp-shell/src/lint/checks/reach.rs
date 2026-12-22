use crate::ast::Command;
use crate::lint::tree::Id;
use crate::lint::{Lint, Severity};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    for id in 0..lint.tree.len() {
        match lint.tree.node(id) {
            Node::Command(_)
                if uninvoked(lint, id)
                    && !lint.tree.ancestors(id).any(|id| uninvoked(lint, id)) =>
            {
                lint.span(
                    2329,
                    Severity::Info,
                    lint.tree.function(id),
                    "Nothing calls this function before the script ends".to_owned(),
                );
            }
            Node::Stmt(stmt) if lint.flow.is_dead(id) && !inside_dead(lint, id) => {
                let joined = matches!(
                    stmt.cmd.as_ref(),
                    Some(Command::Binary(cmd)) if matches!(cmd.op, Token::AndAnd | Token::OrOr)
                );
                if !joined && !stmt.negated && !stmt.background && !annotated(lint, id) {
                    lint.span(
                        2317,
                        Severity::Info,
                        lint.tree.statement(id),
                        "The script always ends or returns before this command".to_owned(),
                    );
                }
            }
            _ => {}
        }
    }
}

fn inside_dead(lint: &Lint<'_, '_>, id: Id) -> bool {
    lint.tree.ancestors(id).any(|id| lint.flow.is_dead(id))
}

fn annotated(lint: &Lint<'_, '_>, id: Id) -> bool {
    let start = lint.tree.span(id).0;
    lint.tree.children(id).any(|id| {
        matches!(lint.tree.node(id), Node::Comment(comment)
            if comment.text.trim_start().starts_with("shellcheck")
                && lint.tree.span(id).0 < start)
    })
}

fn uninvoked(lint: &Lint<'_, '_>, id: Id) -> bool {
    matches!(lint.tree.node(id), Node::Command(Command::Func(_))) && !lint.flow.is_invoked(id)
}
