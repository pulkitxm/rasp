use crate::source::Comment;
use crate::source::DecodedInput;
use crate::Diagnostic;
use crate::Node;
use crate::Token;

/// Combination of all data that `Parser` can give you
#[repr(C)]
pub struct ParserResult {
    /// Abstract Syntax Tree that was constructed from you code.
    /// Contains `None` if the code gives no AST nodes
    pub ast: Option<Box<Node>>,

    /// List of tokens returned by a Lexer and consumed by a Parser.
    /// Empty unless ParserOptions::record_tokens is set to true.
    pub tokens: Vec<Token>,

    /// List of all diagnostics (errors and warnings) that have been
    /// recorded during lexing and parsing
    pub diagnostics: Vec<Diagnostic>,

    /// List of comments extracted from the source code.
    pub comments: Vec<Comment>,

    /// Input that was used for parsing.
    ///
    /// Pass **this** data to `Loc::source`, otherwise you'll get
    /// incorrect source ranges.
    pub input: DecodedInput,

    /// Whether the parse was given up after a rejected construct because of the nesting
    pub is_too_deep: bool,
}

impl std::fmt::Debug for ParserResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParserResult")
            .field("ast", &self.ast)
            .field("tokens", &self.tokens)
            .field("diagnostics", &self.diagnostics)
            .field("comments", &self.comments)
            .finish()
    }
}

#[test]
fn test_fmt() {
    assert_eq!(
        format!(
            "{:?}",
            ParserResult {
                ast: None,
                tokens: vec![],
                diagnostics: vec![],
                comments: vec![],
                input: DecodedInput::default(),
                is_too_deep: false,
            }
        ),
        // All fields except `input` and `is_too_deep`
        "ParserResult { ast: None, tokens: [], diagnostics: [], comments: [] }"
    )
}
