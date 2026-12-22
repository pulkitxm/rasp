use crate::ast::{Command, Word, WordPart};
use crate::lint::flow::plain;
use crate::lint::tree::Id;
use crate::lint::vars::name_span;
use crate::lint::words::{is_name, unescape};
use crate::lint::{Lint, Severity};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    for id in 0..lint.tree.len() {
        let spans = match lint.tree.node(id) {
            Node::Command(Command::Decl(_)) => declared(lint, id),
            Node::Command(Command::Call(call)) => called(&call.args, in_function(lint, id)),
            _ => continue,
        };
        for span in spans {
            lint.span(
                2155,
                Severity::Warning,
                span,
                "The declaration hides whether this command failed. Declare first, then assign",
            );
        }
    }
}

fn in_function(lint: &Lint<'_, '_>, id: Id) -> bool {
    lint.tree
        .ancestors(id)
        .any(|id| matches!(lint.tree.node(id), Node::Command(Command::Func(_))))
}

fn declared(lint: &Lint<'_, '_>, id: Id) -> Vec<(usize, usize)> {
    let Node::Command(Command::Decl(cmd)) = lint.tree.node(id) else {
        return Vec::new();
    };
    let kind = cmd.variant.value.as_str();
    let flags = cmd.args.iter().filter(|arg| arg.name.is_none());
    let fixed = in_function(lint, id) && fixes(kind, flags.filter_map(|arg| arg.value.as_ref()));
    if fixed || !names_kind(kind) {
        return Vec::new();
    }
    lint.tree
        .children(id)
        .skip(cmd.assigns.len())
        .filter_map(|id| match lint.tree.node(id) {
            Node::Assign(assign)
                if !assign.naked && assign.value.as_ref().is_some_and(substitutes) =>
            {
                Some(name_span(lint.tree, id, assign))
            }
            _ => None,
        })
        .collect()
}

fn called(args: &[Word], in_function: bool) -> Vec<(usize, usize)> {
    let mut words = args.iter();
    let mut first = words.next();
    if first.and_then(plain) == Some("builtin") {
        first = words.next();
    }
    let Some([WordPart::Lit(kind)]) = first.map(|word| word.parts.as_slice()) else {
        return Vec::new();
    };
    let kind = unescape(&kind.value, false);
    if !names_kind(&kind) || (in_function && fixes(&kind, words.clone())) {
        return Vec::new();
    }
    words
        .filter_map(|word| {
            let [WordPart::Lit(lit), rest @ ..] = word.parts.as_slice() else {
                return None;
            };
            let (name, _) = lit.value.split_once('=')?;
            let start = lit.pos.offset() as usize;
            (is_name(name) && rest.iter().any(substitution)).then(|| (start, start + name.len()))
        })
        .collect()
}

fn names_kind(kind: &str) -> bool {
    matches!(
        kind,
        "local" | "declare" | "typeset" | "export" | "readonly"
    )
}

fn substitutes(word: &Word) -> bool {
    word.parts.iter().any(substitution)
}

fn substitution(part: &WordPart) -> bool {
    match part {
        WordPart::Cmd(_) => true,
        WordPart::Double(double) => double.parts.iter().any(substitution),
        _ => false,
    }
}

fn fixes<'a>(kind: &str, words: impl Iterator<Item = &'a Word>) -> bool {
    matches!(kind, "local" | "declare" | "typeset")
        && words
            .filter_map(plain)
            .any(|flag| flag.starts_with('-') && !flag.starts_with("--") && flag.contains('r'))
}
