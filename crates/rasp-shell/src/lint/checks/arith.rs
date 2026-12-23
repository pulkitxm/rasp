use std::collections::HashSet;

use super::super::tree::{Id, Tree};
use super::super::words::{assign_name, literal};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, SglQuoted, WordPart};
use crate::lint::depth::Depths;
use crate::lint::directive::Directives;
use crate::lint::fix::Edit;
use crate::lint::sourced::Library;
use crate::parser::{self, Lang};
use crate::walk::Node;

pub(super) fn check(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let keyed = keyed(tree);
    for id in 0..tree.len() {
        entry(lint, id, &keyed);
    }
}

fn entry(lint: &mut Lint<'_, '_>, id: Id, keyed: &HashSet<&str>) {
    let tree = lint.tree;
    match tree.node(id) {
        Node::Assign(assign) => {
            if let Some(ArithmExpr::Word(word)) = &assign.index
                && let [part @ WordPart::Arithm(sum)] = word.parts.as_slice()
                && !sum.bracket
                && !assign_name(assign).is_some_and(|name| keyed.contains(name))
            {
                let span = (part.pos().offset() as usize, part.end().offset() as usize);
                let depth = lint.depth(id) + 3;
                let fix = vec![
                    Edit::head(span.0, 3, "", depth),
                    Edit::tail(span.1, 2, "", depth),
                ];
                lint.fixable(
                    2321,
                    Severity::Style,
                    span,
                    "An array index is already arithmetic. Remove `$((` and `))`.",
                    fix,
                );
            }
        }
        Node::Arithm(ArithmExpr::Paren(_)) => paren(lint, id, keyed),
        Node::Command(Command::Let(_)) => evaluated(lint, id),
        _ => {}
    }
}

fn paren(lint: &mut Lint<'_, '_>, id: Id, keyed: &HashSet<&str>) {
    let tree = lint.tree;
    let Some(parent) = tree.parent(id) else {
        return;
    };
    match tree.node(parent) {
        Node::Arithm(ArithmExpr::Paren(_)) if counted(tree, id, keyed) => {
            unwrap(lint, 2322, tree.span(id), lint.depth(id));
        }
        Node::Assign(assign) if assign_name(assign).is_some_and(|name| keyed.contains(name)) => {}
        Node::Command(Command::Arithm(_)) | Node::List("expr") | Node::Assign(_) => {
            unwrap(lint, 2323, tree.span(id), lint.depth(id));
        }
        Node::Part(WordPart::Arithm(sum)) if !sum.bracket => {
            unwrap(lint, 2323, tree.span(id), lint.depth(id));
        }
        _ => {}
    }
}

fn evaluated(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let last = tree.children(id).last();
    let Some((word, parts)) = last.and_then(|id| tree.words(id).next()) else {
        return;
    };
    let quoted = matches!(
        parts.parts.as_slice(),
        [WordPart::Single(SglQuoted { dollar: false, .. }) | WordPart::Double(_)]
    );
    let (start, stop) = tree.span(word);
    let text = tree.text((start + 1, stop - 1));
    if !quoted || !text.contains('(') {
        return;
    }
    let text = format!("(({text}))");
    let Ok(file) = parser::parse_plain(
        (&text, 0),
        Lang::Bash,
        parser::MAX_NESTING,
        &[],
        (false, false),
    ) else {
        return;
    };
    let library = Library::default();
    let inner = Tree::new(&text, &file, &library);
    let depths = Depths::new(&inner, &Directives::default());
    let above = lint.depth(id);
    for id in 0..inner.len() {
        let double = matches!(inner.node(id), Node::Arithm(ArithmExpr::Paren(_)))
            && inner
                .parent(id)
                .is_some_and(|id| matches!(inner.node(id), Node::Arithm(ArithmExpr::Paren(_))));
        if double {
            let (from, to) = inner.span(id);
            unwrap(
                lint,
                2322,
                (start + from - 1, start + to - 1),
                above + depths.of(id) - FIRST,
            );
        }
    }
}

fn unwrap(lint: &mut Lint<'_, '_>, code: u16, span: (usize, usize), depth: usize) {
    let message = if code == 2322 {
        "These are double parentheses. Remove one pair."
    } else {
        "The whole expression needs no parentheses. Remove them."
    };
    let fix = vec![
        Edit::head(span.0, 1, "", depth),
        Edit::tail(span.1, 1, "", depth),
    ];
    lint.fixable(code, Severity::Style, span, message, fix);
}

const FIRST: usize = 5;

fn counted(tree: &Tree<'_>, id: Id, keyed: &HashSet<&str>) -> bool {
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Arithm(_) | Node::Word(_) => {}
            Node::Part(WordPart::Param(param)) if param.naked_index() => {}
            Node::Assign(assign) => {
                return !assign_name(assign).is_some_and(|name| keyed.contains(name));
            }
            Node::Part(WordPart::Arithm(_))
            | Node::Command(Command::Arithm(_))
            | Node::List("expr")
            | Node::Elem(_) => return true,
            _ => return false,
        }
    }
    false
}

fn keyed<'a>(tree: &Tree<'a>) -> HashSet<&'a str> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        if let Node::Command(Command::Decl(decl)) = tree.node(id)
            && decl.args.iter().chain(&decl.assigns).any(|arg| {
                arg.value
                    .as_ref()
                    .and_then(literal)
                    .is_some_and(|text| text.starts_with('-') && text.contains('A'))
            })
        {
            names.extend(
                decl.args
                    .iter()
                    .chain(&decl.assigns)
                    .filter_map(assign_name),
            );
        }
    }
    names
}
