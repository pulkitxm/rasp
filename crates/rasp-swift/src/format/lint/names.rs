use rustc_hash::FxHashSet;

use super::{Report, has_test_attribute, imports_a_test_library, is_inside};
use crate::characters::split_first_character;
use crate::format::convenience::contains_modifier;
use crate::lint::declarations::members_with_conditional;
use crate::lint::file::File;
use crate::syntax::{
    ActorDeclSyntax, AssociatedTypeDeclSyntax, ClassDeclSyntax, ClosureParameterClauseSyntax,
    ClosureParameterSyntax, ClosureShorthandParameterListSyntax, ClosureSignatureSyntax,
    EnumCaseElementSyntax, EnumCaseParameterSyntax, EnumDeclSyntax, FunctionDeclSyntax,
    FunctionParameterSyntax, GenericParameterSyntax, IdentifierPatternSyntax, IdentifierTypeSyntax,
    Keyword, OptionalBindingConditionSyntax, PrecedenceGroupDeclSyntax, ProtocolDeclSyntax,
    ReturnClauseSyntax, StructDeclSyntax, SyntaxCollection, SyntaxKind, TokenKind, TokenSyntax,
    TupleTypeSyntax, TypeAliasDeclSyntax, VariableDeclSyntax,
};

fn check_camel_case(
    name: TokenSyntax<'_>,
    allows_underscores: bool,
    kind: &str,
    report: &mut Report,
) {
    let text = name.text();
    let Some((_, rest)) = split_first_character(text) else {
        return;
    };
    let is_identifier = name.token_kind() == TokenKind::Identifier;
    let has_underscore = rest.contains('_') && !allows_underscores;
    if is_identifier
        && (has_underscore || text.starts_with(|first: char| first.is_ascii_uppercase()))
    {
        report.at(
            name.start_position(),
            format!("rename the {kind} '{text}' using lowerCamelCase"),
        );
    }
}

fn is_void(clause: ReturnClauseSyntax<'_>) -> bool {
    let type_ = clause.type_();
    type_
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|name| name.name().text() == "Void")
        || type_
            .as_::<TupleTypeSyntax<'_>>()
            .is_some_and(|tuple| tuple.elements().is_empty())
}

fn test_methods(file: &File<'_>) -> FxHashSet<usize> {
    if !imports_a_test_library(file.root.statements()) {
        return FxHashSet::default();
    }
    file.nodes::<ClassDeclSyntax<'_>>()
        .flat_map(|class| members_with_conditional(class.member_block().members()))
        .filter_map(|member| member.as_::<FunctionDeclSyntax<'_>>())
        .filter(|function| {
            let signature = function.signature();
            function.name().text().starts_with("test")
                && signature.parameter_clause().parameters().is_empty()
                && signature.return_clause().is_none_or(is_void)
        })
        .map(|function| function.start_position())
        .collect()
}

fn bound_kind(specifier: TokenSyntax<'_>) -> &'static str {
    if specifier.is_keyword(Keyword::Var) {
        "variable"
    } else {
        "constant"
    }
}

fn check_closures(file: &File<'_>, report: &mut Report) {
    const KIND: &str = "closure parameter";
    for signature in file.nodes::<ClosureSignatureSyntax<'_>>() {
        let Some(clause) = signature.parameter_clause() else {
            continue;
        };
        if let Some(list) = clause.as_::<ClosureShorthandParameterListSyntax<'_>>() {
            for parameter in list.iter() {
                check_camel_case(parameter.name(), false, KIND, report);
            }
        }
        if let Some(clause) = clause.as_::<ClosureParameterClauseSyntax<'_>>() {
            for parameter in clause.parameters().iter() {
                check_camel_case(parameter.first_name(), false, KIND, report);
                if let Some(name) = parameter.second_name() {
                    check_camel_case(name, false, KIND, report);
                }
            }
        }
    }
}

fn check_functions(file: &File<'_>, report: &mut Report) {
    let tests = test_methods(file);
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if contains_modifier(function.modifiers(), &[Keyword::Override]) {
            continue;
        }
        let is_test =
            tests.contains(&function.start_position()) || has_test_attribute(function.attributes());
        check_camel_case(function.name(), is_test, "function", report);
        for parameter in function.signature().parameter_clause().parameters().iter() {
            check_camel_case(parameter.first_name(), false, "argument label", report);
            if let Some(name) = parameter.second_name() {
                check_camel_case(name, false, "function parameter", report);
            }
        }
    }
}

