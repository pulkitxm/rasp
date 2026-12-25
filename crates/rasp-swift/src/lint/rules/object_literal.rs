use super::Rule;
use crate::lint::calls::is_plain_string;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, FunctionCallExprSyntax, LabeledExprListSyntax, SequenceExprSyntax,
    SyntaxCollection, SyntaxKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("object_literal", check).opt_in();

const REASON: &str = "Prefer object literals over image and color inits";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let image = options.bool("image_literal", true);
    let color = options.bool("color_literal", true);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let called = file.text(*call.called_expression());
        let replaceable = match called.strip_suffix(".init").unwrap_or(called) {
            "UIImage" | "NSImage" => image && is_named_image(call.arguments()),
            "UIColor" | "NSColor" => color && is_literal_color(call.arguments()),
            _ => false,
        };
        if replaceable {
            report.at(call.start_position(), REASON);
        }
    }
}

fn is_named_image(arguments: LabeledExprListSyntax<'_>) -> bool {
    labels(arguments).eq(["named"])
        && arguments
            .only()
            .is_some_and(|argument| is_plain_string(argument.expression()))
}

fn is_literal_color(arguments: LabeledExprListSyntax<'_>) -> bool {
    (labels(arguments).eq(["red", "green", "blue", "alpha"])
        || labels(arguments).eq(["white", "alpha"]))
        && arguments
            .iter()
            .all(|argument| is_literal_calculation(argument.expression()))
}

fn labels<'a>(arguments: LabeledExprListSyntax<'a>) -> impl Iterator<Item = &'a str> {
    arguments
        .iter()
        .map(|argument| argument.label().map_or("", TokenSyntax::text))
}

fn is_literal_calculation(expression: ExprSyntax<'_>) -> bool {
    match expression.as_::<SequenceExprSyntax<'_>>() {
        Some(sequence) => sequence.elements().iter().all(|element| {
            element.kind() == SyntaxKind::BinaryOperatorExpr || is_literal_number(element)
        }),
        None => is_literal_number(expression),
    }
}

fn is_literal_number(expression: ExprSyntax<'_>) -> bool {
    matches!(
        expression.kind(),
        SyntaxKind::FloatLiteralExpr | SyntaxKind::IntegerLiteralExpr
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_constant_arguments() {
        assert_marked(
            "object_literal",
            "",
            r#"_ = ↓UIImage(named: "a")
_ = UIImage(named: a)
_ = UIImage(named: "a", in: b)"#,
        );
    }
}
