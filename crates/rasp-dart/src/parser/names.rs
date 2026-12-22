use super::kinds::{
    is_built_in, is_identifier, is_modifier_keyword, is_pseudo, is_top_level_keyword,
};
use super::{BodyKind, Parser};
use crate::Result;
use crate::ast::{DottedName, NodeId, SimpleIdentifier};
use crate::token::{TokenId, TokenKind};

fn starts_top_level(kind: TokenKind) -> bool {
    use TokenKind as T;
    is_top_level_keyword(kind)
        || matches!(
            kind,
            T::KwConst | T::KwGet | T::KwFinal | T::KwSet | T::KwVar | T::KwVoid | T::Eof
        )
}

fn starts_member(kind: TokenKind) -> bool {
    use TokenKind as T;
    is_modifier_keyword(kind) || matches!(kind, T::At | T::KwGet | T::KwSet | T::KwVoid | T::Eof)
}

fn follows_class_name(kind: TokenKind) -> bool {
    use TokenKind as T;
    matches!(
        kind,
        T::Lt
            | T::OpenBrace
            | T::KwExtends
            | T::KwWith
            | T::KwImplements
            | T::KwOn
            | T::Eq
            | T::OpenParen
            | T::Period
            | T::Eof
    )
}

impl Parser {
    pub(super) fn is_identifier(&self) -> bool {
        is_identifier(self.kind())
    }

    fn accept_name(&mut self, accepted: bool) -> Result<TokenId> {
        if accepted {
            Ok(self.bump())
        } else if self.is_word() {
            let word = self.lexeme(self.cursor);
            self.fail(format!("'{word}' can't be used as an identifier here"))
        } else {
            self.fail("expected an identifier")
        }
    }

    pub(super) fn declared_name(&mut self) -> Result<TokenId> {
        self.accept_name(self.is_identifier())
    }

    pub(super) fn is_plain_sync(&self) -> bool {
        self.body_kind == BodyKind::Sync
    }

    pub(super) fn scoped_name(&mut self) -> Result<TokenId> {
        let reserved = matches!(self.kind(), TokenKind::KwAwait | TokenKind::KwYield);
        if reserved && !self.is_plain_sync() {
            return self.fail(
                "'await' and 'yield' can't be used as identifiers in an asynchronous or \
                 generator function",
            );
        }
        self.declared_name()
    }

    pub(super) fn scoped_identifier(&mut self) -> Result<NodeId> {
        let token = self.scoped_name()?;
        Ok(self.add(SimpleIdentifier { token }))
    }

    pub(super) fn expression_name(&mut self) -> Result<NodeId> {
        if self.at(TokenKind::KwAwait) && is_identifier(self.next_kind()) {
            return self.unexpected();
        }
        self.scoped_identifier()
    }

    pub(super) fn is_constructor_name(&self, id: TokenId) -> bool {
        let kind = self.kind_of(id);
        kind == TokenKind::KwNew || is_identifier(kind)
    }

    fn new_as_name(&mut self) -> Result<Option<TokenId>> {
        if !self.at(TokenKind::KwNew) {
            return Ok(None);
        }
        self.require(
            self.features.constructor_tearoffs,
            self.cursor,
            "constructor-tearoffs",
        )?;
        Ok(Some(self.bump()))
    }

    pub(super) fn member_name_or_new(&mut self) -> Result<TokenId> {
        match self.new_as_name()? {
            Some(token) => Ok(token),
            None => self.declared_name(),
        }
    }

    pub(super) fn selector_name(&mut self) -> Result<NodeId> {
        match self.new_as_name()? {
            Some(token) => Ok(self.add(SimpleIdentifier { token })),
            None => self.expression_name(),
        }
    }

    pub(super) fn constructor_name(&mut self) -> Result<NodeId> {
        match self.new_as_name()? {
            Some(token) => Ok(self.add(SimpleIdentifier { token })),
            None => self.scoped_identifier(),
        }
    }

