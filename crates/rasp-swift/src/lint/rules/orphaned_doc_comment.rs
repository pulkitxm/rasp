use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::TriviaPiece;

pub const RULE: Rule = Rule::warning("orphaned_doc_comment", check);

const REASON: &str = "A doc comment should be attached to a declaration";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for token in &file.tokens {
        let mut position = token.position();
        let mut doc_comment = None;
        for piece in token.raw_token().leading {
            match piece {
                TriviaPiece::DocLineComment(text) | TriviaPiece::DocBlockComment(text) => {
                    if doc_comment.is_none() && !is_banner(text) {
                        doc_comment = Some(position);
                    }
                }
                TriviaPiece::LineComment(_) | TriviaPiece::BlockComment(_) => {
                    if let Some(start) = doc_comment.take() {
                        report.at(start, REASON);
                    }
                }
                TriviaPiece::Spaces(_) => {}
                piece if piece.is_newline() => {}
                _ => doc_comment = None,
            }
            position += piece.byte_len();
        }
    }
}

fn is_banner(text: &str) -> bool {
    text.starts_with("////") || text.starts_with("/***")
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn the_first_of_several_doc_comments_is_found() {
        let source = "/// a\n\n/** b */\n// c\n/// d\n/* e */\n//// f\n// g\nlet h = 1";
        assert_eq!(findings("orphaned_doc_comment", "", source), ["1:1", "5:1"]);
    }
}
