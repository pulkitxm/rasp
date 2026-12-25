use super::Rule;
use crate::lint::file::File;
use crate::lint::folding::folds_without_error;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    BinaryOperatorExprSyntax, DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax,
    InfixOperatorExprSyntax, Keyword, MemberAccessExprSyntax, SyntaxCollection, TupleExprSyntax,
};

pub const RULE: Rule = Rule::warning("xct_specific_matcher", check).opt_in();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asserts {
    OneArgument,
    TwoArguments,
}

impl Asserts {
    const ALL: [Self; 2] = [Self::OneArgument, Self::TwoArguments];

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "one-argument-asserts" => Some(Self::OneArgument),
            "two-argument-asserts" => Some(Self::TwoArguments),
            _ => None,
        }
    }
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let asserts = configured_asserts(options).unwrap_or_else(|| {
        report.severity = RULE.severity;
        Asserts::ALL.to_vec()
    });
    for call in file.folded_nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(name) = call
            .called_expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .map(|called| called.base_name().text())
        else {
            continue;
        };
        let matcher = match name {
            "XCTAssert" | "XCTAssertTrue" | "XCTAssertFalse"
                if asserts.contains(&Asserts::OneArgument) =>
            {
                matcher_of_comparison(call, name != "XCTAssertFalse")
            }
            "XCTAssertEqual" | "XCTAssertNotEqual" if asserts.contains(&Asserts::TwoArguments) => {
                matcher_of_literal(file, call, name == "XCTAssertEqual")
            }
            _ => None,
        };
        if let Some(matcher) = matcher {
            report.at(
                call.start_position(),
                format!("Prefer the specific matcher '{matcher}' instead"),
            );
        }
    }
}

fn configured_asserts(options: &Options) -> Option<Vec<Asserts>> {
    let known = ["one-argument-asserts", "two-argument-asserts"];
    match options.names("matchers", &known) {
        Some(names) => names.iter().map(|name| Asserts::from_name(name)).collect(),
        None => Some(Asserts::ALL.to_vec()),
    }
}

fn matcher_of_comparison(
    call: FunctionCallExprSyntax<'_>,
    is_expected: bool,
) -> Option<&'static str> {
    let comparison = call
        .arguments()
        .first()?
        .expression()
        .as_::<InfixOperatorExprSyntax<'_>>()?;
    let operator = comparison
        .operator()
        .as_::<BinaryOperatorExprSyntax<'_>>()?
        .operator()
        .text();
    let needs_operator =
        needs_operator(comparison.left_operand()) || needs_operator(comparison.right_operand());
    if needs_operator || !folds_without_error(call.arguments().first()?.expression()) {
        return None;
    }
    Some(match (operator, is_expected) {
        ("==", true) | ("!=", false) => "XCTAssertEqual",
        ("!=", true) | ("==", false) => "XCTAssertNotEqual",
        ("===", true) | ("!==", false) => "XCTAssertIdentical",
        ("!==", true) | ("===", false) => "XCTAssertNotIdentical",
        _ => return None,
    })
}

fn needs_operator(operand: ExprSyntax<'_>) -> bool {
    let is_type = operand
        .as_::<MemberAccessExprSyntax<'_>>()
        .is_some_and(|access| access.decl_name().base_name().is_keyword(Keyword::SelfKw));
    let is_tuple = operand
        .as_::<TupleExprSyntax<'_>>()
        .is_some_and(|tuple| tuple.elements().len() > 1);
    is_type || is_tuple
}

fn matcher_of_literal(
    file: &File<'_>,
    call: FunctionCallExprSyntax<'_>,
    is_expected: bool,
) -> Option<&'static str> {
    let mut arguments = call.arguments().iter();
    let first = file.text(*arguments.next()?.expression());
    let second = file.text(*arguments.next()?.expression());
    let is_literal = |text| matches!(text, "true" | "false" | "nil");
    let (literal, other) = if is_literal(second) {
        (second, first)
    } else {
        (first, second)
    };
    match (literal, is_expected) {
        ("nil", true) => Some("XCTAssertNil"),
        ("nil", false) => Some("XCTAssertNotNil"),
        _ if other.contains('?') => None,
        ("true", true) | ("false", false) => Some("XCTAssertTrue"),
        ("false", true) | ("true", false) => Some("XCTAssertFalse"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with, violations};

    const RULE: &str = "xct_specific_matcher";

    #[test]
    fn the_second_literal_decides() {
        let found = violations(RULE, "{}", "XCTAssertNotEqual(true, nil)\n");
        assert_eq!(
            found[0].reason,
            "Prefer the specific matcher 'XCTAssertNotNil' instead"
        );
    }

    #[test]
    fn a_whole_comparison_is_needed() {
        for source in [
            "XCTAssert(a == b && c)\n",
            "XCTAssert(try a == b)\n",
            "XCTAssert(a == B.self)\n",
            "XCTAssert((a, b) == c)\n",
            "XCTAssert(a == b == c)\n",
            "XCTAssert(a |> b == c)\n",
        ] {
            assert!(positions(RULE, source).is_empty());
        }
    }

    #[test]
    fn matchers_can_be_selected() {
        let source = "XCTAssert(a == b)\nXCTAssertEqual(a, true)\n";
        let options = "{matchers: [one-argument-asserts]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 1)]);
        let options = "{matchers: [two-argument-asserts]}";
        assert_eq!(positions_with(RULE, options, source), [(2, 1)]);
    }
}
