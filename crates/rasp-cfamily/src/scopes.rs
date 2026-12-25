use rustc_hash::FxHashMap;

use crate::line::ScopeType;
use crate::numbers::saturate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Open(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Scope {
    outer: u32,
    kind: ScopeType,
}

#[derive(Debug, Default)]
pub struct Scopes {
    seen: Vec<Scope>,
    places: FxHashMap<Scope, u32>,
    open: Open,
}

impl Scopes {
    pub const fn open(&self) -> Open {
        self.open
    }

    pub const fn reopen(&mut self, open: Open) {
        self.open = open;
    }

    pub const fn clear(&mut self) {
        self.open = Open(0);
    }

    pub const fn is_empty(&self) -> bool {
        self.open.0 == 0
    }

    fn top(&self) -> Option<Scope> {
        let place = self.open.0.checked_sub(1)?;
        self.seen.get(place as usize).copied()
    }

    pub fn last(&self) -> Option<ScopeType> {
        Some(self.top()?.kind)
    }

    pub fn push(&mut self, kind: ScopeType) {
        let scope = Scope {
            outer: self.open.0,
            kind,
        };
        let seen = &mut self.seen;
        self.open.0 = *self.places.entry(scope).or_insert_with(|| {
            seen.push(scope);
            saturate(seen.len())
        });
    }

    pub fn pop(&mut self) {
        if let Some(scope) = self.top() {
            self.open.0 = scope.outer;
        }
    }

    pub fn replace_last(&mut self, kind: ScopeType) {
        if !self.is_empty() {
            self.pop();
            self.push(kind);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_open_scopes_get_the_same_number() {
        let mut scopes = Scopes::default();
        scopes.push(ScopeType::Class);
        scopes.push(ScopeType::Enum);
        let open = scopes.open();
        scopes.pop();
        scopes.push(ScopeType::Other);
        assert_ne!(scopes.open(), open);
        scopes.replace_last(ScopeType::Enum);
        assert_eq!(scopes.open(), open);
        assert_eq!(scopes.last(), Some(ScopeType::Enum));
    }

    #[test]
    fn closing_more_than_was_opened_leaves_nothing_open() {
        let mut scopes = Scopes::default();
        scopes.pop();
        scopes.replace_last(ScopeType::Enum);
        assert!(scopes.is_empty());
        scopes.push(ScopeType::Class);
        scopes.pop();
        scopes.pop();
        assert!(scopes.is_empty());
        assert_eq!(scopes.last(), None);
    }
}