    pub(super) fn class_name(&mut self) -> Result<TokenId> {
        let kind = self.kind();
        let followed = follows_class_name(self.next_kind());
        let misplaced = (starts_top_level(kind) || follows_class_name(kind)) && !followed;
        self.accept_name(
            kind == TokenKind::Identifier || is_pseudo(kind) || (is_built_in(kind) && !misplaced),
        )
    }

    pub(super) fn enum_name(&mut self) -> Result<TokenId> {
        self.accept_name(self.is_identifier() && !starts_top_level(self.kind()))
    }

    fn name_followed_by(&mut self, follows: fn(TokenKind) -> bool) -> Result<TokenId> {
        let kind = self.kind();
        self.accept_name(
            is_identifier(kind) && (!starts_top_level(kind) || follows(self.next_kind())),
        )
    }

    pub(super) fn combinator_name(&mut self) -> Result<NodeId> {
        use TokenKind as T;
        let token = self.name_followed_by(|kind| {
            matches!(
                kind,
                T::Semicolon | T::Comma | T::KwIf | T::KwAs | T::KwShow | T::KwHide | T::Eof
            )
        })?;
        Ok(self.add(SimpleIdentifier { token }))
    }

    pub(super) fn top_level_function_name(&mut self) -> Result<TokenId> {
        use TokenKind as T;
        self.name_followed_by(|kind| {
            matches!(
                kind,
                T::Lt | T::OpenParen | T::OpenBrace | T::Arrow | T::KwAsync | T::KwSync | T::Eof
            )
        })
    }

    pub(super) fn top_level_variable_name(&mut self) -> Result<TokenId> {
        use TokenKind as T;
        self.name_followed_by(|kind| matches!(kind, T::Semicolon | T::Eq | T::Comma | T::Eof))
    }

    pub(super) fn library_name(&mut self) -> Result<NodeId> {
        self.dotted(|parser| {
            parser.name_followed_by(|kind| {
                matches!(
                    kind,
                    TokenKind::Period | TokenKind::Semicolon | TokenKind::Eof
                )
            })
        })
    }

    pub(super) fn configuration_name(&mut self) -> Result<NodeId> {
        self.dotted(|parser| {
            let kind = parser.kind();
            let follows = matches!(
                parser.next_kind(),
                TokenKind::Period | TokenKind::EqEq | TokenKind::CloseParen | TokenKind::Eof
            );
            parser.accept_name(is_identifier(kind) && (!is_top_level_keyword(kind) || follows))
        })
    }

    fn dotted(&mut self, name: impl Fn(&mut Self) -> Result<TokenId>) -> Result<NodeId> {
        let mut tokens = vec![name(self)?];
        while let Some(period) = self.eat(TokenKind::Period) {
            tokens.push(period);
            tokens.push(name(self)?);
        }
        let tokens = self.ast.token_list(&tokens);
        Ok(self.add(DottedName { tokens }))
    }

    pub(super) fn import_prefix(&mut self) -> Result<NodeId> {
        use TokenKind as T;
        let kind = self.kind();
        let follows = matches!(
            self.next_kind(),
            T::Semicolon | T::KwIf | T::KwShow | T::KwHide | T::KwDeferred | T::KwAs | T::Eof
        );
        let token = self.accept_name(
            kind == T::Identifier || is_pseudo(kind) || (is_built_in(kind) && follows),
        )?;
        Ok(self.add(SimpleIdentifier { token }))
    }

    pub(super) fn typedef_name(&mut self) -> Result<TokenId> {
        use TokenKind as T;
        let kind = self.kind();
        let follows = matches!(
            self.next_kind(),
            T::OpenParen | T::Lt | T::Eq | T::Semicolon | T::Eof
        );
        self.accept_name(kind == T::Identifier || is_pseudo(kind) || (is_built_in(kind) && follows))
    }

    pub(super) fn type_variable_name(&mut self) -> Result<TokenId> {
        let kind = self.kind();
        let misplaced = starts_top_level(kind) || starts_member(kind);
        self.accept_name(
            kind == TokenKind::Identifier || is_pseudo(kind) || (is_built_in(kind) && !misplaced),
        )
    }
}
