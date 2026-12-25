use super::look::LoopProgress;
use super::{PResult, Parser, TokenSpec};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

pub(super) const DECLARATION_MODIFIERS: [Keyword; 36] = [
    Keyword::UuConsuming,
    Keyword::UuSetterAccess,
    Keyword::UConst,
    Keyword::ULocal,
    Keyword::Async,
    Keyword::Borrowing,
    Keyword::Class,
    Keyword::Consuming,
    Keyword::Convenience,
    Keyword::Distributed,
    Keyword::Dynamic,
    Keyword::Fileprivate,
    Keyword::Final,
    Keyword::Indirect,
    Keyword::Infix,
    Keyword::Internal,
    Keyword::Isolated,
    Keyword::Lazy,
    Keyword::Mutating,
    Keyword::Nonisolated,
    Keyword::Nonmutating,
    Keyword::Open,
    Keyword::Optional,
    Keyword::Override,
    Keyword::Package,
    Keyword::Postfix,
    Keyword::Prefix,
    Keyword::Private,
    Keyword::Public,
    Keyword::Reasync,
    Keyword::Required,
    Keyword::Rethrows,
    Keyword::Static,
    Keyword::Sending,
    Keyword::Unowned,
    Keyword::Weak,
];

pub(super) const fn can_have_parenthesized_argument(modifier: Keyword) -> bool {
    matches!(
        modifier,
        Keyword::Fileprivate
            | Keyword::Internal
            | Keyword::Nonisolated
            | Keyword::Package
            | Keyword::Open
            | Keyword::Private
            | Keyword::Public
            | Keyword::Unowned
    )
}

impl<'a> Parser<'a> {
    pub(super) fn parse_decl_modifier_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        while self.has_progressed(&mut progress)
            && let Some(modifier) = self.find(DECLARATION_MODIFIERS)
        {
            let has_detail = match modifier.keyword {
                Some(Keyword::Reasync | Keyword::Rethrows | Keyword::Sending) => break,
                Some(Keyword::Class) if !self.at_class_modifier() => break,
                Some(keyword) => can_have_parenthesized_argument(keyword),
                None => false,
            };
            let name = self.eat(modifier);
            let detail = if has_detail && self.at(TokenKind::LeftParen) {
                Some(self.parse_modifier_detail(modifier.keyword)?)
            } else {
                None
            };
            elements.push(self.decl_modifier(name, detail));
        }
        Ok(self.collection(SyntaxKind::DeclModifierList, &elements))
    }

    fn at_class_modifier(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.skip_token();
        lookahead.at_start_of_declaration(true, false) || lookahead.at(Keyword::Override)
    }

    pub(super) fn decl_modifier(&self, name: Raw<'a>, detail: Option<Raw<'a>>) -> Raw<'a> {
        self.layout(SyntaxKind::DeclModifier, &[Some(name), detail])
    }

    fn parse_modifier_detail(&mut self, modifier: Option<Keyword>) -> PResult<Raw<'a>> {
        let left_paren = self.expect(TokenKind::LeftParen, "'(' in modifier")?;
        let as_identifier = |keyword| TokenSpec::from(keyword).remapped(TokenKind::Identifier);
        let detail = match modifier {
            Some(Keyword::Unowned) => self.expect(
                [TokenKind::Identifier.into(), as_identifier(Keyword::Set)],
                "modifier argument",
            ),
            Some(Keyword::Nonisolated) => self.expect(
                [Keyword::Unsafe, Keyword::Nonsending].map(as_identifier),
                "'unsafe' or 'nonsending'",
            ),
            _ => self.expect(as_identifier(Keyword::Set), "'set'"),
        }?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end modifier")?;
        Ok(self.layout(
            SyntaxKind::DeclModifierDetail,
            &[Some(left_paren), Some(detail), Some(right_paren)],
        ))
    }
}
