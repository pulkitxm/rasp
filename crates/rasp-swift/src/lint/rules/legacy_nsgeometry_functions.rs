use super::Rule;
use crate::lint::file::File;
use crate::lint::geometry::{self, Replacement};
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("legacy_nsgeometry_functions", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    geometry::check(file, report, replacement);
}

fn replacement(name: &str) -> Option<Replacement> {
    let found = match name {
        "NSContainsRect" => Replacement::Method("contains"),
        "NSEdgeInsetsEqual" | "NSEqualPoints" | "NSEqualRects" | "NSEqualSizes" => {
            Replacement::Equality
        }
        "NSHeight" => Replacement::Property("height"),
        "NSInsetRect" => Replacement::Offset("insetBy"),
        "NSIntegralRect" => Replacement::Property("integral"),
        "NSIntersectionRect" => Replacement::Method("intersection"),
        "NSIntersectsRect" => Replacement::Method("intersects"),
        "NSIsEmptyRect" => Replacement::Property("isEmpty"),
        "NSMaxX" => Replacement::Property("maxX"),
        "NSMaxY" => Replacement::Property("maxY"),
        "NSMidX" => Replacement::Property("midX"),
        "NSMidY" => Replacement::Property("midY"),
        "NSMinX" => Replacement::Property("minX"),
        "NSMinY" => Replacement::Property("minY"),
        "NSOffsetRect" => Replacement::Offset("offsetBy"),
        "NSPointInRect" => Replacement::MethodOfSecond("contains"),
        "NSUnionRect" => Replacement::Method("union"),
        "NSWidth" => Replacement::Property("width"),
        _ => return None,
    };
    Some(found)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "legacy_nsgeometry_functions";

    #[test]
    fn adds_parentheses_where_they_are_needed() {
        for (source, expected) in [
            ("NSWidth(a ?? b)", "(a ?? b).width"),
            ("!NSEqualRects(a, b)", "!(a == b)"),
            ("NSEqualRects(a, b) && c", "a == b && c"),
            ("NSEqualRects(a, b) == c", "(a == b) == c"),
            ("NSEqualRects(a, b ? c : d)", "a == (b ? c : d)"),
        ] {
            assert_eq!(fixed(RULE, "", source), expected);
        }
    }

    #[test]
    fn repairs_nested_calls() {
        assert_eq!(
            fixed(RULE, "", "NSInsetRect(NSUnionRect(a, b), NSWidth(c), 1)"),
            "a.union(b).insetBy(dx: c.width, dy: 1)"
        );
        assert_eq!(fixed(RULE, "", "NSPointInRect(a, b)"), "b.contains(a)");
    }

    #[test]
    fn keeps_calls_that_cannot_be_rewritten() {
        for source in [
            "NSWidth(/* a */ b)",
            "NSWidth(.zero)",
            "NSContainsRect(a, .zero)",
            "NSWidth(a) { b }",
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
