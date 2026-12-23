#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Identifier,
    Keyword(Keyword),
    IntLiteral,
    LongLiteral,
    FloatLiteral,
    DoubleLiteral,
    CharLiteral,
    StringLiteral,
    TextBlock,
    True,
    False,
    Null,
    Underscore,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Semicolon,
    Comma,
    Dot,
    Ellipsis,
    At,
    DoubleColon,
    Arrow,
    Assign,
    Operator,
    Eof,
}

macro_rules! keywords {
    ($($name:ident $text:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword { $($name),* }

        impl Keyword {
            #[must_use]
            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$name),)*
                    _ => None,
                }
            }
        }
    };
}

keywords! {
    Abstract "abstract", Assert "assert", Boolean "boolean", Break "break", Byte "byte",
    Case "case", Catch "catch", Char "char", Class "class", Const "const",
    Continue "continue", Default "default", Do "do", Double "double", Else "else",
    Enum "enum", Extends "extends", Final "final", Finally "finally", Float "float",
    For "for", Goto "goto", If "if", Implements "implements", Import "import",
    InstanceOf "instanceof", Int "int", Interface "interface", Long "long", Native "native",
    New "new", Package "package", Private "private", Protected "protected", Public "public",
    Return "return", Short "short", Static "static", Strictfp "strictfp", Super "super",
    Switch "switch", Synchronized "synchronized", This "this", Throw "throw", Throws "throws",
    Transient "transient", Try "try", Void "void", Volatile "volatile", While "while",
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comment {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Default)]
pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
}

impl Lexed {
    #[expect(
        clippy::indexing_slicing,
        reason = "the parser only records the index of a comment it read"
    )]
    pub(crate) fn comment(&self, index: u32) -> &Comment {
        &self.comments[index as usize]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub offset: u32,
    pub message: String,
}
