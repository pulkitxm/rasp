use crate::code_content::{CodeContent, CodeToken, Kind, Reading, Strings, Unordered};
use crate::syntax::{Raw, TokenKind};

const READING: Reading = Reading {
    strings: Strings::Joined,
    unordered: Unordered::Nothing,
};

pub fn check_same_code(expected: Raw<'_>, actual: Raw<'_>) -> Result<(), String> {
    let expected = CodeContent::new(expected, READING);
    let actual = CodeContent::new(actual, READING);
    for (kind, message) in [(false, "code"), (true, "comments")] {
        if let Some((expected, actual)) =
            first_difference(&of_kind(&expected, kind), &of_kind(&actual, kind))
        {
            return Err(format!(
                "the {message} would change from {expected} to {actual}"
            ));
        }
    }
    if expected.string_text != actual.string_text {
        return Err("the text of a string would change".to_owned());
    }
    let (placed, printed) = (behind_operators(&expected), behind_operators(&actual));
    if let Some((expected, actual)) = first_difference(&placed, &printed) {
        return Err(format!("a comment would move from {expected} to {actual}"));
    }
    Ok(())
}

fn behind_operators<'a>(content: &CodeContent<'a>) -> Vec<CodeToken<'a>> {
    let mut tokens = Vec::with_capacity(content.tokens.len());
    let mut comments = Vec::new();
    for token in &content.tokens {
        if token.kind == Kind::Comment {
            comments.push(*token);
            continue;
        }
        if !is_infix(token) {
            tokens.append(&mut comments);
        }
        tokens.push(*token);
    }
    tokens.append(&mut comments);
    tokens
}

fn is_infix(token: &CodeToken<'_>) -> bool {
    matches!(
        token.kind,
        Kind::Operator(TokenKind::BinaryOperator | TokenKind::InfixQuestionMark)
    ) || matches!(token.text, "=" | ":" | "as" | "is")
}

fn of_kind<'a>(content: &CodeContent<'a>, comments: bool) -> Vec<CodeToken<'a>> {
    content
        .tokens
        .iter()
        .filter(|token| (token.kind == Kind::Comment) == comments)
        .copied()
        .collect()
}

