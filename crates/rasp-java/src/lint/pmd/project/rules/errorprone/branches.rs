use crate::ast::{Data, Id};
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation, literal};

const IDENTICAL: Kind = ("IdenticalConditionalBranches", 3);

pub(super) fn identical(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let is_identical = match node.data {
            Data::If {
                then,
                otherwise: Some(otherwise),
                ..
            } => match (normalized(file, then), normalized(file, otherwise)) {
                (None, None) => true,
                (Some(then), Some(otherwise)) => is_same_text(file, then, otherwise),
                _ => false,
            },
            Data::Conditional {
                then, otherwise, ..
            } => is_same_text(file, tree::span(file, then), tree::span(file, otherwise)),
            _ => false,
        };
        if is_identical {
            let message = "Conditional statement ignores the condition";
            report(file, found, IDENTICAL, tree::location(file, id), message);
        }
    }
}

fn normalized(file: &File<'_>, mut statement: Id) -> Option<Span> {
    loop {
        match file.data(statement) {
            Data::EmptyStatement => return None,
            Data::Block { statements, .. } => {
                let mut runs = tree::runs(file, statements);
                match (runs.next(), runs.next()) {
                    (None, _) => return None,
                    (Some([only]), None) => statement = *only,
                    (Some([first, .., last]), None) => {
                        let start = tree::span(file, *first).0;
                        return Some((start, tree::span(file, *last).1));
                    }
                    _ => return Some(tree::span(file, statement)),
                }
            }
            _ => return Some(tree::span(file, statement)),
        }
    }
}

fn is_same_text(file: &File<'_>, one: Span, two: Span) -> bool {
    let (one, two) = (file.tokens(one.0, one.1), file.tokens(two.0, two.1));
    one.len() == two.len()
        && one.iter().zip(two).all(|(one, two)| {
            one.kind == two.kind
                && literal::unicode(file.token_text(*one))
                    == literal::unicode(file.token_text(*two))
        })
}
