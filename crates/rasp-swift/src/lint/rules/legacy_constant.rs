use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax, SyntaxCollection,
    SyntaxKind,
};

pub const RULE: Rule = Rule::warning("legacy_constant", check);

const REASON: &str = "Struct-scoped constants are preferred over legacy global constants";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for reference in file.nodes::<DeclReferenceExprSyntax<'_>>() {
        let Some(constant) = constant(reference.base_name().text()) else {
            continue;
        };
        let start = reference.start_position();
        report.at(start, REASON);
        if can_be_member_access(reference) {
            let end = reference.base_name().end_position_before_trailing_trivia();
            report.edit(start, start..end, constant);
        }
    }
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(has_same_value) = pi(call) else {
            continue;
        };
        let start = call.start_position();
        report.at(start, REASON);
        let has_label = call
            .arguments()
            .iter()
            .any(|argument| argument.label().is_some());
        let Some(right) = call.right_paren().filter(|_| has_same_value && !has_label) else {
            continue;
        };
        let end = right.end_position_before_trailing_trivia();
        if call.trailing_closure().is_none() && file.comments_between(start, end).is_empty() {
            report.edit(start, start..end, "CGFloat.pi");
        }
    }
}

fn can_be_member_access(reference: DeclReferenceExprSyntax<'_>) -> bool {
    let Some(parent) = reference.parent() else {
        return true;
    };
    if let Some(member) = parent.as_::<MemberAccessExprSyntax<'_>>() {
        return member.decl_name().id() != reference.id();
    }
    !matches!(
        parent.kind(),
        SyntaxKind::IfConfigClause | SyntaxKind::KeyPathPropertyComponent
    )
}

fn pi(call: FunctionCallExprSyntax<'_>) -> Option<bool> {
    let argument = call.arguments().only()?.expression();
    let argument = argument.as_::<DeclReferenceExprSyntax<'_>>()?;
    let called = call.called_expression();
    let called = called.as_::<DeclReferenceExprSyntax<'_>>()?;
    match (called.base_name().text(), argument.base_name().text()) {
        ("CGFloat", "M_PI") => Some(true),
        ("Float", "M_PI") => Some(false),
        _ => None,
    }
}

fn constant(name: &str) -> Option<&'static str> {
    let constant = match name {
        "CGPointZero" => "CGPoint.zero",
        "CGRectInfinite" => "CGRect.infinite",
        "CGRectNull" => "CGRect.null",
        "CGRectZero" => "CGRect.zero",
        "CGSizeZero" => "CGSize.zero",
        "NSZeroPoint" => "NSPoint.zero",
        "NSZeroRect" => "NSRect.zero",
        "NSZeroSize" => "NSSize.zero",
        _ => return None,
    };
    Some(constant)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "legacy_constant";

    #[test]
    fn keeps_what_cannot_be_rewritten() {
        for source in [
            "Old.CGRectZero",
            "\\Old.CGRectZero",
            "CGFloat(/* half a turn */ M_PI)",
            "Float(value: M_PI)",
        ] {
            assert_eq!(positions(RULE, "", source).len(), 1);
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn keeps_a_float_of_pi_which_has_another_value() {
        assert_eq!(positions(RULE, "", "Float(M_PI)").len(), 1);
        assert_eq!(fixed(RULE, "", "Float(M_PI)"), "Float(M_PI)");
    }

    #[test]
    fn repairs_references_inside_expressions() {
        assert_eq!(
            fixed(RULE, "", "f(CGFloat(M_PI) * 2, [NSZeroRect.size])"),
            "f(CGFloat.pi * 2, [NSRect.zero.size])"
        );
    }

    #[test]
    fn allows_names_of_declarations() {
        assert!(positions(RULE, "", "let CGRectZero = 1\nf(CGRectZero: 1)").is_empty());
    }
}
