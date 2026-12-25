use std::fmt;
use std::hash::{Hash, Hasher};

use crate::cops::shared::visibility_help::Visibility;
use crate::kind::Kind;
use crate::source::{Range, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocKey {
    Keyword,
    Begin,
    End,
    Else,
    Operator,
    Selector,
    Dot,
    Name,
    Question,
    Colon,
    DoubleColon,
    Assoc,
    HeredocBody,
    HeredocEnd,
    In,
    Assignment,
}

impl LocKey {
    pub const ALL: &'static [(Self, &'static str)] = &[
        (Self::Keyword, "keyword"),
        (Self::Begin, "begin"),
        (Self::End, "end"),
        (Self::Else, "else"),
        (Self::Operator, "operator"),
        (Self::Selector, "selector"),
        (Self::Dot, "dot"),
        (Self::Name, "name"),
        (Self::Question, "question"),
        (Self::Colon, "colon"),
        (Self::DoubleColon, "double_colon"),
        (Self::Assoc, "assoc"),
        (Self::HeredocBody, "heredoc_body"),
        (Self::HeredocEnd, "heredoc_end"),
        (Self::In, "in"),
        (Self::Assignment, "assignment"),
    ];
}

pub(crate) const NO_PARENT: u32 = u32::MAX;

#[derive(Debug)]
pub(crate) struct NodeData {
    pub(crate) kind: Kind,
    pub(crate) parent: u32,
    pub(crate) index: u32,
    pub(crate) children: (u32, u32),
    pub(crate) locs: (u32, u32),
    pub(crate) expr: Option<(u32, u32)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Slot {
    None,
    Node(u32),
    Sym(Box<str>),
    Str(Box<[u8]>),
    Int(Box<str>),
    Float(Box<str>),
}

#[derive(Debug)]
pub struct Tree<'s> {
    pub src: &'s Source,
    pub(crate) nodes: Vec<NodeData>,
    pub(crate) slots: Vec<Slot>,
    pub(crate) locs: Vec<(LocKey, u32, u32)>,
    pub(crate) root: Option<u32>,
    pub(crate) ambiguous: Vec<(u32, u32)>,
    pub(crate) visibility: Visibility,
}

#[derive(Clone, Copy, Debug)]
pub enum Child<'a> {
    None,
    Node(Node<'a>),
    Sym(&'a str),
    Str(&'a [u8]),
    Int(&'a str),
    Float(&'a str),
}

impl<'a> Child<'a> {
    #[must_use]
    pub const fn node(self) -> Option<Node<'a>> {
        match self {
            Self::Node(node) => Some(node),
            _ => None,
        }
    }
    #[must_use]
    pub const fn sym(self) -> Option<&'a str> {
        match self {
            Self::Sym(name) => Some(name),
            _ => None,
        }
    }
    #[must_use]
    pub const fn str(self) -> Option<&'a str> {
        match self {
            Self::Str(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => Some(text),
                Err(_) => None,
            },
            _ => None,
        }
    }
    #[must_use]
    pub const fn bytes(self) -> Option<&'a [u8]> {
        match self {
            Self::Str(bytes) => Some(bytes),
            _ => None,
        }
    }
    #[must_use]
    pub fn int(self) -> Option<i128> {
        match self {
            Self::Int(text) => parse_int(text),
            _ => None,
        }
    }
    #[must_use]
    pub fn float(self) -> Option<f64> {
        match self {
            Self::Float(text) => text.replace('_', "").parse().ok(),
            _ => None,
        }
    }
    #[must_use]
    pub const fn is_none(self) -> bool {
        matches!(self, Self::None)
    }
}

impl PartialEq for Child<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::None, Self::None) => true,
            (Self::Node(a), Self::Node(b)) => a == b,
            (Self::Sym(a), Self::Sym(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => {
                a == b || (parse_int(a).is_some() && parse_int(a) == parse_int(b))
            }
            (Self::Float(_), Self::Float(_)) => self.float() == other.float(),
            _ => false,
        }
    }
}