pub fn always_use_lower_camel_case(file: &File<'_>, report: &mut Report) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if contains_modifier(variable.modifiers(), &[Keyword::Override]) {
            continue;
        }
        let kind = bound_kind(variable.binding_specifier());
        for binding in variable.bindings().iter() {
            if let Some(pattern) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>() {
                check_camel_case(pattern.identifier(), false, kind, report);
            }
        }
    }
    for condition in file.nodes::<OptionalBindingConditionSyntax<'_>>() {
        if let Some(pattern) = condition.pattern().as_::<IdentifierPatternSyntax<'_>>() {
            let kind = bound_kind(condition.binding_specifier());
            check_camel_case(pattern.identifier(), false, kind, report);
        }
    }
    check_closures(file, report);
    check_functions(file, report);
    for case in file.nodes::<EnumCaseElementSyntax<'_>>() {
        if !is_inside(*case, &[SyntaxKind::EnumCaseElement]) {
            check_camel_case(case.name(), false, "enum case", report);
        }
    }
}

pub fn identifiers_must_be_ascii(file: &File<'_>, report: &mut Report) {
    for pattern in file.nodes::<IdentifierPatternSyntax<'_>>() {
        let name = pattern.identifier().text();
        let others: Vec<String> = name
            .chars()
            .filter(|character| !character.is_ascii())
            .map(String::from)
            .collect();
        if !others.is_empty() {
            report.at(
                pattern.start_position(),
                format!(
                    "remove non-ASCII characters from '{name}': {}",
                    others.join(", ")
                ),
            );
        }
    }
}

macro_rules! names {
    ($file:expr, $($kind:ident),+) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(|node| node.name())))+
    };
}

macro_rules! inner_names {
    ($file:expr, $($kind:ident),+) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(|node| {
            node.second_name().unwrap_or_else(|| node.first_name())
        })))+
    };
}

pub fn no_leading_underscores(file: &File<'_>, report: &mut Report) {
    let cases = file
        .nodes::<EnumCaseParameterSyntax<'_>>()
        .filter_map(|node| node.second_name().or_else(|| node.first_name()));
    let patterns = file
        .nodes::<IdentifierPatternSyntax<'_>>()
        .map(|node| node.identifier());
    let all = names!(
        file,
        AssociatedTypeDeclSyntax,
        ClassDeclSyntax,
        EnumCaseElementSyntax,
        EnumDeclSyntax,
        FunctionDeclSyntax,
        GenericParameterSyntax,
        PrecedenceGroupDeclSyntax,
        ProtocolDeclSyntax,
        StructDeclSyntax,
        TypeAliasDeclSyntax
    )
    .chain(inner_names!(
        file,
        ClosureParameterSyntax,
        FunctionParameterSyntax
    ))
    .chain(cases)
    .chain(patterns);
    for name in all {
        let text = name.text();
        if text.starts_with('_') && text.len() > 1 {
            report.at(
                name.start_position(),
                format!("remove the leading '_' from the name '{text}'"),
            );
        }
    }
}

macro_rules! types {
    ($file:expr, $($kind:ident $name:literal),+) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(|node| ($name, node.name()))))+
    };
}

