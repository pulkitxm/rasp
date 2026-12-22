use super::Rule;
use crate::lint::attributes::{attribute_name, attributes};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{EnumCaseDeclSyntax, EnumDeclSyntax, Syntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("sorted_enum_cases", check).opt_in();

const REASON: &str = "Enum cases should be sorted";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for declaration in file.nodes::<EnumDeclSyntax<'_>>() {
        if is_in_frozen_enum(*declaration) {
            continue;
        }
        let cases = declaration
            .member_block()
            .members()
            .iter()
            .filter_map(|member| member.decl().as_::<EnumCaseDeclSyntax<'_>>())
            .filter_map(|case| {
                Some((
                    case.start_position(),
                    case.elements().first()?.name().text(),
                ))
            });
        check_order(cases, report);
    }
    for case in file.nodes::<EnumCaseDeclSyntax<'_>>() {
        let elements = case
            .elements()
            .iter()
            .map(|element| (element.start_position(), element.name().text()));
        if case.elements().len() > 1 && !is_in_frozen_enum(*case) {
            check_order(elements, report);
        }
    }
}

fn is_in_frozen_enum(node: Syntax<'_>) -> bool {
    std::iter::once(node)
        .chain(node.ancestors())
        .filter_map(Syntax::as_::<EnumDeclSyntax<'_>>)
        .any(|declaration| {
            attributes(declaration.attributes())
                .filter_map(attribute_name)
                .any(|name| name == "frozen")
        })
}

fn check_order<'a>(names: impl Iterator<Item = (usize, &'a str)>, report: &mut Report<'_, '_>) {
    let names: Vec<_> = names.collect();
    let mut sorted: Vec<_> = names.iter().map(|(_, name)| *name).collect();
    sorted.sort_by_cached_key(|name| name.to_lowercase());
    for ((position, name), expected) in names.iter().zip(sorted) {
        if *name != expected {
            report.at(*position, REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "sorted_enum_cases";

    #[test]
    fn only_cases_on_a_wrong_place_are_reported() {
        assert_marked(
            RULE,
            "",
            "enum A {\n  ↓case c\n  case b\n  func d() {}\n  ↓case A\n  case d(Int), D\n}",
        );
    }

    #[test]
    fn a_frozen_enum_keeps_its_order() {
        assert_marked(
            RULE,
            "",
            "@frozen enum A {\n  case b, a\n  enum C { case e, d }\n  case a\n}",
        );
    }

    #[test]
    fn cases_in_a_compiler_condition_are_only_compared_within_a_line() {
        let source = "enum A {\n  case c\n  #if B\n  case ↓b, ↓a\n  case a\n  #endif\n}";
        assert_marked(RULE, "", source);
    }
}
