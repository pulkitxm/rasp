use super::super::super::tree::Id;
use super::super::super::words::literal;
use super::tool::utility;
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Command(cmd) = tree.node(id) {
            leading(lint, id, cmd);
        }
    }
}

fn starts_with_glob(word: &Word) -> bool {
    matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with(['*', '?']))
}

fn leading(lint: &mut Lint<'_, '_>, id: Id, cmd: &Command) {
    let words: Vec<&Word> = match cmd {
        Command::Call(call) => call.args.iter().skip(1).collect(),
        Command::Decl(decl) => decl
            .args
            .iter()
            .filter(|arg| arg.name.is_none())
            .filter_map(|arg| arg.value.as_ref())
            .collect(),
        _ => return,
    };
    let globs: Vec<usize> = words
        .into_iter()
        .take_while(|word| literal(word).is_none_or(|text| text != "--"))
        .filter(|word| starts_with_glob(word))
        .map(|word| word.pos().offset() as usize)
        .collect();
    let name = match cmd {
        Command::Call(call) => utility(&call.args),
        _ => None,
    };
    if globs.is_empty() || name.is_some_and(|name| matches!(name.as_str(), "echo" | "printf" | "["))
    {
        return;
    }
    for start in globs {
        lint.span(
            2035,
            Severity::Info,
            (start, start + 1),
            "A file name that starts with a dash would be read as an option. Write `./*` or `-- *`.",
        );
    }
}
