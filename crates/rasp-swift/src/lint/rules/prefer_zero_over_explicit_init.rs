use super::Rule;
use crate::lint::calls::{called_function, is_zero};
use crate::lint::declarations::declares_type;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExprSyntax, FloatLiteralExprSyntax, FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("prefer_zero_over_explicit_init", check).opt_in();

const REASON: &str =
    "Prefer `.zero` over explicit init with zero parameters (e.g. `CGPoint(x: 0, y: 0)`)";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(name) = called_function(call) else {
            continue;
        };
        let labels: &[&str] = match name.text() {
            "CGPoint" => &["x", "y"],
            "CGRect" => &["x", "y", "width", "height"],
            "CGSize" => &["width", "height"],
            "CGVector" => &["dx", "dy"],
            "UIEdgeInsets" => &["top", "left", "bottom", "right"],
            _ => continue,
        };
        let arguments = call.arguments();
        let has_labels = arguments
            .iter()
            .map(|argument| argument.label().map_or("", |label| label.text()))
            .eq(labels.iter().copied());
        if !has_labels
            || !arguments
                .iter()
                .all(|argument| is_zero_number(argument.expression()))
        {
            continue;
        }
        let position = call.start_position();
        report.at(position, REASON);
        let start = name.end_position_before_trailing_trivia();
        let end = call.end_position_before_trailing_trivia();
        if call.trailing_closure().is_none()
            && file.comments_between(start, end).is_empty()
            && !declares_type(file, |declared| declared == name.text())
        {
            report.edit(position, start..end, ".zero");
        }
    }
}

fn is_zero_number(expression: ExprSyntax<'_>) -> bool {
    is_zero(expression)
        || expression
            .as_::<FloatLiteralExprSyntax<'_>>()
            .and_then(|literal| literal.literal().text().replace('_', "").parse().ok())
            .is_some_and(|value: f64| value == 0.0)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_other_code_in_place() {
        assert_eq!(
            fixed(
                "prefer_zero_over_explicit_init",
                "_ = CGPoint(x: 0, /* why */ y: 0)"
            ),
            "_ = CGPoint(x: 0, /* why */ y: 0)"
        );
        assert_eq!(
            fixed(
                "prefer_zero_over_explicit_init",
                "_ = CGPoint(x: 0, y: 0) { }"
            ),
            "_ = CGPoint(x: 0, y: 0) { }"
        );
    }

    #[test]
    fn keeps_calls_of_a_type_that_the_file_declares() {
        let source = r#"struct CGPoint { static let zero = CGPoint(x: -1, y: -1) }; let p = CGPoint(x: 0, y: 0)"#;
        assert_eq!(fixed("prefer_zero_over_explicit_init", source), source);
    }
}
