use super::Rule;
use crate::lint::declarations::declares_type;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ArrayTypeSyntax, AsExprSyntax, AttributedTypeSyntax, DictionaryTypeSyntax,
    FunctionParameterSyntax, GenericArgumentClauseSyntax, GenericSpecializationExprSyntax,
    IdentifierTypeSyntax, ImplicitlyUnwrappedOptionalTypeSyntax, IsExprSyntax, Keyword,
    MemberAccessExprSyntax, MemberTypeSyntax, MetatypeTypeSyntax, OptionalTypeSyntax,
    PatternBindingSyntax, ReturnClauseSyntax, SameTypeRequirementSyntax, Syntax, SyntaxCollection,
    SyntaxKind, TupleTypeSyntax, TypeAnnotationSyntax, TypeInitializerClauseSyntax, TypeSyntax,
    VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("syntactic_sugar", check);

#[derive(Clone, Copy)]
enum Sugar {
    Optional,
    Array,
    Dictionary,
}

impl Sugar {
    fn named(name: &str) -> Option<Self> {
        match name {
            "Optional" => Some(Self::Optional),
            "Array" => Some(Self::Array),
            "Dictionary" => Some(Self::Dictionary),
            _ => None,
        }
    }

    const fn reason(self) -> &'static str {
        match self {
            Self::Optional => {
                "Shorthand syntactic sugar should be used, i.e. Int? instead of Optional<Int>"
            }
            Self::Array => {
                "Shorthand syntactic sugar should be used, i.e. [Int] instead of Array<Int>"
            }
            Self::Dictionary => {
                "Shorthand syntactic sugar should be used, i.e. [String: Int] instead of Dictionary<String, Int>"
            }
        }
    }
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let types = file
        .nodes::<TypeAnnotationSyntax<'_>>()
        .map(|node| *node.type_())
        .chain(
            file.nodes::<FunctionParameterSyntax<'_>>()
                .map(|node| *node.type_()),
        )
        .chain(
            file.nodes::<ReturnClauseSyntax<'_>>()
                .map(|node| *node.type_()),
        )
        .chain(
            file.folded_nodes::<AsExprSyntax<'_>>()
                .map(|node| *node.type_()),
        )
        .chain(
            file.folded_nodes::<IsExprSyntax<'_>>()
                .map(|node| *node.type_()),
        )
        .chain(
            file.nodes::<TypeInitializerClauseSyntax<'_>>()
                .map(|node| *node.value()),
        )
        .chain(
            file.nodes::<AttributedTypeSyntax<'_>>()
                .map(|node| *node.base_type()),
        )
        .chain(
            file.nodes::<SameTypeRequirementSyntax<'_>>()
                .flat_map(|node| [node.left_type(), node.right_type()]),
        );
    for type_ in types {
        check_type(file, type_, report);
    }
    for node in file.nodes::<GenericSpecializationExprSyntax<'_>>() {
        check_expression(file, node, report);
    }
}

fn check_expression<'a>(
    file: &File<'a>,
    node: GenericSpecializationExprSyntax<'a>,
    report: &mut Report<'_, '_>,
) {
    let member = node
        .parent()
        .and_then(|parent| parent.as_::<MemberAccessExprSyntax<'_>>());
    if member.is_some_and(|member| {
        matches!(
            member.decl_name().base_name().text(),
            "self" | "Type" | "none" | "Index"
        )
    }) {
        return;
    }
    let name = node.expression().trimmed_description();
    let clause = node.generic_argument_clause();
    match Sugar::named(name.strip_prefix("Swift.").unwrap_or(&name)) {
        Some(sugar) => check_sugar(file, *node, sugar, clause, report),
        None => check_first_argument(file, clause, report),
    };
}

fn check_type<'a>(file: &File<'a>, type_: Syntax<'a>, report: &mut Report<'_, '_>) -> bool {
    if let Some(optional) = type_.as_::<OptionalTypeSyntax<'_>>() {
        return check_type(file, *optional.wrapped_type(), report);
    }
    if let Some(name) = type_.as_::<IdentifierTypeSyntax<'_>>() {
        let Some(clause) = name.generic_argument_clause() else {
            return false;
        };
        return match Sugar::named(name.name().text()) {
            Some(sugar) => check_sugar(file, type_, sugar, clause, report),
            None => check_first_argument(file, clause, report),
        };
    }
    let Some(member) = type_.as_::<MemberTypeSyntax<'_>>() else {
        return false;
    };
    let is_in_swift = member
        .base_type()
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|base| base.name().text() == "Swift");
    match (
        Sugar::named(member.name().text()),
        member.generic_argument_clause(),
    ) {
        (Some(sugar), Some(clause)) if is_in_swift => {
            check_sugar(file, type_, sugar, clause, report)
        }
        _ => false,
    }
}

