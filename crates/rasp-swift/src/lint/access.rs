use super::declarations::TypeDeclaration;
use crate::syntax::{
    DeclModifierListSyntax, DeclModifierSyntax, Keyword, SyntaxCollection, SyntaxKind,
};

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
        level_modifier(modifiers).map(|(level, _)| level)
    }
}

pub struct AccessScopes {
    is_effective: bool,
    scopes: Vec<AccessScope>,
}

struct AccessScope {
    level: AccessLevel,
    members: MemberLevel,
}

enum MemberLevel {
    Own,
    OwnOrInherited,
    Inherited,
}

impl AccessScopes {
    pub const fn new(is_effective: bool) -> Self {
        Self {
            is_effective,
            scopes: Vec::new(),
        }
    }

    pub fn enter(&mut self, declaration: TypeDeclaration<'_>) {
        self.scopes.push(AccessScope {
            level: self.level_for_members(declaration.modifiers),
            members: match declaration.node.kind() {
                SyntaxKind::ExtensionDecl => MemberLevel::OwnOrInherited,
                SyntaxKind::ProtocolDecl => MemberLevel::Inherited,
                _ => MemberLevel::Own,
            },
        });
    }

    fn level_for_members(&self, modifiers: DeclModifierListSyntax<'_>) -> AccessLevel {
        match self.scopes.last().map(|parent| &parent.members) {
            Some(MemberLevel::Own) if !self.is_effective => {
                AccessLevel::explicit(modifiers).unwrap_or(AccessLevel::Internal)
            }
            _ => self.level(modifiers),
        }
    }

    pub fn leave(&mut self) {
        self.scopes.pop();
    }

    pub fn current(&self) -> AccessLevel {
        self.scopes
            .last()
            .map_or(AccessLevel::Internal, |scope| scope.level)
    }

    pub fn level(&self, modifiers: DeclModifierListSyntax<'_>) -> AccessLevel {
        let explicit = AccessLevel::explicit(modifiers);
        let Some(parent) = self.scopes.last() else {
            return explicit.unwrap_or(AccessLevel::Internal);
        };
        match (&parent.members, explicit) {
            (MemberLevel::Inherited, _) | (MemberLevel::OwnOrInherited, None) => parent.level,
            (MemberLevel::OwnOrInherited, Some(level)) => level,
            (MemberLevel::Own, Some(level)) if !self.is_effective => level,
            (MemberLevel::Own, level) => level.unwrap_or(AccessLevel::Internal).min(parent.level),
        }
    }
}

pub fn level_modifier(
    modifiers: DeclModifierListSyntax<'_>,
) -> Option<(AccessLevel, DeclModifierSyntax<'_>)> {
    modifiers
        .iter()
        .find_map(|modifier| Some((AccessLevel::of_modifier(modifier)?, modifier)))
}
