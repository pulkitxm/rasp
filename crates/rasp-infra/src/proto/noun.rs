/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::fmt;

use super::keyword::Keyword;
use super::number::Number;
use super::token::{TokenId, TokenKind, Tokens};
use super::tree::{Decl, DefKind, Expr, Path, Type};

macro_rules! nouns {
    ($($noun:ident = $text:literal,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(super) enum Noun {
            Keyword(Keyword),
            $($noun,)+
        }

        impl fmt::Display for Noun {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    Self::Keyword(keyword) => keyword.fmt(formatter),
                    $(Self::$noun => formatter.write_str($text),)+
                }
            }
        }
    };
}

nouns! {
    Tokens = "tokens",
    Unrecognized = "unrecognized token",
    TopLevel = "file scope",
    Eof = "end-of-file",
    Empty = "empty declaration",
    Syntax = "`syntax` declaration",
    Edition = "`edition` declaration",
    Package = "`package` declaration",
    Import = "import",
    Extensions = "extension range",
    Reserved = "reserved range",
    Body = "definition body",
    Def = "definition",
    Message = "message definition",
    Enum = "enum definition",
    Service = "service definition",
    Extend = "message extension block",
    Oneof = "oneof definition",
    Group = "group definition",
    Option = "option setting",
    CustomOption = "custom option setting",
    Field = "message field",
    EnumValue = "enum value",
    Method = "service method",
    CompactOptions = "compact options",
    MethodInputs = "method parameter list",
    MethodOutputs = "method return type",
    Signature = "method signature",
    FieldTag = "message field tag",
    OptionValue = "option setting value",
    QualifiedName = "qualified name",
    FullyQualifiedName = "fully qualified name",
    ExtensionName = "extension name",
    TypeUrl = "`Any` type URL",
    Expr = "expression",
    Range = "range expression",
    Array = "array expression",
    Dict = "message expression",
    DictField = "message field value",
    TypeName = "type name",
    Type = "type",
    TypeParams = "type parameters",
    MapKey = "map key type",
    MapValue = "map value type",
    Whitespace = "whitespace",
    Comment = "comment",
    Ident = "identifier",
    String = "string literal",
    Float = "floating-point literal",
    Int = "integer literal",
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) subject: Noun,
    preposition: &'static str,
}

impl fmt::Display for Place {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.preposition, self.subject)
    }
}

impl Noun {
    fn place(self, preposition: &'static str) -> Place {
        Place {
            subject: self,
            preposition,
        }
    }

    pub(super) fn within(self) -> Place {
        self.place("in")
    }

    pub(super) fn after(self) -> Place {
        self.place("after")
    }

    pub(super) fn on(self) -> Place {
        self.place("on")
    }

    pub(super) fn of_token(tokens: &Tokens<'_>, token: TokenId) -> Self {
        match tokens.kind(token) {
            TokenKind::Space => Self::Whitespace,
            TokenKind::Comment => Self::Comment,
            TokenKind::Ident => tokens.keyword(token).map_or(Self::Ident, Self::Keyword),
            TokenKind::String => Self::String,
            TokenKind::Number if Number::parse(tokens.text(token)).is_float => Self::Float,
            TokenKind::Number => Self::Int,
            TokenKind::Symbol => tokens
                .keyword(token)
                .map_or(Self::Unrecognized, Self::Keyword),
            TokenKind::Unrecognized => Self::Unrecognized,
        }
    }

    pub(super) fn of_path(tokens: &Tokens<'_>, path: Path) -> Self {
        let mut components = path.components(tokens);
        if let (Some(only), None) = (components.next(), components.next())
            && only.separator.is_none()
        {
            if let Some(ident) = only.ident(tokens) {
                return Self::of_token(tokens, ident);
            }
            if only.extension(tokens).is_some() {
                return Self::ExtensionName;
            }
        }
        if path.is_absolute(tokens) {
            Self::FullyQualifiedName
        } else {
            Self::QualifiedName
        }
    }

    pub(super) fn of_expr(tokens: &Tokens<'_>, expr: &Expr) -> Self {
        let mut expr = expr;
        while let Expr::Prefixed(prefixed) = expr {
            match &prefixed.expr {
                Some(inner) => expr = inner,
                None => return Self::Expr,
            }
        }
        match expr {
            Expr::Literal(token) => Self::of_token(tokens, *token),
            Expr::Path(path) => Self::of_path(tokens, *path),
            Expr::Prefixed(_) => Self::Expr,
            Expr::Range(_) => Self::Range,
            Expr::Array(_) => Self::Array,
            Expr::Dict(_) => Self::Dict,
            Expr::Field(_) => Self::DictField,
        }
    }

    pub(super) fn of_type(ty: &Type) -> Self {
        match ty {
            Type::Path(_) => Self::TypeName,
            Type::Prefixed(_) | Type::Generic(_) => Self::Type,
        }
    }

    pub(super) fn of_decl(tokens: &Tokens<'_>, decl: &Decl) -> Self {
        match decl {
            Decl::Empty(_) => Self::Empty,
            Decl::Syntax(syntax) if syntax.is_edition(tokens) => Self::Edition,
            Decl::Syntax(_) => Self::Syntax,
            Decl::Package(_) => Self::Package,
            Decl::Import(_) => Self::Import,
            Decl::Range(range) if range.is_reserved(tokens) => Self::Reserved,
            Decl::Range(_) => Self::Extensions,
            Decl::Body(_) => Self::Body,
            Decl::Def(def) => {
                let kind = def.classify(tokens);
                let custom = kind == DefKind::Option
                    && def
                        .name
                        .and_then(|name| name.components(tokens).next())
                        .is_some_and(|first| first.extension(tokens).is_some());
                if custom {
                    Self::CustomOption
                } else {
                    Self::of_def(kind)
                }
            }
        }
    }

    pub(super) fn of_def(kind: DefKind) -> Self {
        match kind {
            DefKind::Invalid => Self::Def,
            DefKind::Message => Self::Message,
            DefKind::Enum => Self::Enum,
            DefKind::Service => Self::Service,
            DefKind::Extend => Self::Extend,
            DefKind::Oneof => Self::Oneof,
            DefKind::Group => Self::Group,
            DefKind::Method => Self::Method,
            DefKind::Option => Self::Option,
            DefKind::EnumValue => Self::EnumValue,
            DefKind::Field => Self::Field,
        }
    }
}