fn check_first_argument<'a>(
    file: &File<'a>,
    clause: GenericArgumentClauseSyntax<'a>,
    report: &mut Report<'_, '_>,
) -> bool {
    clause
        .arguments()
        .iter()
        .any(|argument| check_type(file, argument.argument(), report))
}

fn check_sugar<'a>(
    file: &File<'a>,
    node: Syntax<'a>,
    sugar: Sugar,
    clause: GenericArgumentClauseSyntax<'a>,
    report: &mut Report<'_, '_>,
) -> bool {
    let arguments = clause.arguments();
    let (Some(first), Some(last)) = (arguments.first(), arguments.last()) else {
        return false;
    };
    if matches!(sugar, Sugar::Dictionary) && first.trailing_comma().is_none() {
        return false;
    }
    report.at(node.start_position(), sugar.reason());
    fix(file, node, sugar, clause, report);
    check_type(file, first.argument(), report);
    if arguments.len() > 1 {
        check_type(file, last.argument(), report);
    }
    true
}

fn fix<'a>(
    file: &File<'a>,
    node: Syntax<'a>,
    sugar: Sugar,
    clause: GenericArgumentClauseSyntax<'a>,
    report: &mut Report<'_, '_>,
) {
    let mut arguments = clause.arguments().iter();
    let (Some(first), second, None) = (arguments.next(), arguments.next(), arguments.next()) else {
        return;
    };
    let last = match (sugar, second) {
        (Sugar::Dictionary, Some(second)) => second.argument(),
        (Sugar::Array | Sugar::Optional, None) => first.argument(),
        _ => return,
    };
    let (Some(first_type), Some(_)) = (
        first.argument().as_::<TypeSyntax<'_>>(),
        last.as_::<TypeSyntax<'_>>(),
    ) else {
        return;
    };
    let (open, close) = match sugar {
        Sugar::Array | Sugar::Dictionary => ("[", "]"),
        Sugar::Optional if is_postfixable(first_type) => ("", "?"),
        Sugar::Optional => ("(", ")?"),
    };
    let mut edits = vec![
        (
            node.start_position()..clause.left_angle().end_position(),
            open,
        ),
        (
            last.end_position_before_trailing_trivia()
                ..clause.right_angle().end_position_before_trailing_trivia(),
            close,
        ),
    ];
    if let (Sugar::Dictionary, Some(comma)) = (sugar, first.trailing_comma()) {
        edits.push((
            first.argument().end_position_before_trailing_trivia()..comma.end_position(),
            ": ",
        ));
    }
    let loses_comments = edits
        .iter()
        .any(|(range, _)| !file.comments_between(range.start, range.end).is_empty());
    let changes_default = matches!(sugar, Sugar::Optional) && is_variable_without_value(node);
    if !loses_comments && !is_in_case_pattern(node) && !changes_default && !redeclares_sugar(file) {
        for (range, text) in edits {
            report.edit(node.start_position(), range, text);
        }
    }
}

