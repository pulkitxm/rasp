/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::keyword::Keyword;
use super::token::{Cursor, Span, TokenId, TokenKind, Tokens};
use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
}

#[derive(Debug)]
pub struct File<'a> {
    pub tokens: Tokens<'a>,
    pub decls: Vec<Decl>,
    pub errors: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Path {
    pub start: TokenId,
    pub end: TokenId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathComponent {
    pub separator: Option<TokenId>,
    pub name: Option<TokenId>,
}

#[derive(Debug)]
pub struct Item<T> {
    pub value: T,
    pub delimiter: Option<TokenId>,
}

#[derive(Debug)]
pub enum Decl {
    Empty(TokenId),
    Syntax(Syntax),
    Package(Package),
    Import(Import),
    Range(Range),
    Body(Body),
    Def(Box<Def>),
}

#[derive(Debug)]
pub struct Syntax {
    pub keyword: TokenId,
    pub equals: Option<TokenId>,
    pub value: Option<Expr>,
    pub options: Option<CompactOptions>,
    pub semicolon: Option<TokenId>,
}

#[derive(Debug)]
pub struct Package {
    pub keyword: TokenId,
    pub path: Option<Path>,
    pub options: Option<CompactOptions>,
    pub semicolon: Option<TokenId>,
}

#[derive(Debug)]
pub struct Import {
    pub keyword: TokenId,
    pub modifiers: Vec<TokenId>,
    pub path: Option<Expr>,
    pub options: Option<CompactOptions>,
    pub semicolon: Option<TokenId>,
}

#[derive(Debug)]
pub struct Range {
    pub keyword: TokenId,
    pub ranges: Vec<Item<Expr>>,
    pub options: Option<CompactOptions>,
    pub semicolon: Option<TokenId>,
}

#[derive(Debug)]
pub struct Body {
    pub braces: TokenId,
    pub decls: Vec<Decl>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DefKind {
    Invalid,
    Message,
    Enum,
    Service,
    Extend,
    Oneof,
    Group,
    Method,
    Option,
    EnumValue,
    Field,
}

#[derive(Debug)]
pub struct Def {
    pub ty: Option<Type>,
    pub name: Option<Path>,
    pub signature: Option<Signature>,
    pub equals: Option<TokenId>,
    pub value: Option<Expr>,
    pub options: Option<CompactOptions>,
    pub body: Option<Body>,
    pub semicolon: Option<TokenId>,
    pub kind: DefKind,
}

#[derive(Debug, Default)]
pub struct Signature {
    pub inputs: Option<TypeList>,
    pub returns: Option<TokenId>,
    pub outputs: Option<TypeList>,
}

#[derive(Debug)]
pub struct TypeList {
    pub brackets: Option<TokenId>,
    pub types: Vec<Item<Type>>,
}

#[derive(Debug)]
pub enum Type {
    Path(Path),
    Prefixed(Box<PrefixedType>),
    Generic(Box<GenericType>),
}

#[derive(Debug)]
pub struct PrefixedType {
    pub prefix: TokenId,
    pub ty: Type,
}

#[derive(Debug)]
pub struct GenericType {
    pub path: Path,
    pub args: TypeList,
}

#[derive(Debug)]
pub struct CompactOptions {
    pub brackets: TokenId,
    pub entries: Vec<Item<CompactOption>>,
}

#[derive(Debug)]
pub struct CompactOption {
    pub path: Path,
    pub equals: Option<TokenId>,
    pub value: Expr,
}

#[derive(Debug)]
pub enum Expr {
    Literal(TokenId),
    Path(Path),
    Prefixed(Box<PrefixedExpr>),
    Range(Box<RangeExpr>),
    Array(Array),
    Dict(Dict),
    Field(Box<FieldExpr>),
}

#[derive(Debug)]
pub struct PrefixedExpr {
    pub prefix: TokenId,
    pub expr: Option<Expr>,
}

#[derive(Debug)]
pub struct RangeExpr {
    pub start: Expr,
    pub to: TokenId,
    pub end: Option<Expr>,
}

#[derive(Debug)]
pub struct Array {
    pub brackets: TokenId,
    pub elements: Vec<Item<Expr>>,
}

#[derive(Debug)]
pub struct Dict {
    pub braces: TokenId,
    pub fields: Vec<Item<FieldExpr>>,
}

#[derive(Debug)]
pub struct FieldExpr {
    pub key: Option<Expr>,
    pub colon: Option<TokenId>,
    pub value: Option<Expr>,
}

impl File<'_> {
    pub(super) fn error_at(&self, offset: usize, message: impl Into<String>) -> Error {
        let (line, column) = self.tokens.position(offset);
        Error {
            line,
            column,
            message: message.into(),
        }
    }
}

impl Path {
    #[must_use]
    pub fn token(token: TokenId) -> Self {
        Self {
            start: token,
            end: token,
        }
    }

    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        tokens.span(self.start).join(tokens.span(self.end))
    }

    #[must_use]
    pub fn ident(&self, tokens: &Tokens<'_>) -> Option<TokenId> {
        (self.start == self.end && tokens.kind(self.start) == TokenKind::Ident)
            .then_some(self.start)
    }

    #[must_use]
    pub fn keyword(&self, tokens: &Tokens<'_>) -> Option<Keyword> {
        self.ident(tokens).and_then(|ident| tokens.keyword(ident))
    }

    pub fn components<'t>(
        &self,
        tokens: &'t Tokens<'t>,
    ) -> impl Iterator<Item = PathComponent> + use<'t> {
        let mut cursor = Cursor::between(tokens, self.start, self.end);
        std::iter::from_fn(move || {
            let first = cursor.next(tokens)?;
            if !is_separator(tokens, first) {
                return Some(PathComponent {
                    separator: None,
                    name: Some(first),
                });
            }
            let name = cursor.peek().filter(|next| !is_separator(tokens, *next));
            if name.is_some() {
                cursor.next(tokens);
            }
            Some(PathComponent {
                separator: Some(first),
                name,
            })
        })
    }

    #[must_use]
    pub fn is_absolute(&self, tokens: &Tokens<'_>) -> bool {
        is_separator(tokens, self.start)
    }

    #[must_use]
    pub fn split_first(&self, tokens: &Tokens<'_>) -> (Self, Option<Self>) {
        let mut components = self.components(tokens);
        let (Some(first), Some(second)) = (components.next(), components.next()) else {
            return (*self, None);
        };
        (
            Self {
                start: self.start,
                end: first.name.or(first.separator).unwrap_or(self.start),
            },
            Some(Self {
                start: second.separator.or(second.name).unwrap_or(self.end),
                end: self.end,
            }),
        )
    }
}

