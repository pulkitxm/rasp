use crate::characters::{characters, dropping_first_characters};

use crate::syntax::{Trivia, TriviaPiece};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Introducer {
    Line,
    Block,
    Mixed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentationCommentText {
    pub text: String,
    pub start_index: usize,
    pub introducer: Introducer,
}

struct Line<'a> {
    text: &'a str,
    first_nonspace_distance: usize,
}

impl<'a> Line<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            first_nonspace_distance: indentation_distance(text),
        }
    }
}

impl DocumentationCommentText {
    pub fn extracted_from(trivia: Trivia<'_>) -> Option<Self> {
        let start_index = find_comment_start_index(trivia);
        let (preceding, comments) = trivia.split_at_checked(start_index)?;
        let leading_whitespace = contiguous_whitespace(preceding);
        let mut lines = Vec::new();
        let mut introducer = None;
        for piece in comments {
            match piece {
                TriviaPiece::DocLineComment(line) => {
                    introducer = Some(updated_introducer(introducer, Introducer::Line));
                    lines.push(Line::new(dropping_first_characters(line, 3)));
                }
                TriviaPiece::DocBlockComment(block) => {
                    introducer = Some(updated_introducer(introducer, Introducer::Block));
                    append_block_lines(block, leading_whitespace, &mut lines);
                }
                _ => {}
            }
        }
        let introducer = introducer?;
        let first_line = lines.iter().position(|line| !line.text.is_empty())?;
        Some(Self {
            text: joined_lines(lines.get(first_line..)?),
            start_index,
            introducer,
        })
    }
}

fn updated_introducer(known: Option<Introducer>, new: Introducer) -> Introducer {
    match known {
        Some(known) if known != new => Introducer::Mixed,
        _ => new,
    }
}

fn append_block_lines<'a>(block: &'a str, leading_whitespace: usize, lines: &mut Vec<Line<'a>>) {
    let mut cleaned = dropping_first_characters(block, 3);
    cleaned = cleaned.strip_suffix("*/").unwrap_or(cleaned);
    let mut has_ascii_art = false;
    if has_prefix(cleaned, "\n")
        && let Some(rest) = cleaned.strip_prefix('\n')
    {
        cleaned = rest;
        has_ascii_art = ascii_art_length(cleaned, leading_whitespace) != 0;
    }
    while !cleaned.is_empty() {
        if has_ascii_art {
            cleaned =
                dropping_first_characters(cleaned, ascii_art_length(cleaned, leading_whitespace));
        }
        if characters(cleaned).all(is_whitespace) {
            break;
        }
        let end = cleaned.find(is_newline).unwrap_or(cleaned.len());
        let (line, rest) = cleaned.split_at_checked(end).unwrap_or((cleaned, ""));
        lines.push(Line::new(line));
        cleaned = dropping_first_characters(rest, 1);
    }
}

