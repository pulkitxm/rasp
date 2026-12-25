macro_rules! token_kinds {
    ($($name:ident $label:literal $text:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum TokenKind {
            $($name,)*
        }

        impl TokenKind {
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }

            pub const fn default_text(self) -> Option<&'static str> {
                match self {
                    $(Self::$name => $text,)*
                }
            }
        }
    };
}

token_kinds! {
    Arrow "arrow" Some("->");
    AtSign "atSign" Some("@");
    Backslash "backslash" Some("\\");
    Backtick "backtick" Some("`");
    BinaryOperator "binaryOperator" None;
    Colon "colon" Some(":");
    ColonColon "colonColon" Some("::");
    Comma "comma" Some(",");
    DollarIdentifier "dollarIdentifier" None;
    Ellipsis "ellipsis" Some("...");
    EndOfFile "endOfFile" Some("");
    Equal "equal" Some("=");
    ExclamationMark "exclamationMark" Some("!");
    FloatLiteral "floatLiteral" None;
    Identifier "identifier" None;
    InfixQuestionMark "infixQuestionMark" Some("?");
    IntegerLiteral "integerLiteral" None;
    Keyword "keyword" None;
    LeftAngle "leftAngle" Some("<");
    LeftBrace "leftBrace" Some("{");
    LeftParen "leftParen" Some("(");
    LeftSquare "leftSquare" Some("[");
    MultilineStringQuote "multilineStringQuote" Some("\"\"\"");
    Period "period" Some(".");
    PostfixOperator "postfixOperator" None;
    PostfixQuestionMark "postfixQuestionMark" Some("?");
    Pound "pound" Some("#");
    PoundAvailable "poundAvailable" Some("#available");
    PoundElse "poundElse" Some("#else");
    PoundElseif "poundElseif" Some("#elseif");
    PoundEndif "poundEndif" Some("#endif");
    PoundIf "poundIf" Some("#if");
    PoundSourceLocation "poundSourceLocation" Some("#sourceLocation");
    PoundUnavailable "poundUnavailable" Some("#unavailable");
    PrefixAmpersand "prefixAmpersand" Some("&");
    PrefixOperator "prefixOperator" None;
    RawStringPoundDelimiter "rawStringPoundDelimiter" None;
    RegexLiteralPattern "regexLiteralPattern" None;
    RegexPoundDelimiter "regexPoundDelimiter" None;
    RegexSlash "regexSlash" Some("/");
    RightAngle "rightAngle" Some(">");
    RightBrace "rightBrace" Some("}");
    RightParen "rightParen" Some(")");
    RightSquare "rightSquare" Some("]");
    Semicolon "semicolon" Some(";");
    Shebang "shebang" None;
    SingleQuote "singleQuote" Some("'");
    StringQuote "stringQuote" Some("\"");
    StringSegment "stringSegment" None;
    Unknown "unknown" None;
    Wildcard "wildcard" Some("_");
}