pub fn type_names_should_be_capitalized(file: &File<'_>, report: &mut Report) {
    let types = types!(
        file,
        ActorDeclSyntax "actor",
        AssociatedTypeDeclSyntax "associated type",
        ClassDeclSyntax "class",
        EnumDeclSyntax "enum",
        ProtocolDeclSyntax "protocol",
        StructDeclSyntax "struct",
        TypeAliasDeclSyntax "type alias"
    );
    for (kind, name) in types {
        let text = name.text();
        let bare = text.trim_start_matches('_');
        let Some(first) = bare.chars().next() else {
            continue;
        };
        let capital: String = first.to_uppercase().collect();
        if capital == first.to_string() {
            continue;
        }
        let underscores = "_".repeat(text.len() - bare.len());
        let rest = bare.get(first.len_utf8()..).unwrap_or_default();
        report.at(
            name.start_position(),
            format!(
                "rename the {kind} '{text}' using UpperCamelCase; for example, '{underscores}{capital}{rest}'"
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::{assert_found, findings};

    fn places(rule: &str, source: &str) -> Vec<(usize, usize)> {
        findings(rule, source)
            .into_iter()
            .map(|(line, column, _)| (line, column))
            .collect()
    }

    #[test]
    fn names_in_another_case_are_found_with_their_kind() {
        let source = "let Width = 1\nvar big_wall = 1\noverride var Color: Int\nfunc Paint(Wall Color_a: Int) {}\nenum A { case Red }\nif let Found = a {}\nb { Wall, c in }\nb { (D_e f_g: Int) in }\nlet _a = 1\n";
        assert_found(
            "AlwaysUseLowerCamelCase",
            source,
            &[
                (1, 5, "rename the constant 'Width' using lowerCamelCase"),
                (2, 5, "rename the variable 'big_wall' using lowerCamelCase"),
                (4, 6, "rename the function 'Paint' using lowerCamelCase"),
                (
                    4,
                    12,
                    "rename the argument label 'Wall' using lowerCamelCase",
                ),
                (
                    4,
                    17,
                    "rename the function parameter 'Color_a' using lowerCamelCase",
                ),
                (5, 15, "rename the enum case 'Red' using lowerCamelCase"),
                (6, 8, "rename the constant 'Found' using lowerCamelCase"),
                (
                    7,
                    5,
                    "rename the closure parameter 'Wall' using lowerCamelCase",
                ),
                (
                    8,
                    6,
                    "rename the closure parameter 'D_e' using lowerCamelCase",
                ),
                (
                    8,
                    10,
                    "rename the closure parameter 'f_g' using lowerCamelCase",
                ),
            ],
        );
    }

    #[test]
    fn a_test_may_have_underscores_in_its_name() {
        let class = "class Tests {\n  func test_a() {}\n  func test_b(c: Int) {}\n  func test_d() -> Int { 1 }\n  func test_e() -> Void {}\n  #if DEBUG\n    func test_f() {}\n  #endif\n}\n";
        let rule = "AlwaysUseLowerCamelCase";
        assert_eq!(
            places(rule, &format!("import XCTest\n{class}")),
            [(4, 8), (5, 8)]
        );
        assert_eq!(places(rule, class).len(), 5);
        let source =
            "@Test func a_b() {}\n@Testing.Test func c_d() {}\n@Other.Test func e_f() {}\n";
        assert_eq!(places(rule, source), [(3, 18)]);
    }

    #[test]
    fn letters_outside_ascii_are_listed() {
        assert_found(
            "IdentifiersMustBeASCII",
            "let gr\u{f6}\u{df}e = 1\n",
            &[(
                1,
                5,
                "remove non-ASCII characters from 'gr\u{f6}\u{df}e': \u{f6}, \u{df}",
            )],
        );
    }

    #[test]
    fn a_leading_underscore_is_found_in_every_name() {
        let source = "let _a = 1\nlet _ = 2\nfunc _b(_ _c: Int, _d: Int, e _: Int) {}\nstruct _E<_F> {}\nenum G { case _h(_i: Int) }\nj { (_k: Int) in }\ntypealias _L = Int\n";
        assert_eq!(
            places("NoLeadingUnderscores", source),
            [
                (1, 5),
                (3, 6),
                (3, 11),
                (3, 20),
                (4, 8),
                (4, 11),
                (5, 15),
                (5, 18),
                (6, 6),
                (7, 11)
            ]
        );
    }

    #[test]
    fn a_line_end_of_windows_counts_once() {
        let source = "/** a\n * b. */\n\nlet _a = 1\nlet _b = 1\n";
        let expected = [(4, 5), (5, 5)];
        assert_eq!(places("NoLeadingUnderscores", source), expected);
        let source = source.replace('\n', "\r\n");
        assert_eq!(places("NoLeadingUnderscores", &source), expected);
    }

    #[test]
    fn a_type_starts_with_a_capital_letter() {
        let source = "struct wall {}\nclass _wall {}\nenum Color {}\nprotocol painter { associatedtype color }\ntypealias a = Int\nactor b {}\nstruct `self` {}\n";
        assert_found(
            "TypeNamesShouldBeCapitalized",
            source,
            &[
                (
                    1,
                    8,
                    "rename the struct 'wall' using UpperCamelCase; for example, 'Wall'",
                ),
                (
                    2,
                    7,
                    "rename the class '_wall' using UpperCamelCase; for example, '_Wall'",
                ),
                (
                    4,
                    10,
                    "rename the protocol 'painter' using UpperCamelCase; for example, 'Painter'",
                ),
                (
                    4,
                    35,
                    "rename the associated type 'color' using UpperCamelCase; for example, 'Color'",
                ),
                (
                    5,
                    11,
                    "rename the type alias 'a' using UpperCamelCase; for example, 'A'",
                ),
                (
                    6,
                    7,
                    "rename the actor 'b' using UpperCamelCase; for example, 'B'",
                ),
            ],
        );
    }
}
