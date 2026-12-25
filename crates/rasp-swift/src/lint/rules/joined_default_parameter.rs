use super::Rule;
use crate::lint::calls::{called_member, is_empty_string};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, StringLiteralExprSyntax, SyntaxCollection, TokenKind};

pub const RULE: Rule = Rule::warning("joined_default_parameter", check).opt_in();

const REASON: &str = "Discouraged explicit usage of the default separator";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(argument) = call.arguments().first().filter(|argument| {
            argument
                .label()
                .is_some_and(|label| label.text() == "separator")
        }) else {
            continue;
        };
        let separator = argument.expression();
        let is_on_one_line = separator
            .as_::<StringLiteralExprSyntax<'_>>()
            .is_some_and(|text| text.opening_quote().token_kind() == TokenKind::StringQuote);
        if !is_on_one_line
            || !is_empty_string(separator)
            || called_member(call).is_none_or(|name| name.text() != "joined")
        {
            continue;
        }
        report.at(argument.start_position(), REASON);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_what_only_types_could_rewrite_safely() {
        for source in [
            r#"a.joined(separator: "")"#,
            r#"[["a"], ["b"]].joined(separator: "")"#,
        ] {
            assert_eq!(fixed("joined_default_parameter", source), source);
        }
    }
}
