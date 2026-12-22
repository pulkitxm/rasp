use std::collections::HashSet;

use crate::ast::{LocKey, NodeData, Slot};
use crate::kind::Kind;

type Scope = HashSet<String>;

struct Walk<'t> {
    nodes: &'t mut [NodeData],
    slots: &'t mut [Slot],
    locs: &'t mut [(LocKey, u32, u32)],
}

pub(crate) fn declare(
    nodes: &mut [NodeData],
    slots: &mut [Slot],
    locs: &mut [(LocKey, u32, u32)],
    root: u32,
) {
    if nodes.iter().any(|node| node.kind == Kind::MatchWithLvasgn) {
        Walk { nodes, slots, locs }.visit(root, &mut Scope::new());
    }
}

impl Walk<'_> {
    fn children(&self, id: u32) -> Vec<u32> {
        let (start, count) = self.nodes[id as usize].children;
        self.slots[start as usize..(start + count) as usize]
            .iter()
            .filter_map(|slot| match slot {
                Slot::Node(id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    fn visit(&mut self, id: u32, scope: &mut Scope) {
        match self.nodes[id as usize].kind {
            Kind::Def | Kind::Defs | Kind::Class | Kind::Module | Kind::Sclass => {
                let mut inner = Scope::new();
                for child in self.children(id) {
                    self.visit(child, &mut inner);
                }
            }
            Kind::Block | Kind::Numblock => {
                let mut inner = scope.clone();
                for child in self.children(id) {
                    self.visit(child, &mut inner);
                }
            }
            Kind::MatchWithLvasgn => {
                for child in self.children(id) {
                    self.visit(child, scope);
                }
                scope.extend(self.names(id));
            }
            Kind::If => {
                let mut children = self.children(id);
                children.sort_by_key(|&child| self.nodes[child as usize].expr);
                for child in children {
                    self.visit(child, scope);
                }
            }
            Kind::Send => {
                self.replace(id, scope);
                for child in self.children(id) {
                    self.visit(child, scope);
                }
            }
            _ => {
                for child in self.children(id) {
                    self.visit(child, scope);
                }
            }
        }
    }

    fn replace(&mut self, id: u32, scope: &Scope) {
        let data = &self.nodes[id as usize];
        let (start, count) = data.children;
        if count != 2 {
            return;
        }
        let (Slot::None, Slot::Sym(name)) =
            (&self.slots[start as usize], &self.slots[start as usize + 1])
        else {
            return;
        };
        let (loc, locs) = data.locs;
        if !scope.contains(name.as_ref()) || locs != 1 {
            return;
        }
        self.locs[loc as usize].0 = LocKey::Name;
        let data = &mut self.nodes[id as usize];
        data.kind = Kind::Lvar;
        data.children = (start + 1, 1);
    }

    fn names(&self, id: u32) -> Vec<String> {
        let mut pattern = Vec::new();
        if let Some(&regexp) = self.children(id).first() {
            for part in self.children(regexp) {
                let start = self.nodes[part as usize].children.0 as usize;
                if self.nodes[part as usize].kind == Kind::Str
                    && let Slot::Str(value) = &self.slots[start]
                {
                    pattern.extend_from_slice(value);
                }
            }
        }
        named_groups(&String::from_utf8_lossy(&pattern))
    }
}

pub(crate) fn named_groups(pattern: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = pattern;
    while let Some(at) = rest.find("(?<") {
        let escaped = rest[..at].bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1;
        rest = &rest[at + 3..];
        if escaped {
            continue;
        }
        if let Some(end) = rest.find('>') {
            let name = &rest[..end];
            let mut chars = name.chars();
            if chars.next().is_some_and(|c| {
                c == '_' || c.is_lowercase() || (!c.is_ascii() && c.is_alphabetic())
            }) && chars.all(|c| c == '_' || c.is_alphanumeric())
            {
                names.push(name.to_owned());
            }
        }
    }
    names
}
