use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TokenId(NonZeroU32);

impl TokenId {
    pub fn new(index: usize) -> Self {
        let raw = u32::try_from(index).unwrap_or(u32::MAX - 1);
        Self(NonZeroU32::MIN.saturating_add(raw))
    }

    pub fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub offset: u32,
    pub end: u32,
    pub first_comment: u32,
    pub comment_count: u32,
    pub next: TokenId,
    pub previous: TokenId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    SingleLine,
    MultiLine,
}

#[derive(Clone, Copy, Debug)]
pub struct Comment {
    pub kind: CommentKind,
    pub offset: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanguageVersionComment {
    pub comment: u32,
    pub major: u32,
    pub minor: u32,
}

macro_rules! token_kinds {
    (
        other { $($other:ident)* }
        operators { $($op:ident $text:literal)* }
        keywords { $($keyword:ident $lexeme:literal)* }
    ) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum TokenKind {
            $($other,)*
            $($op,)*
            $($keyword,)*
        }

        impl TokenKind {
            pub fn keyword(text: &str) -> Option<Self> {
                match text {
                    $($lexeme => Some(Self::$keyword),)*
                    _ => None,
                }
            }

            pub fn is_keyword(self) -> bool {
                matches!(self, $(Self::$keyword)|*)
            }

            pub fn text(self) -> Option<&'static str> {
                match self {
                    $(Self::$other => None,)*
                    $(Self::$op => Some($text),)*
                    $(Self::$keyword => Some($lexeme),)*
                }
            }
        }
    };
}

token_kinds! {
    other {
        Eof
        ScriptTag
        Identifier
        Integer
        Double
        Hexadecimal
        String
    }
    operators {
        InterpolationIdentifier "$"
        InterpolationExpression "${"
        OpenParen "("
        CloseParen ")"
        OpenBracket "["
        CloseBracket "]"
        OpenBrace "{"
        CloseBrace "}"
        Index "[]"
        IndexEq "[]="
        Semicolon ";"
        Comma ","
        Colon ":"
        Period "."
        PeriodPeriod ".."
        QuestionPeriodPeriod "?.."
        PeriodPeriodPeriod "..."
        PeriodPeriodPeriodQuestion "...?"
        QuestionPeriod "?."
        Question "?"
        QuestionQuestion "??"
        QuestionQuestionEq "??="
        At "@"
        Hash "#"
        Backslash "\\"
        Backtick "`"
        Arrow "=>"
        ThinArrow "->"
        Eq "="
        EqEq "=="
        EqEqEq "==="
        Bang "!"
        BangEq "!="
        BangEqEq "!=="
        Plus "+"
        PlusPlus "++"
        PlusEq "+="
        Minus "-"
        MinusMinus "--"
        MinusEq "-="
        Star "*"
        StarEq "*="
        Slash "/"
        SlashEq "/="
        TildeSlash "~/"
        TildeSlashEq "~/="
        Percent "%"
        PercentEq "%="
        Tilde "~"
        Amp "&"
        AmpAmp "&&"
        AmpAmpEq "&&="
        AmpEq "&="
        Bar "|"
        BarBar "||"
        BarBarEq "||="
        BarEq "|="
        Caret "^"
        CaretEq "^="
        Lt "<"
        LtEq "<="
        LtLt "<<"
        LtLtEq "<<="
        Gt ">"
        GtEq ">="
        GtGt ">>"
        GtGtEq ">>="
        GtGtGt ">>>"
        GtGtGtEq ">>>="
    }
    keywords {
        KwAbstract "abstract"
        KwAs "as"
        KwAssert "assert"
        KwAsync "async"
        KwAugment "augment"
        KwAwait "await"
        KwBase "base"
        KwBreak "break"
        KwCase "case"
        KwCatch "catch"
        KwClass "class"
        KwConst "const"
        KwContinue "continue"
        KwCovariant "covariant"
        KwDefault "default"
        KwDeferred "deferred"
        KwDo "do"
        KwDynamic "dynamic"
        KwElse "else"
        KwEnum "enum"
        KwExport "export"
        KwExtends "extends"
        KwExtension "extension"
        KwExternal "external"
        KwFactory "factory"
        KwFalse "false"
        KwFinal "final"
        KwFinally "finally"
        KwFor "for"
        KwFunction "Function"
        KwGet "get"
        KwHide "hide"
        KwIf "if"
        KwImplements "implements"
        KwImport "import"
        KwIn "in"
        KwInout "inout"
        KwInterface "interface"
        KwIs "is"
        KwLate "late"
        KwLibrary "library"
        KwMixin "mixin"
        KwNative "native"
        KwNew "new"
        KwNull "null"
        KwOf "of"
        KwOn "on"
        KwOperator "operator"
        KwOut "out"
        KwPart "part"
        KwPatch "patch"
        KwRequired "required"
        KwRethrow "rethrow"
        KwReturn "return"
        KwSealed "sealed"
        KwSet "set"
        KwShow "show"
        KwSource "source"
        KwStatic "static"
        KwSuper "super"
        KwSwitch "switch"
        KwSync "sync"
        KwThis "this"
        KwThrow "throw"
        KwTrue "true"
        KwTry "try"
        KwType "type"
        KwTypedef "typedef"
        KwVar "var"
        KwVoid "void"
        KwWhen "when"
        KwWhile "while"
        KwWith "with"
        KwYield "yield"
    }
}
