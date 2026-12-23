use super::Rule;
use crate::lint::calls::is_plain_value;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclReferenceExprSyntax, FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("legacy_constructor", check);

const REASON: &str = "Swift constructors are preferred over legacy convenience functions";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(name) = call
            .called_expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .map(|reference| reference.base_name())
        else {
            continue;
        };
        let Some((type_name, labels)) = constructor(name.text()) else {
            continue;
        };
        let position = call.start_position();
        report.at(position, REASON);
        let Some(missing) = missing_labels(call, labels) else {
            continue;
        };
        let start = name.start_position();
        report.edit(position, start..start + name.text().len(), type_name);
        for (start, label) in missing {
            report.edit(position, start..start, format!("{label}: "));
        }
    }
}

fn missing_labels(
    call: FunctionCallExprSyntax<'_>,
    labels: &'static [&'static str],
) -> Option<Vec<(usize, &'static str)>> {
    let arguments = call.arguments();
    if arguments.len() != labels.len() {
        return None;
    }
    let mut missing = Vec::new();
    for (argument, label) in arguments.iter().zip(labels) {
        if !is_plain_value(argument.expression()) {
            return None;
        }
        match argument.label() {
            None => missing.push((argument.start_position(), *label)),
            Some(written) if written.text() != *label => return None,
            Some(_) => {}
        }
    }
    Some(missing)
}

fn constructor(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    const POINT: &[&str] = &["x", "y"];
    const SIZE: &[&str] = &["width", "height"];
    const RECT: &[&str] = &["x", "y", "width", "height"];
    const INSETS: &[&str] = &["top", "left", "bottom", "right"];
    let found = match name {
        "CGPointMake" => ("CGPoint", POINT),
        "CGRectMake" => ("CGRect", RECT),
        "CGSizeMake" => ("CGSize", SIZE),
        "CGVectorMake" => ("CGVector", ["dx", "dy"].as_slice()),
        "NSEdgeInsetsMake" => ("NSEdgeInsets", INSETS),
        "NSMakePoint" => ("NSPoint", POINT),
        "NSMakeRange" => ("NSRange", ["location", "length"].as_slice()),
        "NSMakeRect" => ("NSRect", RECT),
        "NSMakeSize" => ("NSSize", SIZE),
        "UIEdgeInsetsMake" => ("UIEdgeInsets", INSETS),
        "UIOffsetMake" => ("UIOffset", ["horizontal", "vertical"].as_slice()),
        _ => return None,
    };
    Some(found)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "legacy_constructor";

    #[test]
    fn labels_arguments_after_their_comments() {
        assert_eq!(
            fixed(RULE, "", "CGPointMake(\n  1, // a\n  2\n)"),
            "CGPoint(\n  x: 1, // a\n  y: 2\n)"
        );
    }

    #[test]
    fn repairs_nested_calls() {
        assert_eq!(
            fixed(RULE, "", "CGSizeMake(NSMakeRange(1, 2).length, 3)"),
            "CGSizeMake(NSRange(location: 1, length: 2).length, 3)"
        );
    }

    #[test]
    fn keeps_arguments_whose_type_the_old_function_decided() {
        let source = "CGSizeMake(.greatestFiniteMagnitude, 40)";
        assert_eq!(fixed(RULE, "", source), source);
        assert_eq!(
            fixed(RULE, "", "CGPointMake(-1, view.frame.width)"),
            "CGPoint(x: -1, y: view.frame.width)"
        );
    }

    #[test]
    fn leaves_calls_that_do_not_fit() {
        for source in ["CGPointMake(1, 2, 3)", "CGPointMake(a: 1, b: 2)"] {
            assert_eq!(positions(RULE, "", source), [(1, Some(1))]);
            assert_eq!(fixed(RULE, "", source), source);
        }
    }
}
