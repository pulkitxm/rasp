use super::Rule;
use crate::lint::file::File;
use crate::lint::geometry::REASON;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclReferenceExprSyntax, FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("legacy_nsgeometry_functions", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let is_legacy = call
            .called_expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .and_then(|reference| argument_count(reference.base_name().text()))
            .is_some_and(|count| call.arguments().len() == count);
        if is_legacy {
            report.at(call.start_position(), REASON);
        }
    }
}

fn argument_count(name: &str) -> Option<usize> {
    let count = match name {
        "NSHeight" | "NSIntegralRect" | "NSIsEmptyRect" | "NSMaxX" | "NSMaxY" | "NSMidX"
        | "NSMidY" | "NSMinX" | "NSMinY" | "NSWidth" => 1,
        "NSContainsRect" | "NSEdgeInsetsEqual" | "NSEqualPoints" | "NSEqualRects"
        | "NSEqualSizes" | "NSIntersectionRect" | "NSIntersectsRect" | "NSPointInRect"
        | "NSUnionRect" => 2,
        "NSInsetRect" | "NSOffsetRect" => 3,
        _ => return None,
    };
    Some(count)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "legacy_nsgeometry_functions";

    #[test]
    fn keeps_functions_whose_members_behave_differently() {
        for source in [
            "NSWidth(a)",
            "NSIsEmptyRect(a)",
            "NSIntersectionRect(a, b)",
            "NSUnionRect(a, b)",
            "NSInsetRect(a, 5, 5)",
            "NSEqualRects(.zero, .zero)",
            "NSEdgeInsetsEqual(a, a)",
        ] {
            assert_eq!(positions(RULE, "", source), [(1, Some(1))]);
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn allows_other_numbers_of_arguments() {
        assert!(positions(RULE, "", "NSWidth(a, b)\nNSUnionRect(a)").is_empty());
    }
}
