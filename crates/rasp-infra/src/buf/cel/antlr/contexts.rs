/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::limit;

const MAX_WORK: usize = 5_000_000;
const MAX_CONTEXTS: usize = 2_000_000;

pub(super) const EMPTY: u32 = 0;
pub(super) const NONE: u32 = u32::MAX;
pub(super) const EMPTY_STATE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Link {
    pub(super) parent: u32,
    pub(super) state: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Context {
    Empty,
    Single(Link),
    Array(Box<[Link]>),
}

#[derive(Debug)]
pub(super) struct Contexts {
    all: Vec<Context>,
    known: HashMap<Context, u32>,
    merged: HashMap<(u32, u32, bool), u32>,
    work: usize,
}

impl Default for Contexts {
    fn default() -> Self {
        Self {
            all: vec![Context::Empty],
            known: HashMap::from([(Context::Empty, EMPTY)]),
            merged: HashMap::new(),
            work: 0,
        }
    }
}

impl Contexts {
    fn intern(&mut self, context: Context) -> u32 {
        if let Some(found) = self.known.get(&context) {
            return *found;
        }
        let id = u32::try_from(self.all.len()).unwrap_or(NONE);
        self.all.push(context.clone());
        self.known.insert(context, id);
        id
    }

    fn get(&self, id: u32) -> &Context {
        let index = usize::try_from(id).unwrap_or(usize::MAX);
        self.all.get(index).unwrap_or(&Context::Empty)
    }

    pub(super) fn begin(&mut self) {
        self.work = 0;
    }

    pub(super) fn spend(&mut self) -> bool {
        self.work += 1;
        self.is_spent() || limit::step()
    }

    pub(super) fn is_spent(&self) -> bool {
        self.work > MAX_WORK || self.all.len() > MAX_CONTEXTS
    }

    pub(super) fn len(&self) -> usize {
        self.all.len()
    }

    pub(super) fn single(&mut self, parent: u32, state: u32) -> u32 {
        if state == EMPTY_STATE && parent == NONE {
            return EMPTY;
        }
        self.intern(Context::Single(Link { parent, state }))
    }

    pub(super) fn is_empty(&self, id: u32) -> bool {
        match self.get(id) {
            Context::Empty => true,
            Context::Single(_) => false,
            Context::Array(links) => links.first().is_some_and(|link| link.state == EMPTY_STATE),
        }
    }

    pub(super) fn has_empty_path(&self, id: u32) -> bool {
        match self.get(id) {
            Context::Empty => true,
            Context::Single(link) => link.state == EMPTY_STATE,
            Context::Array(links) => links.last().is_some_and(|link| link.state == EMPTY_STATE),
        }
    }

    pub(super) fn links(&self, id: u32) -> Vec<Link> {
        match self.get(id) {
            Context::Empty => vec![Link {
                parent: NONE,
                state: EMPTY_STATE,
            }],
            Context::Single(link) => vec![*link],
            Context::Array(links) => links.to_vec(),
        }
    }

    pub(super) fn merge(&mut self, left: u32, right: u32, wildcard: bool) -> u32 {
        if left == right {
            return left;
        }
        if let Some(found) = self.merged.get(&(left, right, wildcard)) {
            return *found;
        }
        if self.spend() {
            return left;
        }
        let merged = self.merge_new(left, right, wildcard);
        self.merged.insert((left, right, wildcard), merged);
        merged
    }

    fn merge_new(&mut self, left: u32, right: u32, wildcard: bool) -> u32 {
        if let (Context::Single(first), Context::Single(second)) =
            (self.get(left).clone(), self.get(right).clone())
        {
            return self.merge_singles((left, first), (right, second), wildcard);
        }
        if wildcard {
            if self.is_empty(left) {
                return left;
            }
            if self.is_empty(right) {
                return right;
            }
        }
        self.merge_arrays(left, right, wildcard)
    }

    fn merge_singles(&mut self, left: (u32, Link), right: (u32, Link), wildcard: bool) -> u32 {
        let (first, second) = (left.1, right.1);
        if first.state == second.state {
            let parent = self.merge(first.parent, second.parent, wildcard);
            if parent == first.parent {
                return left.0;
            }
            if parent == second.parent {
                return right.0;
            }
            return self.single(parent, first.state);
        }
        let links = if first.state > second.state {
            [second, first]
        } else {
            [first, second]
        };
        self.intern(Context::Array(Box::new(links)))
    }

    fn array(&self, id: u32) -> Vec<Link> {
        match self.get(id) {
            Context::Empty => Vec::new(),
            Context::Single(link) => vec![*link],
            Context::Array(links) => links.to_vec(),
        }
    }

    fn merge_arrays(&mut self, left: u32, right: u32, wildcard: bool) -> u32 {
        let (first, second) = (self.array(left), self.array(right));
        let whole = first.len() + second.len();
        let mut merged = Vec::with_capacity(whole);
        let (mut one, mut two) = (first.iter().peekable(), second.iter().peekable());
        while let (Some(a), Some(b)) = (one.peek().copied(), two.peek().copied()) {
            match a.state.cmp(&b.state) {
                Ordering::Less => {
                    merged.push(*a);
                    one.next();
                }
                Ordering::Greater => {
                    merged.push(*b);
                    two.next();
                }
                Ordering::Equal => {
                    let parent = if a.parent == b.parent {
                        a.parent
                    } else {
                        self.merge(a.parent, b.parent, wildcard)
                    };
                    merged.push(Link {
                        parent,
                        state: a.state,
                    });
                    one.next();
                    two.next();
                }
            }
        }
        merged.extend(one);
        merged.extend(two);
        match merged.as_slice() {
            [link] if whole > 1 => self.single(link.parent, link.state),
            _ => self.intern(Context::Array(merged.into_boxed_slice())),
        }
    }
}