fn is_separator(tokens: &Tokens<'_>, token: TokenId) -> bool {
    matches!(tokens.keyword(token), Some(Keyword::Dot | Keyword::Slash))
}

fn extension(tokens: &Tokens<'_>, name: TokenId) -> Option<Path> {
    if tokens.is_leaf(name) {
        return None;
    }
    let children = tokens.children(name);
    Some(Path {
        start: children.peek()?,
        end: children.last(tokens)?,
    })
}

impl PathComponent {
    #[must_use]
    pub fn extension(&self, tokens: &Tokens<'_>) -> Option<Path> {
        extension(tokens, self.name?)
    }

    #[must_use]
    pub fn ident(&self, tokens: &Tokens<'_>) -> Option<TokenId> {
        self.name
            .filter(|name| tokens.kind(*name) == TokenKind::Ident)
    }
}

impl Decl {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        match self {
            Self::Empty(token) => tokens.span(*token),
            Self::Syntax(decl) => decl.span(tokens),
            Self::Package(decl) => decl.span(tokens),
            Self::Import(decl) => decl.span(tokens),
            Self::Range(decl) => decl.span(tokens),
            Self::Body(decl) => tokens.span(decl.braces),
            Self::Def(decl) => decl.span(tokens),
        }
    }

    #[must_use]
    pub fn options(&self) -> Option<&CompactOptions> {
        match self {
            Self::Empty(_) | Self::Body(_) => None,
            Self::Syntax(decl) => decl.options.as_ref(),
            Self::Package(decl) => decl.options.as_ref(),
            Self::Import(decl) => decl.options.as_ref(),
            Self::Range(decl) => decl.options.as_ref(),
            Self::Def(decl) => decl.options.as_ref(),
        }
    }
}

fn token_span(tokens: &Tokens<'_>, token: Option<TokenId>) -> Option<Span> {
    token.map(|token| tokens.span(token))
}

fn expr_span(tokens: &Tokens<'_>, expr: Option<&Expr>) -> Option<Span> {
    expr.map(|expr| expr.span(tokens))
}

fn joined(tokens: &Tokens<'_>, keyword: TokenId, parts: [Option<Span>; 3]) -> Span {
    let first = tokens.span(keyword);
    Span::cover(parts).map_or(first, |span| first.join(span))
}

impl Syntax {
    #[must_use]
    pub fn is_edition(&self, tokens: &Tokens<'_>) -> bool {
        tokens.is(self.keyword, Keyword::Edition)
    }

    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        let parts = [
            token_span(tokens, self.equals),
            expr_span(tokens, self.value.as_ref()),
            token_span(tokens, self.semicolon),
        ];
        joined(tokens, self.keyword, parts)
    }
}

impl Package {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        let parts = [
            self.path.map(|path| path.span(tokens)),
            token_span(tokens, self.semicolon),
            None,
        ];
        joined(tokens, self.keyword, parts)
    }
}

impl Import {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        let parts = [
            expr_span(tokens, self.path.as_ref()),
            token_span(tokens, self.semicolon),
            None,
        ];
        joined(tokens, self.keyword, parts)
    }
}

impl Range {
    #[must_use]
    pub fn is_reserved(&self, tokens: &Tokens<'_>) -> bool {
        tokens.is(self.keyword, Keyword::Reserved)
    }

    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        let ranges = self.ranges.iter().map(|item| Some(item.value.span(tokens)));
        let parts = [
            Span::cover(ranges),
            self.options.as_ref().map(|options| options.span(tokens)),
            token_span(tokens, self.semicolon),
        ];
        joined(tokens, self.keyword, parts)
    }
}