impl Hash for Child<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::None => {}
            Self::Node(node) => node.hash(state),
            Self::Sym(text) => text.hash(state),
            Self::Str(bytes) => bytes.hash(state),
            Self::Int(text) => match parse_int(text) {
                Some(value) => value.hash(state),
                None => text.hash(state),
            },
            Self::Float(_) => self
                .float()
                .map(|value| (value + 0.0).to_bits())
                .hash(state),
        }
    }
}

fn int_parts(text: &str) -> (bool, u32, String) {
    let text = text.replace('_', "");
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(&text)),
    };
    let lower = digits.to_ascii_lowercase();
    let (radix, body) = if let Some(rest) = lower.strip_prefix("0x") {
        (16, rest)
    } else if let Some(rest) = lower.strip_prefix("0b") {
        (2, rest)
    } else if let Some(rest) = lower.strip_prefix("0o") {
        (8, rest)
    } else if let Some(rest) = lower.strip_prefix("0d") {
        (10, rest)
    } else if lower.len() > 1 && lower.starts_with('0') {
        (8, &lower[1..])
    } else {
        (10, lower.as_str())
    };
    (negative, radix, body.to_owned())
}

#[must_use]
pub fn parse_int(text: &str) -> Option<i128> {
    let (negative, radix, body) = int_parts(text);
    let value = i128::from_str_radix(&body, radix).ok()?;
    Some(if negative { -value } else { value })
}

#[must_use]
pub fn int_text(text: &str) -> String {
    if let Some(value) = parse_int(text) {
        return value.to_string();
    }
    let (negative, radix, body) = int_parts(text);
    let mut digits: Vec<u32> = vec![0];
    for digit in body.chars().filter_map(|c| c.to_digit(radix)) {
        let mut carry = digit;
        for place in &mut digits {
            let value = *place * radix + carry;
            *place = value % 10;
            carry = value / 10;
        }
        while carry > 0 {
            digits.push(carry % 10);
            carry /= 10;
        }
    }
    let sign = if negative { "-" } else { "" };
    let digits: String = digits
        .iter()
        .rev()
        .filter_map(|&digit| char::from_digit(digit, 10))
        .collect();
    format!("{sign}{digits}")
}

impl<'s> Tree<'s> {
    #[must_use]
    pub fn root(&self) -> Option<Node<'_>> {
        self.root.map(|id| Node { tree: self, id })
    }

    #[must_use]
    pub const fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub const fn source(&self) -> &'s Source {
        self.src
    }
}

#[derive(Clone, Copy)]
pub struct Node<'a> {
    tree: &'a Tree<'a>,
    id: u32,
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({} {:?})", self.kind().name(), self.source())
    }
}

impl PartialEq for Node<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.same(*other)
            || (self.kind() == other.kind()
                && self.child_count() == other.child_count()
                && self
                    .children()
                    .zip(other.children())
                    .all(|(left, right)| left == right))
    }
}

impl Eq for Node<'_> {}

impl Hash for Node<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind().hash(state);
        for child in self.children() {
            child.hash(state);
        }
    }
}

