use super::Rule;
use crate::lint::declarations::{inherited_names, members_with_conditional};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{EnumCaseDeclSyntax, EnumDeclSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("explicit_enum_raw_value", check).opt_in();

const REASON: &str = "Enums should be explicitly assigned their raw values";
const RAW_TYPES: [&str; 19] = [
    "CGFloat",
    "Decimal",
    "Double",
    "Float",
    "Float80",
    "Int",
    "Int16",
    "Int32",
    "Int64",
    "Int8",
    "NSDecimalNumber",
    "NSInteger",
    "NSNumber",
    "String",
    "UInt",
    "UInt16",
    "UInt32",
    "UInt64",
    "UInt8",
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for declaration in file.nodes::<EnumDeclSyntax<'_>>() {
        if !has_raw_type(declaration) {
            continue;
        }
        let elements = members_with_conditional(declaration.member_block().members())
            .into_iter()
            .filter_map(|member| member.as_::<EnumCaseDeclSyntax<'_>>())
            .flat_map(|case| case.elements().iter());
        for element in elements {
            if element.raw_value().is_none() {
                report.at(element.name().start_position(), REASON);
            }
        }
    }
}

fn has_raw_type(declaration: EnumDeclSyntax<'_>) -> bool {
    inherited_names(declaration.inheritance_clause()).any(|name| RAW_TYPES.contains(&name))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "explicit_enum_raw_value";

    #[test]
    fn only_known_raw_types_count() {
        assert!(positions(RULE, "enum A: Character { case b }\n").is_empty());
        assert!(positions(RULE, "enum A: Swift.Int { case b }\n").is_empty());
        assert_eq!(positions(RULE, "enum A: B, UInt8 { case c }\n"), [(1, 25)]);
    }

    #[test]
    fn cases_of_nested_enums_belong_to_the_nested_enum() {
        let source = "enum A: Int { enum B { case c }; case d }\n";
        assert_eq!(positions(RULE, source), [(1, 39)]);
    }
}
