use super::super::super::flow::plain;
use super::super::super::tree::Id;
use super::super::super::words::literal;
use super::super::status::takes_globs_literally;
use super::flat::{Unit, flat, may_match_files};
use super::tool::utility;
use super::{Lint, Severity, mark};
use crate::ast::{Command, Word, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let literal_globs = takes_globs_literally(tree);
    for id in 0..tree.len() {
        if let Node::Command(cmd) = tree.node(id) {
            if !literal_globs {
                leading(lint, cmd);
            }
            if let Command::Call(call) = cmd {
                unset(lint, id, &call.args);
            }
        }
    }
}

fn unset(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    let builtin = args.first().and_then(plain) == Some("builtin");
    let skip = usize::from(builtin);
    if args.get(skip).and_then(literal).as_deref() != Some("unset") {
        return;
    }
    for (word_id, word) in lint.tree.words(id).skip(skip + 1) {
        if may_match_files(word) || indexed(word) {
            mark(
                lint,
                2184,
                Severity::Warning,
                word_id,
                "Quote this argument of `unset`, or the shell can replace it with file names.",
            );
        }
    }
}

fn indexed(word: &Word) -> bool {
    let units = flat(word);
    units.last() == Some(&Unit::Escaped(']')) && units.contains(&Unit::Char('['))
}

fn starts_with_glob(word: &Word) -> bool {
    matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with(['*', '?']))
}

fn leading(lint: &mut Lint<'_, '_>, cmd: &Command) {
    let words: Vec<&Word> = match cmd {
        Command::Call(call) => call.args.iter().skip(1).collect(),
        Command::Decl(decl) => decl
            .args
            .iter()
            .filter(|arg| arg.name.is_none())
            .filter_map(|arg| arg.value.as_ref())
            .collect(),
        Command::Let(_) => Vec::new(),
        _ => return,
    };
    let sums = match cmd {
        Command::Let(sums) => sums.exprs.as_slice(),
        _ => &[],
    };
    let sums = sums.iter().map(|sum| sum.pos().offset() as usize);
    let sums = sums.filter(|at| {
        let rest = lint.tree.src.get(*at..).unwrap_or_default();
        rest.starts_with(['*', '?'])
    });
    let globs: Vec<usize> = words
        .into_iter()
        .take_while(|word| literal(word).is_none_or(|text| text != "--"))
        .filter(|word| starts_with_glob(word))
        .map(|word| word.pos().offset() as usize)
        .chain(sums)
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
