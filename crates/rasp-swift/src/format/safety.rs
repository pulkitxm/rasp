use crate::syntax::{Raw, RawToken, SyntaxKind, TokenKind, Trivia, TriviaPiece};

pub fn check_same_code(expected: Raw<'_>, actual: Raw<'_>) -> Result<(), String> {
    let (expected, actual) = (CodeContent::new(expected), CodeContent::new(actual));
    if let Some((expected, actual)) = first_difference(&expected.tokens, &actual.tokens) {
        return Err(format!("the code would change from {expected} to {actual}"));
    }
    if expected.string_text != actual.string_text {
        return Err("the text of a string would change".to_owned());
    }
    let (expected, actual) = (expected.comment_lines(), actual.comment_lines());
    if let Some((expected, actual)) = first_difference(&expected, &actual) {
        return Err(format!(
            "the comments would change from {expected} to {actual}"
        ));
    }
    Ok(())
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CodeToken<'a> {
    text: &'a str,
    operator_kind: Option<TokenKind>,
    starts_item: bool,
}

impl std::fmt::Display for CodeToken<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text)
    }
}

#[derive(Default)]
struct CodeContent<'a> {
    tokens: Vec<CodeToken<'a>>,
    string_text: String,
    comments: Vec<&'a str>,
    starts_item: bool,
    is_in_string: bool,
}

impl<'a> CodeContent<'a> {
    fn new(root: Raw<'a>) -> Self {
        let mut content = Self::default();
        content.visit(root, None);
        content
    }

    fn comment_lines(&self) -> Vec<&'a str> {
        let mut lines: Vec<_> = self
            .comments
            .iter()
            .flat_map(|comment| comment.split(['\n', '\r']))
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        lines.sort_unstable();
        lines
    }

    fn visit(&mut self, node: Raw<'a>, optional_comma: Option<Raw<'a>>) {
        if let Some(token) = node.token() {
            self.visit_token(token, optional_comma.is_some_and(|c| std::ptr::eq(c, node)));
            return;
        }
        self.starts_item |= matches!(
            node.kind,
            SyntaxKind::CodeBlockItem | SyntaxKind::MemberBlockItem
        );
        let was_in_string = self.is_in_string;
        self.is_in_string = node.kind == SyntaxKind::StringSegment;
        let optional_comma = if may_change_trailing_comma(node.kind) {
            last_child(node).and_then(last_child)
        } else {
            optional_comma
        };
        for child in node.children().iter().flatten() {
            self.visit(child, optional_comma);
        }
        if node.kind == SyntaxKind::CompositionTypeElement
            && let Some(ampersand) = self.tokens.last_mut().filter(|token| token.text == "&")
        {
            ampersand.operator_kind = None;
        }
        self.is_in_string = was_in_string;
    }

    fn visit_token(&mut self, token: &RawToken<'a>, is_optional_comma: bool) {
        if !token.present {
            return;
        }
        self.visit_trivia(token.leading);
        self.visit_trivia(token.trailing);
        if token.text.is_empty() || (is_optional_comma && token.kind == TokenKind::Comma) {
            return;
        }
        if self.is_in_string {
            self.visit_string_segment(token.text);
            return;
        }
        self.tokens.push(CodeToken {
            text: token.text,
            operator_kind: has_meaningful_spacing(token.kind).then_some(token.kind),
            starts_item: std::mem::take(&mut self.starts_item),
        });
    }

    fn visit_string_segment(&mut self, text: &str) {
        const SEGMENT: CodeToken<'static> = CodeToken {
            text: "",
            operator_kind: None,
            starts_item: false,
        };
        self.string_text.push_str(text);
        if self.tokens.last() != Some(&SEGMENT) {
            self.tokens.push(SEGMENT);
        }
    }

    fn visit_trivia(&mut self, trivia: Trivia<'a>) {
        for piece in trivia {
            if let TriviaPiece::BlockComment(text)
            | TriviaPiece::DocBlockComment(text)
            | TriviaPiece::DocLineComment(text)
            | TriviaPiece::LineComment(text)
            | TriviaPiece::UnexpectedText(text) = piece
            {
                self.comments.push(text);
            }
        }
    }
}

fn last_child(node: Raw<'_>) -> Option<Raw<'_>> {
    node.children().iter().rev().flatten().next().copied()
}

const fn may_change_trailing_comma(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ArrayElementList
            | SyntaxKind::DictionaryElementList
            | SyntaxKind::LabeledExprList
            | SyntaxKind::ClosureCaptureList
            | SyntaxKind::EnumCaseParameterList
            | SyntaxKind::FunctionParameterList
            | SyntaxKind::GenericParameterList
            | SyntaxKind::TuplePatternElementList
    )
}

const fn has_meaningful_spacing(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::BinaryOperator
            | TokenKind::PrefixOperator
            | TokenKind::PostfixOperator
            | TokenKind::InfixQuestionMark
            | TokenKind::PostfixQuestionMark
            | TokenKind::ExclamationMark
            | TokenKind::PrefixAmpersand
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::syntax::SyntaxNode;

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
}
