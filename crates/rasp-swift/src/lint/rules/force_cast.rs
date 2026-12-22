use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{TokenKind, TokenSyntax, UnresolvedAsExprSyntax};

pub const RULE: Rule = Rule::error("force_cast", check);

const REASON: &str = "Force casts should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for cast in file.nodes::<UnresolvedAsExprSyntax<'_>>() {
        if cast
            .question_or_exclamation_mark()
            .map(TokenSyntax::token_kind)
            == Some(TokenKind::ExclamationMark)
        {
            report.at(cast.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn every_cast_of_a_chain_is_found() {
        assert_marked("force_cast", "", "let a = b ↓as! [C] ↓as! D as? E as F");
        assert_marked(
            "force_cast",
            "",
            "switch a { case let b as C: b(c ↓as! D) }",
        );
    }
}
