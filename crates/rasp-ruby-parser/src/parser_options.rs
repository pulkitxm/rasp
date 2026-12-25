use lib_ruby_parser_ast::nodes::Regexp;

/// Returns the problem of a regular expression in the given source for a Ruby version
pub type CheckRegexp = fn(&[u8], &Regexp, u16) -> Option<String>;

/// Configuration of the parser
#[derive(Debug)]
#[repr(C)]
pub struct ParserOptions {
    /// Name of the buffer. Used in all diagnostic messages
    pub buffer_name: String,

    /// When set to true Parser records tokens.
    /// When set to false `ParserResult.tokens` is guaranteed to be empty.
    /// If you don't need tokens better set it to false to speed up parsing.
    pub record_tokens: bool,

    /// Ruby version whose syntax is accepted, such as 34 for Ruby 3.4
    pub version: u16,

    /// Whether the characters of the input stand for the bytes of a source file without a text
    /// encoding, where only ASCII letters are uppercase
    pub is_binary: bool,

    /// Whether a heredoc ends where Ruby ends it. The parser gem also ends `<<A` at an indented `A`
    /// and reads the lines of a heredoc inside another one twice
    pub heredocs_like_ruby: bool,

    /// Called with every regular expression, whose problem becomes a syntax error
    pub check_regexp: Option<CheckRegexp>,
}

const DEFAULT_BUFFER_NAME: &str = "(eval)";

impl Default for ParserOptions {
    fn default() -> Self {
        Self {
            buffer_name: DEFAULT_BUFFER_NAME.to_string(),
            record_tokens: true,
            version: 31,
            is_binary: false,
            heredocs_like_ruby: false,
            check_regexp: None,
        }
    }
}
