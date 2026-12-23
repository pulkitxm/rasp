use super::Rule;
use crate::lint::calls::is_zero;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::scopes::is_local_name;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, InfixOperatorExprSyntax, MacroExpansionDeclSyntax,
    MacroExpansionExprSyntax, MemberAccessExprSyntax, Syntax, SyntaxCollection, TokenSyntax,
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

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    #[test]
    fn a_count_stays_a_count() {
        let source = "struct A { var count = 0; var b: Bool { self.count == 0 } }";
        assert_eq!(positions("empty_count", source).len(), 1);
        assert_eq!(fixed("empty_count", source), source);
    }
}
