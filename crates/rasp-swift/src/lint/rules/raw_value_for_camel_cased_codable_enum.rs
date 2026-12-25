use super::Rule;
use crate::lint::declarations::{inherited_names, members_with_conditional};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{EnumCaseDeclSyntax, EnumDeclSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("raw_value_for_camel_cased_codable_enum", check).opt_in();

const CODABLE_TYPES: [&str; 3] = ["Codable", "Decodable", "Encodable"];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for declaration in file.nodes::<EnumDeclSyntax<'_>>() {
        let is_checked = declaration
            .ancestors_or_self()
            .filter_map(|node| node.as_::<EnumDeclSyntax<'_>>())
            .all(is_codable_string_enum);
        if is_checked {
            check_cases(declaration, report);
        }
    }
}

fn is_codable_string_enum(declaration: EnumDeclSyntax<'_>) -> bool {
    let inherits = |names: &[&str]| {
        inherited_names(declaration.inheritance_clause()).any(|name| names.contains(&name))
    };
    inherits(&["String"]) && inherits(&CODABLE_TYPES)
}

fn check_cases(declaration: EnumDeclSyntax<'_>, report: &mut Report<'_, '_>) {
    let elements = members_with_conditional(declaration.member_block().members())
        .into_iter()
        .filter_map(|member| member.as_::<EnumCaseDeclSyntax<'_>>())
        .flat_map(|case| case.elements().iter());
    for element in elements {
        if element.raw_value().is_none() && is_camel_cased(element.name().text()) {
            report.at(
                element.name().start_position(),
                "Camel cased cases of Codable String enums should have raw values",
            );
        }
    }
}

fn is_camel_cased(name: &str) -> bool {
    name != name.to_lowercase() && name != name.to_uppercase()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "raw_value_for_camel_cased_codable_enum";

    #[test]
    fn enums_in_other_enums_are_ignored() {
        let source = "enum A { enum B: String, Codable { case cD } }\n";
        assert!(positions(RULE, source).is_empty());
        let source = "enum A: String, Codable { enum B: String, Codable { case cD } }\n";
        assert_eq!(positions(RULE, source), [(1, 58)]);
    }

    #[test]
    fn a_name_needs_both_cases() {
        let source = "enum A: String, Codable { case b1, B1, Bc, b_C = 1, d_E }\n";
        assert_eq!(positions(RULE, source), [(1, 40), (1, 53)]);
    }
}