impl<'a> Node<'a> {
    fn data(self) -> &'a NodeData {
        &self.tree.nodes[self.id as usize]
    }

    #[must_use]
    pub const fn id(self) -> u32 {
        self.id
    }

    pub(crate) fn visibility(self) -> &'a Visibility {
        &self.tree.visibility
    }

    #[must_use]
    pub const fn src(self) -> &'a Source {
        self.tree.src
    }

    #[must_use]
    pub fn same(self, other: Node<'_>) -> bool {
        self.id == other.id
    }

    #[must_use]
    pub fn kind(self) -> Kind {
        self.data().kind
    }

    #[must_use]
    pub fn is(self, kind: Kind) -> bool {
        self.data().kind == kind
    }

    #[must_use]
    pub fn is_any(self, kinds: &[Kind]) -> bool {
        kinds.contains(&self.data().kind)
    }

    #[must_use]
    pub fn child_count(self) -> usize {
        self.data().children.1 as usize
    }

    #[must_use]
    pub fn child(self, index: usize) -> Child<'a> {
        let (start, count) = self.data().children;
        if index >= count as usize {
            return Child::None;
        }
        self.slot(start as usize + index)
    }

    fn slot(self, at: usize) -> Child<'a> {
        match &self.tree.slots[at] {
            Slot::None => Child::None,
            Slot::Node(id) => Child::Node(Node {
                tree: self.tree,
                id: *id,
            }),
            Slot::Sym(text) => Child::Sym(text),
            Slot::Str(bytes) => Child::Str(bytes),
            Slot::Int(text) => Child::Int(text),
            Slot::Float(text) => Child::Float(text),
        }
    }

    pub fn children(self) -> impl DoubleEndedIterator<Item = Child<'a>> + ExactSizeIterator {
        let (start, count) = self.data().children;
        (start as usize..(start + count) as usize).map(move |at| self.slot(at))
    }

    #[must_use]
    pub fn node(self, index: usize) -> Option<Node<'a>> {
        self.child(index).node()
    }

    #[must_use]
    pub fn sym(self, index: usize) -> Option<&'a str> {
        self.child(index).sym()
    }

    #[must_use]
    pub fn last_child(self) -> Child<'a> {
        self.child(self.child_count().wrapping_sub(1))
    }

    pub fn child_nodes(self) -> impl DoubleEndedIterator<Item = Node<'a>> {
        self.children().filter_map(Child::node)
    }

    #[must_use]
    pub fn parent(self) -> Option<Node<'a>> {
        let parent = self.data().parent;
        (parent != NO_PARENT).then_some(Node {
            tree: self.tree,
            id: parent,
        })
    }

    #[must_use]
    pub fn is_root(self) -> bool {
        self.data().parent == NO_PARENT
    }

    #[must_use]
    pub fn sibling_index(self) -> Option<usize> {
        self.parent().map(|_| self.data().index as usize)
    }

    #[must_use]
    pub fn left_sibling(self) -> Child<'a> {
        match (self.parent(), self.sibling_index()) {
            (Some(parent), Some(index)) if index > 0 => parent.child(index - 1),
            _ => Child::None,
        }
    }

    #[must_use]
    pub fn right_sibling(self) -> Child<'a> {
        match (self.parent(), self.sibling_index()) {
            (Some(parent), Some(index)) => parent.child(index + 1),
            _ => Child::None,
        }
    }

    pub fn left_siblings(self) -> impl DoubleEndedIterator<Item = Child<'a>> + ExactSizeIterator {
        self.siblings(0, self.sibling_index().unwrap_or(0))
    }

    pub fn right_siblings(self) -> impl DoubleEndedIterator<Item = Child<'a>> + ExactSizeIterator {
        let count = self.parent().map_or(0, Node::child_count);
        self.siblings(self.sibling_index().map_or(0, |index| index + 1), count)
    }

    fn siblings(
        self,
        from: usize,
        to: usize,
    ) -> impl DoubleEndedIterator<Item = Child<'a>> + ExactSizeIterator {
        let parent = self.parent().unwrap_or(self);
        let start = parent.data().children.0 as usize;
        (start + from..start + to).map(move |at| parent.slot(at))
    }

    pub fn ancestors(self) -> impl Iterator<Item = Node<'a>> {
        std::iter::successors(self.parent(), |node| node.parent())
    }

    #[must_use]
    pub fn descendants(self) -> Descendants<'a> {
        let mut stack: Vec<Node<'a>> = self.child_nodes().collect();
        stack.reverse();
        Descendants { stack }
    }

    #[must_use]
    pub fn each_node(self) -> Descendants<'a> {
        Descendants { stack: vec![self] }
    }

    #[must_use]
    pub fn expr(self) -> Option<Range<'a>> {
        self.data()
            .expr
            .map(|(begin, end)| self.tree.src.range(begin as usize, end as usize))
    }

    #[must_use]
    pub fn range(self) -> Range<'a> {
        self.expr().unwrap_or_else(|| self.tree.src.range(0, 0))
    }

    #[must_use]
    pub fn source(self) -> &'a str {
        self.expr().map_or("", Range::source)
    }

    #[must_use]
    pub fn loc(self, key: LocKey) -> Option<Range<'a>> {
        let (start, count) = self.data().locs;
        self.tree.locs[start as usize..(start + count) as usize]
            .iter()
            .find(|entry| entry.0 == key)
            .map(|&(_, begin, end)| self.tree.src.range(begin as usize, end as usize))
    }

    #[must_use]
    pub fn loc_is(self, key: LocKey, text: &str) -> bool {
        self.loc(key).is_some_and(|range| range.is(text))
    }

    #[must_use]
    pub fn loc_keyword(self) -> Option<Range<'a>> {
        self.loc(LocKey::Keyword)
    }
    #[must_use]
    pub fn loc_begin(self) -> Option<Range<'a>> {
        self.loc(LocKey::Begin)
    }
    #[must_use]
    pub fn loc_end(self) -> Option<Range<'a>> {
        self.loc(LocKey::End)
    }
    #[must_use]
    pub fn loc_else(self) -> Option<Range<'a>> {
        self.loc(LocKey::Else)
    }
    #[must_use]
    pub fn loc_operator(self) -> Option<Range<'a>> {
        self.loc(LocKey::Operator)
    }
    #[must_use]
    pub fn loc_selector(self) -> Option<Range<'a>> {
        self.loc(LocKey::Selector)
    }
    #[must_use]
    pub fn loc_dot(self) -> Option<Range<'a>> {
        self.loc(LocKey::Dot)
    }
    #[must_use]
    pub fn loc_name(self) -> Option<Range<'a>> {
        self.loc(LocKey::Name)
    }

    #[must_use]
    pub fn first_line(self) -> usize {
        self.range().line()
    }
    #[must_use]
    pub fn last_line(self) -> usize {
        self.range().last_line()
    }
    #[must_use]
    pub fn column(self) -> usize {
        self.range().column()
    }
    #[must_use]
    pub fn begin_pos(self) -> usize {
        self.range().begin_pos()
    }
    #[must_use]
    pub fn end_pos(self) -> usize {
        self.range().end_pos()
    }
}

