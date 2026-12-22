use crate::syntax::{SourceFileSyntax, Syntax, Trivia, TriviaPiece};

pub fn should_formatter_ignore(node: Syntax<'_>) -> bool {
    is_formatter_ignore_present(node, "swift-format-ignore")
}

pub fn should_formatter_ignore_file(file: SourceFileSyntax<'_>) -> bool {
    is_formatter_ignore_present(*file, "swift-format-ignore-file")
}

fn is_formatter_ignore_present(node: Syntax<'_>, pattern: &str) -> bool {
    contains_directive(node.leading_trivia(), pattern)
        || node
            .previous_token()
            .is_some_and(|token| contains_directive(token.trailing_trivia(), pattern))
}

fn contains_directive(trivia: Trivia<'_>, pattern: &str) -> bool {
    trivia.iter().any(|piece| {
        let content = match piece {
            TriviaPiece::LineComment(text) => text.strip_prefix("//"),
            TriviaPiece::BlockComment(text) => text
                .strip_prefix("/*")
                .and_then(|text| text.strip_suffix("*/")),
            _ => None,
        };
        content.is_some_and(|content| content.trim_matches(is_horizontal_space) == pattern)
    })
}

fn is_horizontal_space(c: char) -> bool {
    matches!(
        c,
        '\t' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}
