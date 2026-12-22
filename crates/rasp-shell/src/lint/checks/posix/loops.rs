use super::super::super::shell::Shell;
use super::super::super::tree::Id;
use super::super::{Lint, Severity};
use super::Simple;
use crate::ast::{Command, SubstForm, WordPart};
use crate::token::Token;
use crate::walk::Node;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Loop,
    Subshell,
    Function,
}

pub(super) fn pipes_stay(lint: &Lint<'_, '_>) -> bool {
    let tree = lint.tree;
    lint.shell == Shell::Ksh
        || tree.src.contains("lastpipe")
            && (0..tree.len()).any(|id| {
                let Node::Stmt(stmt) = tree.node(id) else {
                    return false;
                };
                Simple::new(stmt, tree.src).is_some_and(|simple| {
                    let has = |text: &str| {
                        simple
                            .args()
                            .iter()
                            .any(|arg| arg.text.as_deref() == Some(text))
                    };
                    simple.name() == Some("shopt") && has("-s") && has("lastpipe")
                })
            })
}

fn scope(lint: &Lint<'_, '_>, id: Id, below: Id, pipes_stay: bool) -> Option<Scope> {
    match lint.tree.node(id) {
        Node::Stmt(stmt) if stmt.background || stmt.coprocess => Some(Scope::Subshell),
        Node::Part(WordPart::Cmd(subst))
            if matches!(subst.form, SubstForm::Parens | SubstForm::Backquotes) =>
        {
            Some(Scope::Subshell)
        }
        Node::Command(cmd) => match cmd {
            Command::Subshell(_) | Command::Coproc(_) => Some(Scope::Subshell),
            Command::While(_) | Command::For(_) | Command::Repeat(_) => Some(Scope::Loop),
            Command::Func(_) => Some(Scope::Function),
            Command::Binary(binary) if matches!(binary.op, Token::Or | Token::OrAnd) => {
                let last = lint.tree.children(id).last() == Some(below);
                (!last || !pipes_stay).then_some(Scope::Subshell)
            }
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id, simple: &Simple, pipes_stay: bool) {
    let mut below = id;
    let mut innermost = None;
    let above = lint.tree.ancestors(id);
    for at in std::iter::once(id).chain(above) {
        let found = scope(lint, at, below, pipes_stay);
        below = at;
        if found == Some(Scope::Loop) {
            return;
        }
        innermost = innermost.or(found);
    }
    let (code, message) = if innermost == Some(Scope::Function) {
        (2104, "This is in a function, not in a loop. Use `return`.")
    } else {
        (2105, "This works in loops only.")
    };
    lint.span(code, Severity::Error, simple.span(), message);
}
