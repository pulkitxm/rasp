/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::fmt;

macro_rules! keywords {
    (words { $($word:ident = $text:literal,)+ } symbols { $($symbol:ident = $mark:literal,)+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword {
            $($word,)+
            $($symbol,)+
        }

        impl Keyword {
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$word => $text,)+
                    $(Self::$symbol => $mark,)+
                }
            }

            #[must_use]
            pub fn from_word(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$word),)+
                    _ => None,
                }
            }
        }
    };
}

keywords! {
    words {
        Syntax = "syntax",
        Edition = "edition",
        Import = "import",
        Weak = "weak",
        Public = "public",
        Package = "package",
        Message = "message",
        Enum = "enum",
        Service = "service",
        Extend = "extend",
        Option = "option",
        Group = "group",
        Oneof = "oneof",
        Extensions = "extensions",
        Reserved = "reserved",
        Rpc = "rpc",
        Returns = "returns",
        To = "to",
        Optional = "optional",
        Repeated = "repeated",
        Required = "required",
        Stream = "stream",
        Export = "export",
        Local = "local",
        Int32 = "int32",
        Int64 = "int64",
        Uint32 = "uint32",
        Uint64 = "uint64",
        Sint32 = "sint32",
        Sint64 = "sint64",
        Fixed32 = "fixed32",
        Fixed64 = "fixed64",
        Sfixed32 = "sfixed32",
        Sfixed64 = "sfixed64",
        Float = "float",
        Double = "double",
        Bool = "bool",
        String = "string",
        Bytes = "bytes",
        Inf = "inf",
        Nan = "nan",
        True = "true",
        False = "false",
        Null = "null",
        Map = "map",
        Max = "max",
        In = "in",
        Default = "default",
        JsonName = "json_name",
    }
    symbols {
        Semicolon = ";",
        Comma = ",",
        Dot = ".",
        Colon = ":",
        At = "@",
        Hash = "#",
        Dollar = "$",
        Tilde = "~",
        Plus = "+",
        Minus = "-",
        Star = "*",
        Slash = "/",
        Percent = "%",
        Bang = "!",
        Question = "?",
        And = "&&",
        Or = "||",
        Equals = "=",
        LeftParen = "(",
        RightParen = ")",
        LeftBracket = "[",
        RightBracket = "]",
        LeftBrace = "{",
        RightBrace = "}",
        Less = "<",
        Greater = ">",
        LineComment = "//",
        BlockComment = "/* ... */",
        Parens = "(...)",
        Brackets = "[...]",
        Braces = "{...}",
        Angles = "<...>",
    }
}

impl Keyword {
    #[must_use]
    pub fn is_field_modifier(self) -> bool {
        matches!(self, Self::Optional | Self::Repeated | Self::Required)
    }

    #[must_use]
    pub fn is_type_modifier(self) -> bool {
        matches!(self, Self::Export | Self::Local)
    }

    #[must_use]
    pub fn is_import_modifier(self) -> bool {
        matches!(self, Self::Weak | Self::Public | Self::Option)
    }

    #[must_use]
    pub fn is_method_modifier(self) -> bool {
        self == Self::Stream
    }

    #[must_use]
    pub fn is_modifier(self) -> bool {
        self.is_method_modifier() || self.is_type_modifier() || self.is_import_modifier()
    }

    pub(super) fn is_open(self) -> bool {
        matches!(self, Self::LeftParen | Self::LeftBracket | Self::LeftBrace)
    }

    pub(super) fn closing(self) -> Option<Self> {
        match self {
            Self::LeftParen => Some(Self::RightParen),
            Self::LeftBracket => Some(Self::RightBracket),
            Self::LeftBrace => Some(Self::RightBrace),
            _ => None,
        }
    }

    pub(super) fn opening(self) -> Option<Self> {
        match self {
            Self::RightParen => Some(Self::LeftParen),
            Self::RightBracket => Some(Self::LeftBracket),
            Self::RightBrace => Some(Self::LeftBrace),
            _ => None,
        }
    }

    pub(super) fn fused(self) -> Self {
        match self {
            Self::LeftParen | Self::RightParen => Self::Parens,
            Self::LeftBracket | Self::RightBracket => Self::Brackets,
            Self::LeftBrace | Self::RightBrace => Self::Braces,
            Self::Less | Self::Greater => Self::Angles,
            other => other,
        }
    }
}

impl fmt::Display for Keyword {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "`{}`", self.as_str())
    }
}