#[derive(Debug)]
pub struct Descendants<'a> {
    stack: Vec<Node<'a>>,
}

impl<'a> Iterator for Descendants<'a> {
    type Item = Node<'a>;
    fn next(&mut self) -> Option<Node<'a>> {
        let node = self.stack.pop()?;
        let from = self.stack.len();
        self.stack.extend(node.child_nodes());
        self.stack[from..].reverse();
        Some(node)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

    use super::Node;
    use crate::parse::parse;
    use crate::source::Source;

    fn with_items(text: &str, visit: impl FnOnce(Vec<Node<'_>>)) {
        let src = Source::new("a.rb", text.to_owned());
        let parsed = parse(&src, 34);
        assert!(parsed.is_valid(), "{:?}", parsed.errors);
        visit(parsed.tree.root().unwrap().child_nodes().collect());
    }

    fn hash(node: Node<'_>) -> u64 {
        BuildHasherDefault::<DefaultHasher>::default().hash_one(node)
    }

    #[test]
    fn different_numbers_have_different_hashes() {
        let items: String = (0..1000).map(|i| format!("{i}, {i}.5, -{i}r, ")).collect();
        with_items(&format!("[{items}]"), |nodes| {
            let hashes: HashSet<_> = nodes.iter().map(|&node| hash(node)).collect();
            assert_eq!(hashes.len(), nodes.len());
        });
    }

    #[test]
    fn equal_nodes_have_equal_hashes() {
        let huge = "9".repeat(60);
        let text = format!(
            "[1, 0x1, 0b1, 01, 0_1, 1.0, 1.00, 1e0, 0.0, -0.0, 0, -0, 1e999, 2e999, {huge}, \
             {huge}, nil, :a, 'a', \"a\", [1], [0x1], [1.0], [1.00]]"
        );
        with_items(&text, |nodes| {
            let mut equal = 0;
            for &left in &nodes {
                for &right in &nodes {
                    if left == right {
                        equal += 1;
                        assert_eq!(hash(left), hash(right), "{left:?} {right:?}");
                    }
                }
            }
            assert!(equal > nodes.len() + 30, "{equal}");
        });
    }
}