impl Def {
    #[must_use]
    pub fn keyword(&self, tokens: &Tokens<'_>) -> Option<TokenId> {
        let modified = matches!(self.ty, Some(Type::Prefixed(_)));
        let Type::Path(path) = self.ty.as_ref()?.without_prefixes() else {
            return None;
        };
        let ident = path.ident(tokens)?;
        let applies = match tokens.keyword(ident)? {
            Keyword::Option => !modified,
            Keyword::Rpc => self.signature.is_some(),
            Keyword::Message
            | Keyword::Enum
            | Keyword::Service
            | Keyword::Extend
            | Keyword::Oneof
            | Keyword::Group => self.body.is_some(),
            _ => false,
        };
        applies.then_some(ident)
    }

    pub(super) fn classify(&self, tokens: &Tokens<'_>) -> DefKind {
        let keyword = self
            .keyword(tokens)
            .and_then(|keyword| tokens.keyword(keyword));
        match keyword {
            Some(Keyword::Message) => DefKind::Message,
            Some(Keyword::Enum) => DefKind::Enum,
            Some(Keyword::Service) => DefKind::Service,
            Some(Keyword::Extend) => DefKind::Extend,
            Some(Keyword::Oneof) => DefKind::Oneof,
            Some(Keyword::Group) => DefKind::Group,
            Some(Keyword::Rpc) => DefKind::Method,
            Some(Keyword::Option) => DefKind::Option,
            _ if self.ty.is_none() => DefKind::EnumValue,
            _ => DefKind::Field,
        }
    }

    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        Span::cover([
            self.ty.as_ref().map(|ty| ty.span(tokens)),
            self.name.map(|name| name.span(tokens)),
            self.signature.as_ref().and_then(|sig| sig.span(tokens)),
            token_span(tokens, self.equals),
            expr_span(tokens, self.value.as_ref()),
            self.options.as_ref().map(|options| options.span(tokens)),
            self.body.as_ref().map(|body| tokens.span(body.braces)),
            token_span(tokens, self.semicolon),
        ])
        .unwrap_or(Span::at(0))
    }
}

impl Signature {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Option<Span> {
        Span::cover([
            self.inputs.as_ref().and_then(|list| list.span(tokens)),
            token_span(tokens, self.returns),
            self.outputs.as_ref().and_then(|list| list.span(tokens)),
        ])
    }
}

impl TypeList {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Option<Span> {
        match self.brackets {
            Some(brackets) => Some(tokens.span(brackets)),
            None => Span::cover(self.types.iter().map(|item| Some(item.value.span(tokens)))),
        }
    }
}

impl Type {
    #[must_use]
    pub fn without_prefixes(&self) -> &Self {
        let mut ty = self;
        while let Self::Prefixed(prefixed) = ty {
            ty = &prefixed.ty;
        }
        ty
    }

    pub fn prefixes(&self) -> impl Iterator<Item = TokenId> + '_ {
        let mut ty = self;
        std::iter::from_fn(move || {
            let Self::Prefixed(prefixed) = ty else {
                return None;
            };
            ty = &prefixed.ty;
            Some(prefixed.prefix)
        })
    }

    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        let inner = match self.without_prefixes() {
            Self::Path(path) => path.span(tokens),
            Self::Generic(generic) => generic.span(tokens),
            Self::Prefixed(prefixed) => tokens.span(prefixed.prefix),
        };
        self.prefixes()
            .next()
            .map_or(inner, |prefix| tokens.span(prefix).join(inner))
    }
}

impl GenericType {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        let path = self.path.span(tokens);
        self.args.span(tokens).map_or(path, |args| path.join(args))
    }

    #[must_use]
    pub fn is_map(&self, tokens: &Tokens<'_>) -> bool {
        self.path.keyword(tokens) == Some(Keyword::Map)
    }
}

impl CompactOptions {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        tokens.span(self.brackets)
    }
}

impl CompactOption {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        self.path.span(tokens).join(self.value.span(tokens))
    }
}

impl Expr {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Span {
        match self {
            Self::Literal(token) => tokens.span(*token),
            Self::Path(path) => path.span(tokens),
            Self::Prefixed(prefixed) => {
                let prefix = tokens.span(prefixed.prefix);
                expr_span(tokens, prefixed.expr.as_ref()).map_or(prefix, |expr| prefix.join(expr))
            }
            Self::Range(range) => {
                let start = range.start.span(tokens).join(tokens.span(range.to));
                expr_span(tokens, range.end.as_ref()).map_or(start, |end| start.join(end))
            }
            Self::Array(array) => tokens.span(array.brackets),
            Self::Dict(dict) => tokens.span(dict.braces),
            Self::Field(field) => field.span(tokens).unwrap_or(Span::at(0)),
        }
    }
}

impl FieldExpr {
    #[must_use]
    pub fn span(&self, tokens: &Tokens<'_>) -> Option<Span> {
        Span::cover([
            expr_span(tokens, self.key.as_ref()),
            token_span(tokens, self.colon),
            expr_span(tokens, self.value.as_ref()),
        ])
    }
}
