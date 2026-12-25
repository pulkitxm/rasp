use crate::lexer::Lexeme;
use crate::syntax::{Keyword, TokenKind};

#[derive(Clone, Copy, Debug)]
pub struct TokenSpec {
    pub kind: TokenKind,
    pub keyword: Option<Keyword>,
    pub remapping: Option<TokenKind>,
    pub allow_at_start_of_line: bool,
}

impl TokenSpec {
    #[must_use]
    pub const fn remapped(mut self, kind: TokenKind) -> Self {
        self.remapping = Some(kind);
        self
    }

    #[must_use]
    pub const fn on_same_line(mut self) -> Self {
        self.allow_at_start_of_line = false;
        self
    }

    pub fn matches(&self, lexeme: &Lexeme<'_>) -> bool {
        if !self.allow_at_start_of_line && lexeme.is_at_start_of_line {
            return false;
        }
        match self.keyword {
            Some(keyword) => {
                matches!(lexeme.kind, TokenKind::Keyword | TokenKind::Identifier)
                    && lexeme.keyword == Some(keyword)
            }
            None => lexeme.kind == self.kind,
        }
    }
}

impl From<TokenKind> for TokenSpec {
    fn from(kind: TokenKind) -> Self {
        Self {
            kind,
            keyword: None,
            remapping: None,
            allow_at_start_of_line: true,
        }
    }
}

impl From<Keyword> for TokenSpec {
    fn from(keyword: Keyword) -> Self {
        Self {
            kind: TokenKind::Keyword,
            keyword: Some(keyword),
            remapping: None,
            allow_at_start_of_line: true,
        }
    }
}

pub trait SpecSet: Copy {
    fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec>;
}

macro_rules! single_spec {
    ($($name:ty),*) => {
        $(impl SpecSet for $name {
            fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec> {
                let spec = TokenSpec::from(self);
                spec.matches(lexeme).then_some(spec)
            }
        })*
    };
}

single_spec!(TokenKind, Keyword, TokenSpec);

impl<T: SpecSet, const N: usize> SpecSet for [T; N] {
    fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec> {
        self.into_iter().find_map(|spec| spec.find(lexeme))
    }
}

impl<T: SpecSet> SpecSet for &[T] {
    fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec> {
        self.iter().find_map(|spec| spec.find(lexeme))
    }
}

macro_rules! tuple_specs {
    ($(($($name:ident)*))*) => {
        $(impl<$($name: SpecSet),*> SpecSet for ($($name,)*) {
            fn find(self, lexeme: &Lexeme<'_>) -> Option<TokenSpec> {
                #[allow(non_snake_case, reason = "the names stand for the tuple fields")]
                let ($($name,)*) = self;
                None$(.or_else(|| $name.find(lexeme)))*
            }
        })*
    };
}

tuple_specs! {
    (A B)
    (A B C)
    (A B C D)
    (A B C D E)
    (A B C D E F)
    (A B C D E F G)
    (A B C D E F G H)
}
