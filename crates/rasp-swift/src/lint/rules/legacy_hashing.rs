use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    IdentifierPatternSyntax, IdentifierTypeSyntax, Keyword, MemberBlockItemSyntax,
    PatternBindingSyntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("legacy_hashing", check);

const REASON: &str = "Prefer using the `hash(into:)` function instead of overriding `hashValue`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        let specifier = variable.binding_specifier();
        if specifier.is_keyword(Keyword::Var)
            && variable
                .parent()
                .is_some_and(|parent| parent.is::<MemberBlockItemSyntax<'_>>())
            && variable.bindings().only().is_some_and(is_hash_value)
        {
            report.at(specifier.start_position(), REASON);
        }
    }
}

fn is_hash_value(binding: PatternBindingSyntax<'_>) -> bool {
    let name = binding.pattern().as_::<IdentifierPatternSyntax<'_>>();
    let type_ = binding
        .type_annotation()
        .and_then(|annotation| annotation.type_().as_::<IdentifierTypeSyntax<'_>>());
    name.is_some_and(|name| name.identifier().text() == "hashValue")
        && type_.is_some_and(|type_| type_.name().text() == "Int")
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn needs_a_single_member_of_type_int() {
        assert_eq!(
            positions(
                "legacy_hashing",
                "protocol A { var hashValue: Int { get } }"
            ),
            [(1, 14)]
        );
        assert!(positions("legacy_hashing", "struct A { let hashValue: Int }").is_empty());
        assert!(positions("legacy_hashing", "struct A { var hashValue: Int?, x: Int }").is_empty());
        assert!(positions("legacy_hashing", "func f() { var hashValue: Int { 1 } }").is_empty());
    }
}
