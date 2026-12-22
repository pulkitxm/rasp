use super::Rule;
use crate::lint::file::File;
use crate::lint::geometry::{self, Replacement};
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("legacy_cggeometry_functions", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    geometry::check(file, report, replacement);
}

fn replacement(name: &str) -> Option<Replacement> {
    let found = match name {
        "CGRectContainsPoint" | "CGRectContainsRect" => Replacement::Method("contains"),
        "CGRectGetHeight" => Replacement::Property("height"),
        "CGRectGetMaxX" => Replacement::Property("maxX"),
        "CGRectGetMaxY" => Replacement::Property("maxY"),
        "CGRectGetMidX" => Replacement::Property("midX"),
        "CGRectGetMidY" => Replacement::Property("midY"),
        "CGRectGetMinX" => Replacement::Property("minX"),
        "CGRectGetMinY" => Replacement::Property("minY"),
        "CGRectGetWidth" => Replacement::Property("width"),
        "CGRectInset" => Replacement::Offset("insetBy"),
        "CGRectIntegral" => Replacement::Property("integral"),
        "CGRectIntersection" => Replacement::Method("intersection"),
        "CGRectIntersectsRect" => Replacement::Method("intersects"),
        "CGRectIsEmpty" => Replacement::Property("isEmpty"),
        "CGRectIsInfinite" => Replacement::Property("isInfinite"),
        "CGRectIsNull" => Replacement::Property("isNull"),
        "CGRectOffset" => Replacement::Offset("offsetBy"),
        "CGRectStandardize" => Replacement::Property("standardized"),
        "CGRectUnion" => Replacement::Method("union"),
        _ => return None,
    };
    Some(found)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "legacy_cggeometry_functions";

    #[test]
    fn repairs_nested_calls() {
        let source = "f(CGRectContainsPoint(CGRectOffset(a, 1, -b), c))";
        assert_eq!(positions(RULE, "", source), [(1, Some(3)), (1, Some(23))]);
        assert_eq!(
            fixed(RULE, "", source),
            "f(a.offsetBy(dx: 1, dy: -b).contains(c))"
        );
    }

    #[test]
    fn allows_other_functions() {
        assert!(positions(RULE, "", "CGRectEqualToRect(a, b)\na.CGRectUnion(b, c)").is_empty());
    }
}
