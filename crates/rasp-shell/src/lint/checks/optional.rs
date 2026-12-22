use super::super::tree::{Id, Tree};
use super::super::words::{is_name, param_name};
use super::quoting::assigned_name;
use super::wording::Enabled;
use super::{Lint, Severity};
use crate::ast::{Command, WordPart};
use crate::lint::fix::Edit;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let enabled = Enabled::of(lint);
    if enabled.none() {
        return;
    }
    let tree = lint.tree;
    let braces = enabled.has("require-variable-braces");
    let cases = enabled.has("add-default-case");
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Part(WordPart::Param(param))
                if braces
                    && param.short
                    && !param.naked_index()
                    && param_name(param).is_some_and(is_name)
                    && !assigned_name(tree, id, param)
                    && !is_title(tree, id) =>
            {
                let (start, stop) = tree.span(id);
                let depth = lint.depth(id);
                let fix = vec![
                    Edit::head(start, 1, "${", depth),
                    Edit::tail(stop, 0, "}", depth),
                ];
                lint.fixable(
                    2250,
                    Severity::Style,
                    (start, stop),
                    "Write `${name}` in place of `$name`.",
                    fix,
                );
            }
            Node::Command(Command::Case(case)) if cases => {
                let complete = case.items.iter().flat_map(|item| &item.patterns);
                if !complete.into_iter().any(|word| matches_all(&word.parts)) {
                    let (start, stop) = tree.span(id);
                    lint.span(
                        2249,
                        Severity::Info,
                        (start, tree.after_blanks(stop)),
                        "Add a `*)` branch for the values that no pattern matches.",
                    );
                }
            }
            _ => {}
        }
    }
}

fn is_title(tree: &Tree<'_>, id: Id) -> bool {
    tree.ancestors(id)
        .find(|id| matches!(tree.node(*id), Node::Word(_)))
        .and_then(|word| tree.parent(word))
        .is_some_and(|id| matches!(tree.node(id), Node::Command(Command::TestDecl(_))))
}

fn matches_all(parts: &[WordPart]) -> bool {
    let mut star = false;
    parts.iter().all(|part| match part {
        WordPart::Lit(lit) => {
            star |= lit.value.contains('*');
            lit.value.chars().all(|c| c == '*')
        }
        WordPart::Double(double) => double.parts.is_empty(),
        WordPart::Single(single) => single.value.is_empty(),
        _ => false,
    }) && star
}
