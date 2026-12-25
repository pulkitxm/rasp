use super::Rule;
use crate::lint::calls::{called_function, is_plain_string, labeled_argument};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, FunctionCallExprSyntax, SequenceExprSyntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("nslocalizedstring_key", check).opt_in();

const REASON: &str = "Static strings should be used as key/comment in NSLocalizedString in order for genstrings to work";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if called_function(call).is_none_or(|name| name.text() != "NSLocalizedString") {
            continue;
        }
        let key = call
            .arguments()
            .first()
            .filter(|argument| argument.label().is_none());
        let comment = labeled_argument(call.arguments(), "comment");
        for argument in [key, comment].into_iter().flatten() {
            if !is_static(argument.expression()) {
                report.at(argument.expression().start_position(), REASON);
            }
        }
    }
}

fn is_static(expression: ExprSyntax<'_>) -> bool {
    is_plain_string(expression)
        || expression
            .as_::<SequenceExprSyntax<'_>>()
            .is_some_and(|sequence| {
                sequence.elements().iter().all(|element| {
                    element.kind() == SyntaxKind::BinaryOperatorExpr || is_static(element)
                })
            })
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn reports_the_key_and_the_comment() {
        assert_marked(
            "nslocalizedstring_key",
            "",
            r#"NSLocalizedString(↓a, comment: ↓b)
NSLocalizedString("a" + "b", comment: "")"#,
        );
    }
}
