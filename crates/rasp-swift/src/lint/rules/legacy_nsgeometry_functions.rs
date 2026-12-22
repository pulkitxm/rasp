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
