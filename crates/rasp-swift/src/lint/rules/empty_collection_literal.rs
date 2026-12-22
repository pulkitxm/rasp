use super::Rule;
use crate::lint::calls::compared_literals;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ArrayExprSyntax, DictionaryExprSyntax, ExprSyntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("empty_collection_literal", check).opt_in();

const REASON: &str =
    "Prefer checking `isEmpty` over comparing collection to an empty array or dictionary literal";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for (position, literal) in compared_literals(file) {
        if is_empty_collection(literal) {
            report.at(position, REASON);
        }
    }
}

fn is_empty_collection(literal: ExprSyntax<'_>) -> bool {
    literal
        .as_::<ArrayExprSyntax<'_>>()
        .is_some_and(|array| array.elements().is_empty())
        || literal
            .as_::<DictionaryExprSyntax<'_>>()
            .is_some_and(|dictionary| dictionary.content().kind() == SyntaxKind::Token)
}