fn first_difference<T: PartialEq + std::fmt::Display>(
    expected: &[T],
    actual: &[T],
) -> Option<(String, String)> {
    let length = expected.len().max(actual.len());
    let index = (0..length).find(|index| expected.get(*index) != actual.get(*index))?;
    let describe = |items: &[T]| {
        items
            .get(index)
            .map_or_else(|| "nothing".to_owned(), |item| format!("`{item}`"))
    };
    Some((describe(expected), describe(actual)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::syntax::{SyntaxKind, SyntaxNode, TriviaPiece};

    struct Builder<'a>(&'a Arena);

    impl<'a> Builder<'a> {
        fn token(&self, kind: TokenKind, text: &'a str, leading: &[TriviaPiece<'a>]) -> Raw<'a> {
            self.0
                .token(kind, text, self.0.slice(leading), &[])
                .syntax()
                .raw()
        }

        fn item(&self, names: &[&'a str]) -> Raw<'a> {
            let tokens: Vec<_> = names
                .iter()
                .map(|name| Some(self.token(TokenKind::Identifier, name, &[])))
                .collect();
            self.0.raw_layout(SyntaxKind::CodeBlockItem, &tokens)
        }

        fn list(&self, kind: SyntaxKind, elements: &[Raw<'a>]) -> Raw<'a> {
            let elements: Vec<_> = elements.iter().copied().map(Some).collect();
            self.0.raw_layout(kind, &elements)
        }

        fn array(&self, has_trailing_comma: bool) -> Raw<'a> {
            let element = |name, has_comma: bool| {
                let comma = has_comma.then(|| self.token(TokenKind::Comma, ",", &[]));
                let name = self.token(TokenKind::Identifier, name, &[]);
                self.0
                    .raw_layout(SyntaxKind::ArrayElement, &[Some(name), comma])
            };
            let elements = [element("a", true), element("b", has_trailing_comma)];
            self.list(SyntaxKind::ArrayElementList, &elements)
        }

        fn string(&self, segments: &[&'a str]) -> Raw<'a> {
            let segments: Vec<_> = segments
                .iter()
                .map(|text| {
                    let content = self.token(TokenKind::StringSegment, text, &[]);
                    self.list(SyntaxKind::StringSegment, &[content])
                })
                .collect();
            self.list(SyntaxKind::StringLiteralSegmentList, &segments)
        }
    }

    #[test]
    fn moved_statement_boundaries_are_found() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let one = build.list(SyntaxKind::CodeBlockItemList, &[build.item(&["a", "b"])]);
        let two = build.list(
            SyntaxKind::CodeBlockItemList,
            &[build.item(&["a"]), build.item(&["b"])],
        );
        assert!(check_same_code(one, one).is_ok());
        assert!(check_same_code(one, two).is_err());
        assert!(check_same_code(build.item(&["a"]), build.item(&["a", "b"])).is_err());
    }

    #[test]
    fn only_the_last_comma_of_a_list_is_optional() {
        let arena = Arena::new();
        let build = Builder(&arena);
        assert!(check_same_code(build.array(true), build.array(false)).is_ok());
        assert!(check_same_code(build.array(false), build.array(true)).is_ok());
        let other = build.list(SyntaxKind::ArrayElementList, &[build.item(&["a", "b"])]);
        assert!(check_same_code(build.array(false), other).is_err());
    }

    #[test]
    fn strings_may_only_be_cut_in_other_places() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let string = build.string(&["one two\n", "three"]);
        assert!(check_same_code(string, build.string(&["one ", "two\n", "three", ""])).is_ok());
        assert!(check_same_code(string, build.string(&["one two", "three"])).is_err());
        assert!(check_same_code(string, build.string(&[])).is_err());
    }

    #[test]
    fn comments_may_only_change_their_whitespace() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let commented = |text| build.token(TokenKind::Identifier, "a", &[text]);
        let comment = commented(TriviaPiece::BlockComment("/* a \n   b */"));
        let indented = commented(TriviaPiece::BlockComment("/* a\n b */"));
        let changed = commented(TriviaPiece::BlockComment("/* a\n c */"));
        assert!(check_same_code(comment, indented).is_ok());
        assert!(check_same_code(comment, changed).is_err());
        assert!(check_same_code(comment, commented(TriviaPiece::Spaces(1))).is_err());
    }

    #[test]
    fn operators_keep_their_side() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let prefix = build.token(TokenKind::PrefixOperator, "-", &[]);
        let binary = build.token(TokenKind::BinaryOperator, "-", &[]);
        assert!(check_same_code(prefix, binary).is_err());
    }

    #[test]
    fn comments_keep_their_order() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let item = |name, comment| {
            let token = build.token(
                TokenKind::Identifier,
                name,
                &[TriviaPiece::LineComment(comment)],
            );
            build
                .0
                .raw_layout(SyntaxKind::CodeBlockItem, &[Some(token)])
        };
        let list = |first, second| {
            build.list(
                SyntaxKind::CodeBlockItemList,
                &[item("a", first), item("b", second)],
            )
        };
        let kept = list("// one", "// two");
        assert!(check_same_code(kept, list("// one", "// two")).is_ok());
        assert!(check_same_code(kept, list("// two", "// one")).is_err());
    }

    #[test]
    fn comments_keep_their_place_between_the_code() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let pair = |first: &[TriviaPiece<'static>], second: &[TriviaPiece<'static>]| {
            let first = build.token(TokenKind::Identifier, "a", first);
            let second = build.token(TokenKind::Identifier, "b", second);
            build
                .0
                .raw_layout(SyntaxKind::CodeBlockItem, &[Some(first), Some(second)])
        };
        let comment = [TriviaPiece::BlockComment("/* c */")];
        assert!(check_same_code(pair(&comment, &[]), pair(&[], &comment)).is_err());
    }

    #[test]
    fn a_comment_may_cross_only_an_infix_operator() {
        let arena = Arena::new();
        let build = Builder(&arena);
        let comment = [TriviaPiece::LineComment("// c")];
        let item = |kind, operator, before: bool| {
            let empty: &[TriviaPiece<'static>] = &[];
            let first = build.token(TokenKind::Identifier, "a", empty);
            let operator = build.token(kind, operator, if before { &comment } else { empty });
            let second = build.token(
                TokenKind::Identifier,
                "b",
                if before { empty } else { &comment },
            );
            let tokens = [Some(first), Some(operator), Some(second)];
            build.0.raw_layout(SyntaxKind::CodeBlockItem, &tokens)
        };
        let or = TokenKind::BinaryOperator;
        assert!(check_same_code(item(or, "||", true), item(or, "||", false)).is_ok());
        let not = TokenKind::PrefixOperator;
        assert!(check_same_code(item(not, "!", true), item(not, "!", false)).is_err());
    }
}
