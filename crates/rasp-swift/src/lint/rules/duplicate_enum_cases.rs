use rustc_hash::FxHashMap;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{EnumCaseDeclSyntax, EnumDeclSyntax, SyntaxCollection, TokenSyntax};

pub const RULE: Rule = Rule::error("duplicate_enum_cases", check);

const REASON: &str = "Enum shouldn't contain multiple cases with the same name";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for declaration in file.nodes::<EnumDeclSyntax<'_>>() {
        let mut names: FxHashMap<&str, Vec<TokenSyntax<'_>>> = FxHashMap::default();
        let cases = declaration
            .member_block()
            .members()
            .iter()
            .filter_map(|member| member.decl().as_::<EnumCaseDeclSyntax<'_>>());
        for element in cases.flat_map(|case| case.elements().iter()) {
            names
                .entry(element.name().text())
                .or_default()
                .push(element.name());
        }
        for name in names
            .into_values()
            .filter(|names| names.len() > 1)
            .flatten()
        {
            report.at(name.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn compares_the_direct_cases_of_one_enum() {
        let source = "enum A {\ncase a, b, a\nenum B { case b }\n#if X\ncase b\n#endif\nindirect case a(Int)\n}";
        assert_eq!(
            positions("duplicate_enum_cases", source),
            [(2, 6), (2, 12), (7, 15)]
        );
    }
}
