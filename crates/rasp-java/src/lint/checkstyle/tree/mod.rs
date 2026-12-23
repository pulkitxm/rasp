mod build;
mod kind;

pub use kind::Kind;

use crate::arena::{Arena, Key};
use crate::lint::File;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ref(u32);

impl Key for Ref {
    fn at(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Node {
    pub kind: Kind,
    pub start: u32,
    pub end: u32,
    pub parent: Option<Ref>,
    pub first: Option<Ref>,
    pub last: Option<Ref>,
    pub previous: Option<Ref>,
    pub next: Option<Ref>,
}

#[derive(Debug)]
pub struct Tree {
    nodes: Arena<Node>,
    root: Ref,
}

impl std::ops::Index<Ref> for Tree {
    type Output = Node;

    fn index(&self, at: Ref) -> &Node {
        &self.nodes[at]
    }
}

impl Tree {
    pub fn new(file: &File<'_>) -> Self {
        build::build(file)
    }

    #[must_use]
    pub const fn root(&self) -> Ref {
        self.root
    }

    #[must_use]
    pub fn kind(&self, at: Ref) -> Kind {
        self[at].kind
    }

    pub fn children(&self, at: Ref) -> impl Iterator<Item = Ref> {
        std::iter::successors(self[at].first, |child| self[*child].next)
    }

    #[must_use]
    pub fn child(&self, at: Ref, kind: Kind) -> Option<Ref> {
        self.children(at).find(|child| self.kind(*child) == kind)
    }

    pub fn ancestors(&self, at: Ref) -> impl Iterator<Item = Ref> {
        std::iter::successors(self[at].parent, |above| self[*above].parent)
    }

    pub fn walk(&self) -> impl Iterator<Item = Ref> {
        std::iter::successors(Some(self.root), |at| self.after(*at))
    }

    fn after(&self, at: Ref) -> Option<Ref> {
        self[at].first.or_else(|| {
            std::iter::once(at)
                .chain(self.ancestors(at))
                .find_map(|at| self[at].next)
        })
    }

    pub fn text<'s>(&self, file: &File<'s>, at: Ref) -> &'s str {
        let node = &self[at];
        file.text(node.start, node.end)
    }
}

#[expect(
    clippy::format_push_string,
    reason = "writing into a String would mean discarding a Result"
)]
pub fn print(file: &File<'_>) -> String {
    let tree = Tree::new(file);
    let mut out = String::new();
    let mut lines = Vec::new();
    for at in tree.walk() {
        lines.clear();
        let mut above = Some(at);
        while let Some(child) = above.filter(|child| *child != tree.root) {
            let is_last = tree[child].next.is_none();
            lines.push(match (child == at, is_last) {
                (true, true) => "`--",
                (true, false) => "|--",
                (false, true) => "    ",
                (false, false) => "|   ",
            });
            above = tree[child].parent;
        }
        out.extend(lines.iter().rev().copied());
        let node = &tree[at];
        out.push_str(node.kind.name());
        out.push_str(" -> ");
        if node.start == node.end && node.kind != Kind::TextBlockContent {
            out.push_str(node.kind.name());
        } else {
            let text = file.text(node.start, node.end);
            let text = text.replace("\r\n", "\n").replace('\n', "\\n");
            out.push_str(&text.replace('\t', "\\t"));
        }
        let index = file.line_index(node.start);
        let before = file.text(
            u32::try_from(file.line_start(index)).unwrap_or(0),
            node.start,
        );
        let (line, column) = (index + 1, before.chars().count() + 1);
        out.push_str(&format!(" [{line}:{column}]\n"));
    }
    out
}
