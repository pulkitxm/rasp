use super::checks::commands::only_param;
use super::flow::plain;
use crate::ast::{Command, Loop, Word};
use crate::token::Token;
use crate::walk::Node;

const RUNNERS: [&str; 7] = ["builtin", "command", "env", "exec", "nohup", "sudo", "time"];
const HARMLESS: [&str; 24] = [
    ":", "[", "basename", "bash", "cd", "dash", "dirname", "echo", "expr", "export", "ksh",
    "local", "mksh", "print", "printf", "readlink", "realpath", "set", "sh", "su", "test", "type",
    "which", "zsh",
];

pub(super) fn reads(node: Node<'_>) -> bool {
    match node {
        Node::Command(Command::Call(call)) => gives_it_away(&call.args),
        Node::Command(Command::For(clause)) => {
            matches!(&clause.header, Loop::Words(words) if words.items.iter().any(is_own_file))
        }
        Node::Assign(assign) => assign.value.as_ref().is_some_and(is_own_file),
        Node::Redirect(redirect) => {
            matches!(redirect.op, Token::RdrIn | Token::RdrInOut) && is_own_file(&redirect.word)
        }
        _ => false,
    }
}

fn gives_it_away(words: &[Word]) -> bool {
    let program = |word| plain(word).map(|name| name.rsplit('/').next().unwrap_or(name));
    let mut words = words
        .iter()
        .skip_while(|word| program(word).is_some_and(|name| RUNNERS.contains(&name)));
    let harmless = words
        .next()
        .and_then(program)
        .is_some_and(|name| HARMLESS.contains(&name));
    !harmless && words.any(is_own_file)
}

fn is_own_file(word: &Word) -> bool {
    only_param(word).is_some_and(|param| {
        let named = param.param.as_ref();
        named.is_some_and(|name| matches!(name.value.as_str(), "0" | "BASH_SOURCE"))
            && param.exp.is_none()
            && param.slice.is_none()
            && param.repl.is_none()
    })
}
