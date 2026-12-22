use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::scopes::is_local_name;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, InfixOperatorExprSyntax, IntegerLiteralExprSyntax,
    MacroExpansionDeclSyntax, MacroExpansionExprSyntax, MemberAccessExprSyntax,
    OptionalChainingExprSyntax, Syntax, SyntaxCollection, TokenSyntax,
};

pub const RULE: Rule = Rule::error("empty_count", check).opt_in();

const REASON: &str = "Prefer checking `isEmpty` over comparing `count` to zero";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let only_after_dot = options.bool("only_after_dot", false);
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        let (left, right) = (comparison.left_operand(), comparison.right_operand());
        let operator = file.text(*comparison.operator());
        let (counted, operator) = if is_zero(right) {
            (left, operator)
        } else if is_zero(left) {
            (right, mirrored(operator))
        } else {
            continue;
        };
        if !matches!(operator, "==" | "!=" | "<" | ">" | "<=" | ">=") {
            continue;
        }
        let Some(name) = count_name(counted, only_after_dot) else {
            continue;
        };
        if comparison.ancestors().any(is_rule_macro) {
            continue;
        }
        report.at(name.start_position(), REASON);
        if let Some(prefix) = replacement_prefix(operator)
            && can_replace(file, comparison, counted)
        {
            let before = &file.source[counted.start_position()..name.start_position()];
            report.edit(
                name.start_position(),
                comparison.start_position()..comparison.end_position_before_trailing_trivia(),
                format!("{prefix}{before}isEmpty"),
            );
        }
    }
}

fn mirrored(operator: &str) -> &str {
    match operator {
        "<" => ">",
        ">" => "<",
        "<=" => ">=",
        ">=" => "<=",
        _ => operator,
    }
}

fn replacement_prefix(operator: &str) -> Option<&'static str> {
    match operator {
        "==" | "<=" => Some(""),
        "!=" | ">" => Some("!"),
        _ => None,
    }
}

fn is_zero(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<IntegerLiteralExprSyntax<'_>>()
        .is_some_and(|literal| {
            let text = literal.literal().text();
            let digits = ["0x", "0b", "0o"]
                .iter()
                .find_map(|prefix| text.strip_prefix(prefix))
                .unwrap_or(text);
            digits.bytes().all(|byte| matches!(byte, b'0' | b'_'))
        })
}

fn count_name<'a>(expression: ExprSyntax<'a>, only_after_dot: bool) -> Option<TokenSyntax<'a>> {
    let name = if let Some(access) = expression.as_::<MemberAccessExprSyntax<'_>>() {
        access.decl_name().base_name()
    } else {
        let name = expression.as_::<DeclReferenceExprSyntax<'_>>()?.base_name();
        if only_after_dot || is_local_name(*expression, "count") {
            return None;
        }
        name
    };
    (name.text() == "count").then_some(name)
}

fn can_replace(
    file: &File<'_>,
    comparison: InfixOperatorExprSyntax<'_>,
    counted: ExprSyntax<'_>,
) -> bool {
    let end = comparison.end_position_before_trailing_trivia();
    let has_comment = |start: usize, end: usize| !file.comments_between(start, end).is_empty();
    !has_comment(comparison.start_position(), counted.start_position())
        && !has_comment(counted.end_position_before_trailing_trivia(), end)
        && !has_optional_chain(*counted)
}

fn has_optional_chain(expression: Syntax<'_>) -> bool {
    expression.is::<OptionalChainingExprSyntax<'_>>()
        || expression.child(0).is_some_and(has_optional_chain)
}

fn is_rule_macro(node: Syntax<'_>) -> bool {
    if let Some(call) = node.as_::<MacroExpansionExprSyntax<'_>>() {
        call.macro_name().text() == "Rule"
            && call.arguments().len() == 1
            && call.trailing_closure().is_some()
            && call.additional_trailing_closures().is_empty()
    } else {
        node.as_::<MacroExpansionDeclSyntax<'_>>()
            .is_some_and(|call| {
                call.macro_name().text() == "Rule"
                    && call.arguments().len() == 1
                    && call.trailing_closure().is_some()
                    && call.additional_trailing_closures().is_empty()
            })
    }
}
