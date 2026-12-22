use super::ast::Node;

#[derive(Clone, Copy)]
pub struct Path<'p> {
    pub node: &'p Node,
    pub index: usize,
    pub parent: Option<&'p Path<'p>>,
}

impl<'p> Path<'p> {
    pub const fn root(node: &'p Node) -> Self {
        Self { node, index: 0, parent: None }
    }

    pub fn child(&'p self, index: usize) -> Self {
        Self { node: &self.node.children[index], index, parent: Some(self) }
    }

    pub fn children(&'p self) -> impl Iterator<Item = Path<'p>> {
        (0..self.node.children.len()).map(|index| self.child(index))
    }

    fn siblings(&self) -> &'p [Node] {
        self.parent.map_or(&[], |parent| &parent.node.children)
    }

    pub fn sibling(&self, by: isize) -> Option<&'p Node> {
        self.siblings().get(self.index.checked_add_signed(by)?)
    }

    pub fn previous(&self) -> Option<&'p Node> {
        self.sibling(-1)
    }

    pub fn next(&self) -> Option<&'p Node> {
        self.sibling(1)
    }

    pub fn is_last(&self) -> bool {
        self.index + 1 == self.siblings().len()
    }

    pub fn ancestors(&self) -> impl Iterator<Item = &'p Path<'p>> {
        std::iter::successors(self.parent, |path| path.parent)
    }

    pub fn same_list_index(&self) -> usize {
        let ordered = |node: &Node| match node.kind {
            super::ast::Kind::List { ordered, .. } => Some(ordered),
            _ => None,
        };
        let own = ordered(self.node);
        self.siblings()[..self.index]
            .iter()
            .rev()
            .take_while(|sibling| ordered(sibling) == own)
            .count()
    }
}
