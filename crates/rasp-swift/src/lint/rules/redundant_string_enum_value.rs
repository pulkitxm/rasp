use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    EnumCaseDeclSyntax, EnumCaseElementSyntax, EnumDeclSyntax, ExprSyntax, IdentifierTypeSyntax,
    StringLiteralExprSyntax, StringSegmentSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("redundant_string_enum_value", check);

const REASON: &str = "String enum values can be omitted when they are equal to the enumcase name";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for declaration in file.nodes::<EnumDeclSyntax<'_>>() {
        if !is_string_enum(declaration) {
            continue;
        }
        let values: Vec<_> = elements(declaration)
            .filter_map(|element| Some((element, element.raw_value()?.value())))
            .collect();
        if values
            .iter()
            .all(|(element, value)| repeats_name(*element, *value))
        {
            for (_, value) in values {
                report.at(value.start_position(), REASON);
            }
        }
    }
}

fn is_string_enum(declaration: EnumDeclSyntax<'_>) -> bool {
    declaration.inheritance_clause().is_some_and(|clause| {
        clause.inherited_types().iter().any(|inherited| {
            inherited
                .type_()
                .as_::<IdentifierTypeSyntax<'_>>()
                .is_some_and(|name| name.name().text() == "String")
        })
    })
}

fn elements(declaration: EnumDeclSyntax<'_>) -> impl Iterator<Item = EnumCaseElementSyntax<'_>> {
    declaration
        .member_block()
        .members()
        .iter()
        .filter_map(|member| member.decl().as_::<EnumCaseDeclSyntax<'_>>())
        .flat_map(|case| case.elements().iter())
}

fn repeats_name(element: EnumCaseElementSyntax<'_>, value: ExprSyntax<'_>) -> bool {
    value
        .as_::<StringLiteralExprSyntax<'_>>()
        .and_then(|literal| literal.segments().only())
        .and_then(|segment| segment.as_::<StringSegmentSyntax<'_>>())
        .is_some_and(|segment| segment.content().text() == element.name().text())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "redundant_string_enum_value";

    #[test]
    fn every_value_must_be_redundant() {
        assert_marked(
            RULE,
            "",
            "enum A: B, String { case a = ↓\"a\", b, c = ↓#\"c\"# }",
        );
        assert_marked(RULE, "", "enum A: String { case a = \"a\", b = \"c\" }");
        assert_marked(RULE, "", "enum A: String { case a = \"a\", b = \"\\(b)\" }");
    }

    #[test]
    fn nested_enums_are_separate() {
        let marked = "enum A: String { case a = \"b\"\nenum B: String { case a = ↓\"a\" } }";
        assert_marked(RULE, "", marked);
        assert_marked(RULE, "", "enum A: Swift.String { case a = \"a\" }");
    }
}
