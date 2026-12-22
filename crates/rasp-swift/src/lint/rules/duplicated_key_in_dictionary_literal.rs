use rustc_hash::FxHashSet;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, DictionaryElementListSyntax, ExprSyntax, FloatLiteralExprSyntax,
    IntegerLiteralExprSyntax, MemberAccessExprSyntax, StringLiteralExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("duplicated_key_in_dictionary_literal", check);

const REASON: &str = "Dictionary literals with duplicated keys will crash at runtime";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for elements in file.nodes::<DictionaryElementListSyntax<'_>>() {
        let mut seen = FxHashSet::default();
        for element in elements.iter() {
            let key = element.key();
            if let Some(text) = comparable_text(key)
                && !seen.insert(text)
            {
                report.at(key.start_position(), REASON);
            }
        }
    }
}

fn comparable_text(key: ExprSyntax<'_>) -> Option<String> {
    if let Some(name) = key.as_::<DeclReferenceExprSyntax<'_>>() {
        return Some(name.base_name().text().to_owned());
    }
    let is_comparable = key.is::<StringLiteralExprSyntax<'_>>()
        || key.is::<IntegerLiteralExprSyntax<'_>>()
        || key.is::<FloatLiteralExprSyntax<'_>>()
        || key.is::<MemberAccessExprSyntax<'_>>();
    is_comparable.then(|| key.description())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "duplicated_key_in_dictionary_literal";

    #[test]
    fn every_repetition_is_found() {
        assert_marked(RULE, "", "[a.b: 1, ↓a.b: 2, c: [1: 1, ↓1: 2], ↓a.b: 3]");
        assert_marked(RULE, "", "[1: 1, \"1\": 2, 1.0: 3]");
    }

    #[test]
    fn keys_that_can_differ_are_ignored() {
        assert_marked(RULE, "", "[a(): 1, a(): 2, b[1]: 1, b[1]: 2]");
        assert_marked(RULE, "", "[1 + 1: 1, 1 + 1: 2, -1: 1, -1: 2]");
    }
}