fn redeclares_sugar(file: &File<'_>) -> bool {
    declares_type(file, |name| {
        Sugar::named(name).is_some() || name == "ImplicitlyUnwrappedOptional"
    })
}

fn is_variable_without_value(node: Syntax<'_>) -> bool {
    let binding = node
        .ancestors()
        .find_map(|ancestor| ancestor.as_::<TypeAnnotationSyntax<'_>>())
        .and_then(|annotation| annotation.parent())
        .and_then(|parent| parent.as_::<PatternBindingSyntax<'_>>());
    binding.is_some_and(|binding| {
        binding.initializer().is_none()
            && binding
                .ancestors()
                .find_map(|ancestor| ancestor.as_::<VariableDeclSyntax<'_>>())
                .is_some_and(|variable| variable.binding_specifier().is_keyword(Keyword::Var))
    })
}

fn is_in_case_pattern(node: Syntax<'_>) -> bool {
    node.ancestors()
        .take_while(|owner| !matches!(owner.kind(), SyntaxKind::CodeBlockItem))
        .any(|owner| owner.kind() == SyntaxKind::ExpressionPattern)
}

fn is_postfixable(type_: TypeSyntax<'_>) -> bool {
    type_.is::<IdentifierTypeSyntax<'_>>()
        || type_.is::<MemberTypeSyntax<'_>>()
        || type_.is::<MetatypeTypeSyntax<'_>>()
        || type_.is::<OptionalTypeSyntax<'_>>()
        || type_.is::<ImplicitlyUnwrappedOptionalTypeSyntax<'_>>()
        || type_.is::<ArrayTypeSyntax<'_>>()
        || type_.is::<DictionaryTypeSyntax<'_>>()
        || type_.is::<TupleTypeSyntax<'_>>()
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "syntactic_sugar";

    #[test]
    fn wraps_types_that_cannot_take_a_question_mark() {
        for (source, expected) in [
            ("let a: Optional<() -> Void>", "let a: (() -> Void)?"),
            ("let a: Optional<any P>", "let a: (any P)?"),
            ("let a: Optional<A & B>", "let a: (A & B)?"),
            ("let a: Optional<Array<Int>>", "let a: [Int]?"),
        ] {
            assert_eq!(fixed(RULE, "", source), expected);
        }
    }

    #[test]
    fn keeps_comments_and_repairs_the_types_inside() {
        assert_eq!(
            fixed(RULE, "", "let a: Array<Array<Int> /* a */>"),
            "let a: Array<[Int] /* a */>"
        );
        assert_eq!(
            fixed(RULE, "", "let a: Array<(Int) -> Array<Int>>"),
            "let a: [(Int) -> [Int]]"
        );
    }

    #[test]
    fn leaves_a_wrong_number_of_arguments() {
        let source = "let a: Array<Int, Int>";
        assert_eq!(positions(RULE, "", source), [(1, Some(8))]);
        assert_eq!(fixed(RULE, "", source), source);
    }

    #[test]
    fn a_pattern_keeps_the_name_of_the_type() {
        for source in [
            "if case Optional<Int>.some(let v) = i as? Int { f(v) }",
            "guard case Optional<Any>.some = i else { return }",
            "switch i { case Optional<Int>.none: f() }",
        ] {
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn keeps_types_whose_short_spelling_means_something_else() {
        for source in [
            "struct S { var a: Optional<Int> }",
            "@Once var x: Optional<Int>",
            "struct A { struct Array<T> {}; let a: Array<Int> }",
            "func f<Optional>(a: Optional<Int>) {}",
        ] {
            assert_eq!(
                crate::lint::testing::fixed("syntactic_sugar", source),
                source
            );
        }
        assert_eq!(
            crate::lint::testing::fixed("syntactic_sugar", "let a: Optional<Int> = 1"),
            "let a: Int? = 1"
        );
        assert_eq!(
            crate::lint::testing::fixed("syntactic_sugar", "var a: Array<Int>"),
            "var a: [Int]"
        );
    }
}
