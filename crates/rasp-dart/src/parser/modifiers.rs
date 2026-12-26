use super::Parser;
use super::kinds::{is_built_in, is_identifier, is_modifier_keyword, is_word};
use crate::Result;
use crate::token::{TokenId, TokenKind};

const ORDERED: [TokenKind; 10] = [
    TokenKind::KwAbstract,
    TokenKind::KwAugment,
    TokenKind::KwConst,
    TokenKind::KwCovariant,
    TokenKind::KwExternal,
    TokenKind::KwFinal,
    TokenKind::KwLate,
    TokenKind::KwRequired,
    TokenKind::KwStatic,
    TokenKind::KwVar,
];

#[derive(Clone, Copy, Default)]
pub(super) struct Modifiers {
    found: [Option<TokenId>; ORDERED.len()],
}

impl Modifiers {
    pub(super) fn get(&self, kind: TokenKind) -> Option<TokenId> {
        let index = ORDERED.iter().position(|&known| known == kind)?;
        self.found[index]
    }

    pub(super) fn has(&self, kind: TokenKind) -> bool {
        self.get(kind).is_some()
    }

    fn set(&mut self, kind: TokenKind, token: TokenId) {
        if let Some(index) = ORDERED.iter().position(|&known| known == kind) {
            self.found[index] = Some(token);
        }
    }

    pub(super) fn variable_keyword(&self) -> Option<TokenId> {
        self.get(TokenKind::KwVar)
            .or_else(|| self.get(TokenKind::KwFinal))
            .or_else(|| self.get(TokenKind::KwConst))
    }

    pub(super) fn first(&self, kinds: &[TokenKind]) -> Option<TokenId> {
        kinds.iter().find_map(|&kind| self.get(kind))
    }

    pub(super) fn any(&self) -> Option<TokenId> {
        self.first(&ORDERED)
    }
}

fn never_after(kind: TokenKind) -> &'static [TokenKind] {
    use TokenKind as T;
    match kind {
        T::KwAbstract => &[T::KwVar, T::KwFinal, T::KwConst, T::KwCovariant],
        T::KwAugment => &[
            T::KwVar,
            T::KwFinal,
            T::KwConst,
            T::KwAbstract,
            T::KwCovariant,
            T::KwLate,
            T::KwStatic,
            T::KwExternal,
        ],
        T::KwConst => &[T::KwCovariant, T::KwFinal, T::KwVar, T::KwLate],
        T::KwCovariant => &[T::KwConst, T::KwStatic, T::KwVar, T::KwFinal, T::KwLate],
        T::KwExternal => &[
            T::KwConst,
            T::KwStatic,
            T::KwLate,
            T::KwVar,
            T::KwFinal,
            T::KwCovariant,
        ],
        T::KwFinal => &[T::KwConst, T::KwVar],
        T::KwLate => &[T::KwConst, T::KwVar, T::KwFinal],
        T::KwRequired => &[T::KwConst, T::KwCovariant, T::KwFinal, T::KwVar],
        T::KwStatic => &[T::KwCovariant, T::KwConst, T::KwFinal, T::KwLate, T::KwVar],
        T::KwVar => &[T::KwConst, T::KwFinal],
        _ => &[],
    }
}

impl Parser {
    pub(super) fn is_modifier(&self, id: TokenId) -> bool {
        let kind = self.kind_of(id);
        if !is_modifier_keyword(kind) {
            return false;
        }
        if !is_built_in(kind) {
            return true;
        }
        let next = self.next_of(id);
        let next_kind = self.kind_of(next);
        if is_word(next_kind) && next_kind != TokenKind::KwIn {
            return true;
        }
        if next_kind != TokenKind::OpenParen {
            return false;
        }
        let mut after = self.after_group(next);
        if self.kind_of(after) == TokenKind::Question {
            after = self.next_of(after);
        }
        is_identifier(self.kind_of(after))
            || (matches!(self.kind_of(after), TokenKind::KwThis | TokenKind::KwSuper)
                && self.kind_after(after) == TokenKind::Period)
    }

    pub(super) fn at_modifier(&self) -> bool {
        self.is_modifier(self.cursor)
    }

    pub(super) fn modifiers(&mut self) -> Result<Modifiers> {
        let mut modifiers = Modifiers::default();
        while self.at_modifier() {
            let kind = self.kind();
            if modifiers.has(kind) {
                return self.fail("the same modifier can't be used twice");
            }
            let misplaced = modifiers.first(never_after(kind)).is_some()
                || (kind == TokenKind::KwStatic
                    && self.features.augmentations
                    && modifiers.has(TokenKind::KwAbstract));
            if misplaced {
                let text = self.lexeme(self.cursor);
                return self.fail(format!("the modifier '{text}' can't be used here"));
            }
            let token = self.bump();
            modifiers.set(kind, token);
        }
        Ok(modifiers)
    }

    pub(super) fn refuse(&self, modifiers: &Modifiers, kinds: &[TokenKind]) -> Result<()> {
        match modifiers.first(kinds) {
            Some(token) => self.refuse_modifier(token),
            None => Ok(()),
        }
    }

    pub(super) fn refuse_modifier<T>(&self, token: TokenId) -> Result<T> {
        let text = self.lexeme(token);
        self.fail_at(token, format!("can't have modifier '{text}' here"))
    }
}
