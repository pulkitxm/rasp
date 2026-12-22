use super::super::super::tree::Id;
use super::super::super::words::{is_name, literal, unescape};
use super::array::brace_parts;
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Command(Command::Call(call)) = tree.node(id) else {
            continue;
        };
        let builtin = call
            .args
            .first()
            .and_then(literal)
            .is_some_and(|name| name == "builtin");
        let skip = usize::from(builtin);
        let args = call.args.get(skip..).unwrap_or_default();
        let Some(name) = args.first().and_then(literal) else {
            continue;
        };
        if name == "set" {
            set(lint, id, skip + 1, args.get(1..).unwrap_or_default());
        }
    }
}

fn argument(lint: &Lint<'_, '_>, id: Id, at: usize) -> Id {
    lint.tree.words(id).nth(at).map_or(id, |(word, _)| word)
}

fn set(lint: &mut Lint<'_, '_>, id: Id, at: usize, args: &[Word]) {
    let Some(first) = args.first() else {
        return;
    };
    let named = args.len() > 1
        && first
            .lit()
            .is_some_and(|text| is_name(&unescape(&text, false)));
    let assigns = first
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('=')))
        && brace_parts(first).next().is_none();
    if named || assigns {
        let word = argument(lint, id, at);
        lint.at(
            2121,
            Severity::Warning,
            word,
            "`set` sets the positional parameters, not a variable. Write `name=value`.",
        );
    }
}
