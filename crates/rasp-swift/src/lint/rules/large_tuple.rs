use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    GenericArgumentSyntax, IdentifierTypeSyntax, OptionalTypeSyntax, SyntaxCollection,
    TupleTypeSyntax,
};

pub const RULE: Rule = Rule::warning("large_tuple", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(2, Some(3));
    let ignores_regex = options.bool("ignore_regex", false);
    for tuple in file.nodes::<TupleTypeSyntax<'_>>() {
        if let Some((severity, _)) = levels.severity_above(tuple.elements().len())
            && !(ignores_regex && is_output_of_regex(tuple))
        {
            let limit = levels.warning;
            report.at_with(
                tuple.start_position(),
                severity,
                format!("Tuples should have at most {limit} members"),
            );
        }
    }
}

fn is_output_of_regex(tuple: TupleTypeSyntax<'_>) -> bool {
    let argument = match tuple.parent() {
        Some(parent) if parent.is::<OptionalTypeSyntax<'_>>() => parent.parent(),
        parent => parent,
    };
    argument
        .filter(|node| node.is::<GenericArgumentSyntax<'_>>())
        .and_then(|node| node.ancestors().nth(2))
        .and_then(|node| node.as_::<IdentifierTypeSyntax<'_>>())
        .is_some_and(|named| named.name().text() == "Regex")
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn only_the_output_type_of_a_regex_is_ignored() {
        let source = "let a: Regex<(A, B, C)?>\nlet b: Regex<[(A, B, C)]>\nlet c: D<(A, B, C)>";
        let found = findings("large_tuple", "ignore_regex: true", source);
        assert_eq!(found, ["2:15", "3:10"]);
    }
}
