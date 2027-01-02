use std::rc::Rc;

use crate::tree::Id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Bodies {
    One(Id),
    Many(Rc<[Id]>),
}

impl Bodies {
    pub(crate) fn ids(&self) -> &[Id] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(ids) => ids,
        }
    }

    fn with(&self, other: &Self) -> Self {
        let mut ids: Vec<Id> = self.ids().iter().chain(other.ids()).copied().collect();
        ids.sort_unstable();
        ids.dedup();
        match ids.as_slice() {
            [id] => Self::One(*id),
            _ => Self::Many(ids.into()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Table {
    sorted: Vec<(u32, Bodies)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Defined(Rc<Table>);

impl Defined {
    fn place(&self, name: u32) -> Result<usize, usize> {
        self.0.sorted.binary_search_by_key(&name, |(name, _)| *name)
    }

    pub(crate) fn get(&self, name: u32) -> Option<&Bodies> {
        self.0
            .sorted
            .get(self.place(name).ok()?)
            .map(|(_, bodies)| bodies)
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = Id> {
        self.0
            .sorted
            .iter()
            .flat_map(|(_, bodies)| bodies.ids())
            .copied()
    }

    pub(crate) fn define(&mut self, name: u32, body: Id) {
        let bodies = Bodies::One(body);
        match self.place(name) {
            Ok(at) => {
                if let Some((_, known)) = Rc::make_mut(&mut self.0).sorted.get_mut(at) {
                    *known = bodies;
                }
            }
            Err(at) => Rc::make_mut(&mut self.0).sorted.insert(at, (name, bodies)),
        }
    }

    pub(crate) fn forget(&mut self, name: u32) {
        if let Ok(at) = self.place(name) {
            drop(Rc::make_mut(&mut self.0).sorted.remove(at));
        }
    }

    pub(crate) fn join(&mut self, other: &Self) {
        if Rc::ptr_eq(&self.0, &other.0) || self.0 == other.0 {
            return;
        }
        let mut sorted = Vec::with_capacity(self.0.sorted.len().max(other.0.sorted.len()));
        let mut ours = self.0.sorted.iter().peekable();
        let mut theirs = other.0.sorted.iter().peekable();
        loop {
            let order = match (ours.peek(), theirs.peek()) {
                (Some((one, _)), Some((two, _))) => one.cmp(two),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => break,
            };
            let one = if order.is_le() { ours.next() } else { None };
            let two = if order.is_ge() { theirs.next() } else { None };
            sorted.extend(match (one, two) {
                (Some((name, one)), Some((_, two))) if one != two => Some((*name, one.with(two))),
                (one, two) => one.or(two).cloned(),
            });
        }
        self.0 = Rc::new(Table { sorted });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(functions: &[(u32, &[u32])]) -> Defined {
        let mut defined = Defined::default();
        for (name, bodies) in functions {
            for body in *bodies {
                let mut one = defined.clone();
                one.define(*name, Id::at(*body));
                if defined.get(*name).is_some() {
                    defined.join(&one);
                } else {
                    defined = one;
                }
            }
        }
        defined
    }

    #[test]
    fn states_are_joined_name_by_name() {
        let mut one = of(&[(1, &[10]), (3, &[30]), (5, &[50, 51])]);
        one.join(&of(&[(2, &[20]), (3, &[31]), (5, &[50])]));
        assert_eq!(
            one,
            of(&[(5, &[51, 50]), (1, &[10]), (3, &[31, 30]), (2, &[20])])
        );
        assert_eq!(one.ids().count(), 6);
        one.forget(3);
        one.forget(4);
        assert!(one.get(3).is_none());
        one.define(5, Id::at(7));
        assert_eq!(one.get(5).map(Bodies::ids), Some([Id::at(7)].as_slice()));
    }
}
