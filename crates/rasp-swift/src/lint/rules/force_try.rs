use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, TokenSyntax, TryExprSyntax};

pub const RULE: Rule = Rule::error("force_try", check);

const REASON: &str = "Force tries should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for expression in file.nodes::<TryExprSyntax<'_>>() {
        if expression
            .question_or_exclamation_mark()
            .map(TokenSyntax::token_kind)
            == Some(TokenKind::ExclamationMark)
        {
            report.at(expression.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn only_forced_tries_are_found() {
        assert_marked(
            "force_try",
            "",
            "let a = (↓try! b(↓try! c()), try? d(), try e())",
        );
    }
}
