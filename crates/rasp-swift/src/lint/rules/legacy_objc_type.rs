use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclReferenceExprSyntax, IdentifierTypeSyntax, MemberTypeSyntax};

pub const RULE: Rule = Rule::warning("legacy_objc_type", check).opt_in();

const REASON: &str = "Prefer Swift value types to bridged Objective-C reference types";
const LEGACY: [&str; 25] = [
    "NSAffineTransform",
    "NSArray",
    "NSCalendar",
    "NSCharacterSet",
    "NSData",
    "NSDate",
    "NSDateComponents",
    "NSDateInterval",
    "NSDecimalNumber",
    "NSDictionary",
    "NSIndexPath",
    "NSIndexSet",
    "NSLocale",
    "NSMeasurement",
    "NSNotification",
    "NSNumber",
    "NSPersonNameComponents",
    "NSSet",
    "NSString",
    "NSTimeZone",
    "NSURL",
    "NSURLComponents",
    "NSURLQueryItem",
    "NSURLRequest",
    "NSUUID",
];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allowed = options.strings("allowed_types").unwrap_or_default();
    let is_legacy =
        |name: &str| LEGACY.contains(&name) && !allowed.iter().any(|allowed| allowed == name);
    for name in file.nodes::<IdentifierTypeSyntax<'_>>() {
        if is_legacy(name.name().text()) {
            report.at(name.start_position(), REASON);
        }
    }
    for name in file.nodes::<DeclReferenceExprSyntax<'_>>() {
        if is_legacy(name.base_name().text()) {
            report.at(name.base_name().start_position(), REASON);
        }
    }
    for member in file.nodes::<MemberTypeSyntax<'_>>() {
        if is_legacy(member.name().text())
            && member
                .base_type()
                .as_::<IdentifierTypeSyntax<'_>>()
                .is_some_and(|base| base.name().text() == "Foundation")
        {
            report.at(member.name().start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn allows_the_configured_types() {
        assert_marked(
            "legacy_objc_type",
            "{allowed_types: [NSArray]}",
            "let a: NSArray\nlet b: ↓NSString",
        );
    }
}
