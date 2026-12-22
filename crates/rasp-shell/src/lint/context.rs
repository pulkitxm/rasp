use super::shell::Shell;
use super::tree::{Id, Tree};
use super::words::{assign_name, literal, loose_sum, plain_command};
use crate::ast::{Command, WordPart};
use crate::walk::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    Quoted,
    Argument,
    CommandName,
    Element,
    Loop,
    Redirect,
}

pub(super) fn context(tree: &Tree<'_>, shell: Shell, id: Id) -> Context {
    let mut inner = id;
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Command(Command::Call(call)) => return argument(tree, id, inner, call),
            Node::Part(WordPart::Double(_) | WordPart::Param(_) | WordPart::Arithm(_))
            | Node::Heredoc(_)
            | Node::Test(_)
            | Node::CaseItem(_)
            | Node::Command(_) => return Context::Quoted,
            Node::Arithm(expr) => {
                let within = tree.parent(id).map(|id| tree.node(id));
                match within {
                    Some(Node::Arithm(_)) => {}
                    Some(Node::Command(Command::Let(_))) if loose_sum(expr) => {
                        return Context::Argument;
                    }
                    Some(Node::Assign(assign)) if assign.naked => {}
                    Some(Node::Elem(elem)) if elem.value.is_none() => {}
                    _ => return Context::Quoted,
                }
            }
            Node::Elem(_) => return Context::Element,
            Node::List(name) => {
                return if name == "in" {
                    Context::Loop
                } else {
                    Context::Quoted
                };
            }
            Node::Redirect(_) => return Context::Redirect,
            Node::Assign(assign) => {
                let split = tree.parent(id).is_some_and(|id| match tree.node(id) {
                    Node::Command(Command::Decl(decl)) => {
                        assign_name(assign).is_none()
                            || (assign.naked && assign.index.is_some())
                            || shell == Shell::Sh
                            || decl.variant.value == "nameref"
                    }
                    _ => false,
                });
                return if split {
                    Context::Argument
                } else {
                    Context::Quoted
                };
            }
            _ => {}
        }
        inner = id;
    }
    Context::Quoted
}

pub(super) fn split_element(tree: &Tree<'_>, shell: Shell, id: Id) -> bool {
    shell == Shell::Sh
        && tree
            .ancestors(id)
            .find(|id| matches!(tree.node(*id), Node::Elem(_)))
            .and_then(|elem| {
                tree.ancestors(elem)
                    .find(|id| matches!(tree.node(*id), Node::Assign(_)))
            })
            .is_some_and(|assign| {
                tree.parent(assign).is_some_and(|parent| {
                    matches!(
                        tree.node(parent),
                        Node::Command(Command::Decl(decl))
                            if tree.span(assign).0 > decl.variant.pos.offset() as usize
                    )
                })
            })
}

fn argument(tree: &Tree<'_>, call_id: Id, inner: Id, call: &crate::ast::CallExpr) -> Context {
    let mut at = 0;
    if let Some(name) = call.args.first().and_then(literal)
        && plain_command(&name)
    {
        at = 1;
        while name == "exec"
            && let Some(flag) = call.args.get(at).and_then(literal)
            && let Some(flags) = flag.strip_prefix('-')
        {
            at += 1 + usize::from(flags.ends_with('a'));
        }
    }
    let first = call.args.get(at);
    let leads = tree.words(call_id).take(at + 1).any(|(id, _)| id == inner);
    if leads && first.is_some_and(|word| word.parts.len() == 1) {
        Context::CommandName
    } else {
        Context::Argument
    }
}
