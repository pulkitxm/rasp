use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClosureExprSyntax, TokenKind, TokenSyntax, TriviaPiece};

pub const RULE: Rule = Rule::warning("closure_spacing", check).opt_in();

const REASON: &str = "Closure expressions should have a single space inside each brace";

struct Gap<'a> {
    before: TokenSyntax<'a>,
    after: TokenSyntax<'a>,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut fixed = Vec::new();
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        let (left, right) = (closure.left_brace(), closure.right_brace());
        if file.line_number(left.start_position()) != file.line_number(right.start_position())
            || is_empty(left, right)
        {
            continue;
        }
        let gaps = [
            outer_left(left),
            gap(Some(left), left.next_token()).filter(|gap| !gap.starts_with_space()),
            gap(right.previous_token(), Some(right)).filter(|gap| !gap.ends_with_space()),
            outer_right(right),
        ];
        if gaps.iter().all(Option::is_none) {
            continue;
        }
        let position = left.start_position();
        report.at(position, REASON);
        for (gap, is_before_brace) in gaps.iter().zip([true, false, true, false]) {
            let Some(range) = gap.as_ref().map(|gap| gap.blanks(is_before_brace)) else {
                continue;
            };
            if !fixed.contains(&range) {
                report.edit(position, range.clone(), " ");
                fixed.push(range);
            }
        }
    }
}

fn is_empty(left: TokenSyntax<'_>, right: TokenSyntax<'_>) -> bool {
    left.leading_trivia().is_empty()
        && left.end_position() == right.position()
        && left.trailing_trivia().is_empty()
        && right.leading_trivia().is_empty()
}

fn gap<'a>(before: Option<TokenSyntax<'a>>, after: Option<TokenSyntax<'a>>) -> Option<Gap<'a>> {
    Some(Gap {
        before: before?,
        after: after?,
    })
}

fn outer_left(brace: TokenSyntax<'_>) -> Option<Gap<'_>> {
    let gap = gap(brace.previous_token(), Some(brace))?;
    let is_allowed = matches!(
        gap.before.token_kind(),
        TokenKind::LeftParen | TokenKind::LeftSquare
    );
    (!is_allowed && !gap.has_newline() && !gap.ends_with_space()).then_some(gap)
}

fn outer_right(brace: TokenSyntax<'_>) -> Option<Gap<'_>> {
    let gap = gap(Some(brace), brace.next_token())?;
    let is_allowed = match gap.after.token_kind() {
        TokenKind::Colon
        | TokenKind::Comma
        | TokenKind::EndOfFile
        | TokenKind::LeftParen
        | TokenKind::LeftSquare
        | TokenKind::Period
        | TokenKind::RightParen
        | TokenKind::RightSquare
        | TokenKind::Semicolon => true,
        TokenKind::ExclamationMark
        | TokenKind::PostfixOperator
        | TokenKind::PostfixQuestionMark => gap.is_empty(),
        _ => false,
    };
    (!is_allowed && !gap.has_newline() && !gap.starts_with_space()).then_some(gap)
}

impl<'a> Gap<'a> {
    fn pieces(&self) -> impl DoubleEndedIterator<Item = &'a TriviaPiece<'a>> {
        self.before
            .trailing_trivia()
            .iter()
            .chain(self.after.leading_trivia())
    }

    fn is_empty(&self) -> bool {
        self.pieces().next().is_none()
    }

    fn has_newline(&self) -> bool {
        self.pieces().any(|piece| piece.is_newline())
    }

    fn starts_with_space(&self) -> bool {
        self.pieces().next() == Some(&TriviaPiece::Spaces(1))
    }

    fn ends_with_space(&self) -> bool {
        self.pieces().next_back() == Some(&TriviaPiece::Spaces(1))
    }

    fn blanks(&self, is_at_end: bool) -> std::ops::Range<usize> {
        if is_at_end {
            let end = self.after.start_position();
            end - blank_len(self.pieces().rev())..end
        } else {
            let start = self.before.end_position_before_trailing_trivia();
            start..start + blank_len(self.pieces())
        }
    }
}

fn blank_len<'a>(pieces: impl Iterator<Item = &'a TriviaPiece<'a>>) -> usize {
    pieces
        .take_while(|piece| piece.is_space_or_tab())
        .map(|piece| piece.byte_len())
        .sum()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "closure_spacing";

    #[test]
    fn a_fix_replaces_blanks_and_keeps_comments() {
        let source = "a.map  {/* b */ $0 /* c */}/* d */+ {{ $0  }}\n";
        assert_eq!(
            fixed(RULE, source),
            "a.map { /* b */ $0 /* c */ } /* d */+ { { $0 } }\n"
        );
    }

    #[test]
    fn punctuation_may_follow_directly() {
        let source = "[{ $0 }, { $0 }.a, { $0 }(), { $0 }!, { $0 }]\na({ $0 }, b:{ $0 })\n";
        assert_eq!(positions(RULE, source), [(2, 13)]);
    }

    #[test]
    fn long_and_empty_closures_are_not_checked() {
        assert_eq!(positions(RULE, "a.map{\n  $0 }\na.map{}\n"), []);
    }
}
