use crate::syntax::{DeclModifierListSyntax, DeclModifierSyntax, Keyword, SyntaxCollection};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessLevel {
    Private,
    Fileprivate,
    Internal,
    Package,
    Public,
    Open,
}

impl AccessLevel {
    pub const fn from_keyword(keyword: Keyword) -> Option<Self> {
        Some(match keyword {
            Keyword::Private => Self::Private,
            Keyword::Fileprivate => Self::Fileprivate,
            Keyword::Internal => Self::Internal,
            Keyword::Package => Self::Package,
            Keyword::Public => Self::Public,
            Keyword::Open => Self::Open,
            _ => return None,
        })
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::from_keyword(Keyword::from_text(name)?)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Fileprivate => "fileprivate",
            Self::Internal => "internal",
            Self::Package => "package",
            Self::Public => "public",
            Self::Open => "open",
        }
    }

    pub fn of_modifier(modifier: DeclModifierSyntax<'_>) -> Option<Self> {
        if modifier.detail().is_some() {
            return None;
        }
        Self::from_keyword(modifier.name().keyword()?)
    }

    pub fn explicit(modifiers: DeclModifierListSyntax<'_>) -> Option<Self> {
        modifiers.iter().find_map(Self::of_modifier)
    }
}
