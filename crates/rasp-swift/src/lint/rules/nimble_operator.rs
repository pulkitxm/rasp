use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::operators::{PrecedenceGroup, infix_precedence_group};
use crate::syntax::{
    BinaryOperatorExprSyntax, DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax,
    InfixOperatorExprSyntax, MemberAccessExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("nimble_operator", check).opt_in();

struct Matcher {
    name: &'static str,
    operator: &'static str,
    negated: Option<&'static str>,
    operand: Option<&'static str>,
}

impl Matcher {
    const fn comparison(
        name: &'static str,
        operator: &'static str,
        negated: Option<&'static str>,
    ) -> Self {
        Self {
            name,
            operator,
            negated,
            operand: None,
        }
    }

    const fn constant(name: &'static str, operand: &'static str) -> Self {
        Self {
            name,
            operator: "==",
            negated: Some("!="),
            operand: Some(operand),
        }
    }
}

const MATCHERS: [Matcher; 9] = [
    Matcher::comparison("equal", "==", Some("!=")),
    Matcher::comparison("beIdenticalTo", "===", Some("!==")),
    Matcher::comparison("beGreaterThan", ">", None),
    Matcher::comparison("beGreaterThanOrEqualTo", ">=", None),
    Matcher::comparison("beLessThan", "<", None),
    Matcher::comparison("beLessThanOrEqualTo", "<=", None),
    Matcher::constant("beTrue", "true"),
    Matcher::constant("beFalse", "false"),
    Matcher::constant("beNil", "nil"),
];

struct Expectation<'a> {
    call: FunctionCallExprSyntax<'a>,
    subject: FunctionCallExprSyntax<'a>,
    is_negated: bool,
    matcher: &'static Matcher,
    matcher_call: FunctionCallExprSyntax<'a>,
}

impl<'a> Expectation<'a> {
    fn new(call: FunctionCallExprSyntax<'a>) -> Option<Self> {
        let access = call
            .called_expression()
            .as_::<MemberAccessExprSyntax<'_>>()?;
        let is_negated = match access.decl_name().base_name().text() {
            "to" => false,
            "toNot" | "notTo" => true,
            _ => return None,
        };
        let subject = access.base()?.as_::<FunctionCallExprSyntax<'_>>()?;
        if called_name(subject) != Some("expect") || call.trailing_closure().is_some() {
            return None;
        }
        let matcher_call = call
            .arguments()
            .only()?
            .expression()
            .as_::<FunctionCallExprSyntax<'_>>()?;
        let name = called_name(matcher_call)?;
        let matcher = MATCHERS.iter().find(|matcher| matcher.name == name)?;
        Some(Self {
            call,
            subject,
            is_negated,
            matcher,
            matcher_call,
        })
    }

    fn operator(&self) -> Option<&'static str> {
        if self.is_negated {
            self.matcher.negated
        } else {
            Some(self.matcher.operator)
        }
    }

    fn correct(&self, file: &File<'_>, report: &mut Report<'_, '_>) {
        let Some(operator) = self.operator() else {
            return;
        };
        if !can_be_an_operation(*self.call) || self.matcher_call.trailing_closure().is_some() {
            return;
        }
        let position = self.call.start_position();
        let start = self.subject.end_position_before_trailing_trivia();
        let end = self.call.end_position_before_trailing_trivia();
        let has_comment = |start, end| !file.comments_between(start, end).is_empty();
        let arguments = self.matcher_call.arguments();
        if let Some(operand) = self.matcher.operand {
            if arguments.is_empty() && !has_comment(start, end) {
                report.edit(position, start..end, format!(" {operator} {operand}"));
            }
            return;
        }
        let Some(argument) = arguments
            .only()
            .filter(|argument| argument.label().is_none())
        else {
            return;
        };
        let operand = argument.expression();
        let end_of_operand = operand.end_position_before_trailing_trivia();
        if has_comment(start, operand.start_position()) || has_comment(end_of_operand, end) {
            return;
        }
        let (open, close) = if needs_parentheses(operand) {
            ("(", ")")
        } else {
            ("", "")
        };
        let blanks = &file.source[operand.position()..operand.start_position()];
        report.edit(
            position,
            start..operand.start_position(),
            format!(" {operator} {blanks}{open}"),
        );
        report.edit(position, end_of_operand..end, close);
    }
}

fn called_name<'a>(call: FunctionCallExprSyntax<'a>) -> Option<&'a str> {
    let called = call
        .called_expression()
        .as_::<DeclReferenceExprSyntax<'_>>()?;
    Some(called.base_name().text())
}

fn can_be_an_operation(node: Syntax<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        SyntaxKind::TryExpr | SyntaxKind::AwaitExpr => can_be_an_operation(parent),
        kind => matches!(
            kind,
            SyntaxKind::ArrayElement
                | SyntaxKind::CodeBlockItem
                | SyntaxKind::ConditionElement
                | SyntaxKind::InitializerClause
                | SyntaxKind::LabeledExpr
                | SyntaxKind::ReturnStmt
        ),
    })
}

fn needs_parentheses(operand: ExprSyntax<'_>) -> bool {
    if let Some(operation) = operand.as_::<InfixOperatorExprSyntax<'_>>() {
        return operation
            .operator()
            .as_::<BinaryOperatorExprSyntax<'_>>()
            .and_then(|operator| infix_precedence_group(operator.operator().text()))
            .is_none_or(|group| group <= PrecedenceGroup::Comparison);
    }
    let is_loose = matches!(
        operand.kind(),
        SyntaxKind::AwaitExpr
            | SyntaxKind::TernaryExpr
            | SyntaxKind::TryExpr
            | SyntaxKind::UnsafeExpr
    );
    is_loose
        || operand
            .as_::<FunctionCallExprSyntax<'_>>()
            .and_then(Expectation::new)
            .is_some()
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let expectations = file
        .folded_nodes::<FunctionCallExprSyntax<'_>>()
        .filter_map(Expectation::new);
    for expectation in expectations {
        report.at(
            expectation.call.start_position(),
            "Prefer Nimble operator overloads over free matcher functions",
        );
        expectation.correct(file, report);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "nimble_operator";

    #[track_caller]
    fn assert_kept(source: &str) {
        assert_eq!(positions(RULE, source).len(), 1);
        assert_eq!(fixed(RULE, source), source);
    }

    #[test]
    fn loose_operands_get_parentheses() {
        for (operand, expected) in [
            ("b + c", "b + c"),
            ("b as? C", "b as? C"),
            ("b == c", "(b == c)"),
            ("b ? c : d", "(b ? c : d)"),
            ("try b", "(try b)"),
        ] {
            assert_eq!(
                fixed(RULE, &format!("expect(a).to(equal({operand}))\n")),
                format!("expect(a) == {expected}\n")
            );
        }
    }

    #[test]
    fn nested_expectations_are_corrected() {
        assert_eq!(
            fixed(RULE, "expect(a).to(equal(expect(b).toNot(beNil())))\n"),
            "expect(a) == (expect(b) != nil)\n"
        );
    }

    #[test]
    fn a_correction_never_loses_code() {
        assert_kept("expect(a).to(equal(b)).c()\n");
        assert_kept("expect(a).to(equal(b) { c })\n");
        assert_kept("expect(a).to(equal(b, c))\n");
        assert_kept("expect(a).to(beNil(/* b */))\n");
        assert_kept("expect(a) // b\n  .to(equal(c))\n");
    }

    #[test]
    fn ordering_matchers_have_no_negated_operator() {
        assert_kept("expect(a).toNot(beLessThan(b))\n");
    }
}