fn joined_lines(lines: &[Line<'_>]) -> String {
    let initial_indentation = lines.first().map_or(0, |line| line.first_nonspace_distance);
    let mut result = String::new();
    for line in lines {
        let count_to_drop = initial_indentation.min(line.first_nonspace_distance);
        result.push_str(dropping_first_characters(line.text, count_to_drop));
        result.push('\n');
    }
    result
}

fn is_whitespace(character: &str) -> bool {
    character.chars().next().is_some_and(char::is_whitespace)
}

const fn is_newline(scalar: char) -> bool {
    matches!(
        scalar,
        '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn has_prefix(text: &str, prefix: &str) -> bool {
    characters(text).take(prefix.len()).eq(characters(prefix))
}

fn indentation_distance(text: &str) -> usize {
    characters(text)
        .take_while(|character| is_whitespace(character))
        .count()
}

fn contiguous_whitespace(preceding: Trivia<'_>) -> usize {
    preceding
        .iter()
        .rev()
        .map_while(|piece| match piece {
            TriviaPiece::Spaces(count) | TriviaPiece::Tabs(count) => Some(*count),
            _ => None,
        })
        .sum()
}

fn ascii_art_length(text: &str, leading_spaces: usize) -> usize {
    let indentation = characters(text)
        .take(leading_spaces)
        .take_while(|character| is_whitespace(character))
        .count();
    if indentation != leading_spaces {
        return 0;
    }
    let text = dropping_first_characters(text, leading_spaces);
    if has_prefix(text, " * ") {
        leading_spaces + 3
    } else if has_prefix(text, " *\n") {
        leading_spaces + 2
    } else {
        0
    }
}

fn find_comment_start_index(trivia: Trivia<'_>) -> usize {
    let search_start = trivia
        .iter()
        .rposition(|piece| {
            !matches!(
                piece,
                TriviaPiece::DocBlockComment(_)
                    | TriviaPiece::DocLineComment(_)
                    | TriviaPiece::Newlines(1)
                    | TriviaPiece::CarriageReturns(1)
                    | TriviaPiece::CarriageReturnLineFeeds(1)
                    | TriviaPiece::Spaces(_)
                    | TriviaPiece::Tabs(_)
            )
        })
        .map_or(0, |index| index + 1);
    trivia
        .iter()
        .skip(search_start)
        .position(|piece| {
            matches!(
                piece,
                TriviaPiece::DocLineComment(_) | TriviaPiece::DocBlockComment(_)
            )
        })
        .map_or(trivia.len(), |index| search_start + index)
}

#[cfg(test)]
mod tests {
    use super::{DocumentationCommentText, Introducer};
    use crate::syntax::TriviaPiece::{self, DocBlockComment, DocLineComment, Newlines, Spaces};

    fn assert_text(trivia: &[TriviaPiece<'_>], introducer: Introducer, text: &str) {
        let comment = DocumentationCommentText::extracted_from(trivia).expect("a comment is found");
        assert_eq!(
            (comment.introducer, comment.text.as_str()),
            (introducer, text)
        );
    }

    #[test]
    fn simple_doc_line_comment() {
        assert_text(
            &[DocLineComment("/// A simple doc comment."), Newlines(1)],
            Introducer::Line,
            "A simple doc comment.\n",
        );
    }

    #[test]
    fn one_line_doc_block_comment() {
        assert_text(
            &[DocBlockComment("/** A simple doc comment. */"), Newlines(1)],
            Introducer::Block,
            "A simple doc comment. \n",
        );
    }

    #[test]
    fn doc_block_comment_with_ascii_art() {
        assert_text(
            &[
                DocBlockComment("/**\n * A simple doc comment.\n */"),
                Newlines(1),
            ],
            Introducer::Block,
            "A simple doc comment.\n",
        );
    }

    #[test]
    fn indented_doc_block_comment_with_ascii_art() {
        assert_text(
            &[
                Spaces(2),
                DocBlockComment("/**\n   * A simple doc comment.\n   */"),
                Newlines(1),
                Spaces(2),
            ],
            Introducer::Block,
            "A simple doc comment.\n",
        );
    }

    #[test]
    fn doc_block_comment_without_ascii_art() {
        assert_text(
            &[
                DocBlockComment("/**\n   A simple doc comment.\n */"),
                Newlines(1),
            ],
            Introducer::Block,
            "A simple doc comment.\n",
        );
    }

    #[test]
    fn multiline_doc_line_comment() {
        let trivia: Vec<_> = [
            "/// A doc comment.",
            "///",
            "/// This is a longer paragraph,",
            "/// containing more detail.",
            "///",
            "/// - Parameter x: A parameter.",
            "/// - Returns: A value.",
        ]
        .into_iter()
        .flat_map(|line| [DocLineComment(line), Newlines(1)])
        .collect();
        assert_text(
            &trivia,
            Introducer::Line,
            "A doc comment.\n\nThis is a longer paragraph,\ncontaining more detail.\n\n- Parameter x: A parameter.\n- Returns: A value.\n",
        );
    }

    #[test]
    fn doc_line_comment_stops_at_blank_line() {
        assert_text(
            &[
                DocLineComment("/// This should not be part of the comment."),
                Newlines(2),
                DocLineComment("/// A doc comment."),
                Newlines(1),
            ],
            Introducer::Line,
            "A doc comment.\n",
        );
    }

    #[test]
    fn doc_block_comment_stops_at_blank_line() {
        assert_text(
            &[
                DocBlockComment("/** This should not be part of the comment. */"),
                Newlines(2),
                DocBlockComment("/**\n * This is part of the comment.\n */"),
                Newlines(1),
                DocBlockComment("/** so is this */"),
                Newlines(1),
            ],
            Introducer::Block,
            "This is part of the comment.\n so is this \n",
        );
    }

    #[test]
    fn doc_comment_has_mixed_introducers() {
        assert_text(
            &[
                DocLineComment("/// This is part of the comment."),
                Newlines(1),
                DocBlockComment("/** This is too. */"),
                Newlines(1),
            ],
            Introducer::Mixed,
            "This is part of the comment.\nThis is too. \n",
        );
    }

    #[test]
    fn none_without_a_comment() {
        assert_eq!(DocumentationCommentText::extracted_from(&[]), None);
    }
}
