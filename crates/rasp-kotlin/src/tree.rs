use std::borrow::Cow;
use std::cell::Cell;
use std::num::NonZeroU32;

use crate::kind::{ANNOTATION_ENTRY, COMMENTS, ERROR_ELEMENT, FILE, Kind};
use crate::lines::Lines;
use crate::offsets::Offsets;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Node(NonZeroU32);

impl Node {
    const fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

#[derive(Clone, Copy, Debug)]
struct Data {
    kind: Kind,
    leaf: bool,
    parent: Option<Node>,
    prev: Option<Node>,
    next: Option<Node>,
    first: Option<Node>,
    last: Option<Node>,
    start: u32,
    end: u32,
    size: Size,
}

#[derive(Debug, Default, Clone, Copy)]
struct Size {
    len16: u32,
    breaks: u32,
}

impl Size {
    fn changed(self, added: Self, removed: Self) -> Option<Self> {
        Some(Self {
            len16: self
                .len16
                .checked_add(added.len16)?
                .checked_sub(removed.len16)?,
            breaks: self
                .breaks
                .checked_add(added.breaks)?
                .checked_sub(removed.breaks)?,
        })
    }

    fn of(text: &str) -> Self {
        Self {
            len16: to_u32(utf16_len(text)),
            breaks: to_u32(text.bytes().filter(|byte| *byte == b'\n').count()),
        }
    }
}

static DETACHED: Data = Data {
    kind: ERROR_ELEMENT,
    leaf: false,
    parent: None,
    prev: None,
    next: None,
    first: None,
    last: None,
    start: 0,
    end: 0,
    size: Size {
        len16: 0,
        breaks: 0,
    },
};

#[derive(Debug)]
pub struct Tree {
    buffer: String,
    nodes: Vec<Data>,
    root: Node,
    version: u64,
    offsets: Offsets,
    pub(crate) lines: Lines,
    long_lines: Cell<(usize, bool)>,
    watched: Option<Vec<String>>,
    touched: Vec<Node>,
    errors: Vec<(Node, &'static str)>,
    crashed: Cell<bool>,
}

#[must_use]
pub fn utf16_len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(char::len_utf16).sum()
    }
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl Tree {
    #[must_use]
    pub fn new(source: &str) -> Self {
        let mut tree = Self {
            buffer: source.to_owned(),
            nodes: Vec::with_capacity(source.len().div_ceil(3)),
            root: Node(NonZeroU32::MIN),
            version: 0,
            offsets: Offsets::default(),
            lines: Lines::default(),
            long_lines: Cell::new((0, false)),
            watched: None,
            touched: Vec::new(),
            errors: Vec::new(),
            crashed: Cell::new(false),
        };
        tree.root = tree.new_composite(FILE);
        tree
    }

    fn data(&self, node: Node) -> &Data {
        self.nodes.get(node.index()).unwrap_or_else(|| {
            self.crash();
            &DETACHED
        })
    }

    #[inline]
    fn read<T>(&self, node: Node, read: impl FnOnce(&Data) -> T) -> T {
        match self.nodes.get(node.index()) {
            Some(data) => read(data),
            None => {
                self.crash();
                read(&DETACHED)
            }
        }
    }

    fn change(&mut self, node: Node, change: impl FnOnce(&mut Data)) {
        match self.nodes.get_mut(node.index()) {
            Some(data) => change(data),
            None => self.crash(),
        }
    }

    fn buffer_text(&self, start: usize, end: usize) -> &str {
        self.buffer.get(start..end).unwrap_or_else(|| {
            self.crash();
            ""
        })
    }

    fn add(&mut self, data: Data) -> Node {
        self.nodes.push(data);
        let number = u32::try_from(self.nodes.len()).ok();
        number.and_then(NonZeroU32::new).map_or_else(
            || {
                self.crash();
                self.root
            },
            Node,
        )
    }

    fn push(&mut self, kind: Kind, leaf: bool, start: usize, end: usize) -> Node {
        let size = Size::of(self.buffer_text(start, end));
        if u32::try_from(end).is_err() {
            self.crash();
        }
        self.add(Data {
            kind,
            leaf,
            start: to_u32(start),
            end: to_u32(end),
            size,
            ..DETACHED
        })
    }

    #[must_use]
    pub const fn root(&self) -> Node {
        self.root
    }

    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    #[must_use]
    pub const fn buffer_len(&self) -> usize {
        self.buffer.len()
    }

    #[must_use]
    pub fn buffer_contains(&self, needle: &str, from: usize) -> bool {
        self.buffer
            .as_bytes()
            .get(from..)
            .is_some_and(|text| match needle.len() {
                0 => true,
                length => text
                    .windows(length)
                    .any(|window| window == needle.as_bytes()),
            })
    }

    pub(crate) fn allows_long_lines(&self) -> bool {
        const SUPPRESSION: &str = "ktlint:standard:max-line-length";
        let (checked, found) = self.long_lines.get();
        if found || checked == self.buffer.len() {
            return found;
        }
        let found = self.buffer_contains(SUPPRESSION, checked.saturating_sub(SUPPRESSION.len()));
        self.long_lines.set((self.buffer.len(), found));
        found
    }

    #[must_use]
    pub const fn memory(&self) -> usize {
        self.buffer.capacity() + self.nodes.capacity() * size_of::<Data>() + self.offsets.memory()
    }

    pub fn new_composite(&mut self, kind: Kind) -> Node {
        self.push(kind, false, 0, 0)
    }

    pub fn new_leaf(&mut self, kind: Kind, text: &str) -> Node {
        let start = self.buffer.len();
        self.buffer.push_str(text);
        let end = self.buffer.len();
        self.push(kind, true, start, end)
    }

    pub fn new_source_leaf(&mut self, kind: Kind, start: usize, end: usize) -> Node {
        self.push(kind, true, start, end)
    }

    #[must_use]
    pub fn depth(&self) -> usize {
        let mut deepest = 0;
        let mut depth = 0;
        let mut node = self.root;
        loop {
            if let Some(first) = self.first(node) {
                depth += 1;
                deepest = deepest.max(depth);
                node = first;
                continue;
            }
            loop {
                if let Some(next) = self.next(node) {
                    node = next;
                    break;
                }
                let Some(parent) = self.parent(node) else {
                    return deepest;
                };
                depth -= 1;
                node = parent;
            }
        }
    }

    pub fn new_error(&mut self, kind: Kind, message: &'static str) -> Node {
        let node = self.new_composite(kind);
        self.errors.push((node, message));
        node
    }

    #[must_use]
    pub fn error_message(&self, node: Node) -> Option<&'static str> {
        self.errors
            .iter()
            .find(|(error, _)| *error == node)
            .map(|(_, message)| *message)
    }

    #[must_use]
    pub const fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    #[must_use]
    pub fn kind(&self, node: Node) -> Kind {
        self.read(node, |data| data.kind)
    }

    pub(crate) fn crash(&self) {
        self.crashed.set(true);
    }

    pub(crate) const fn has_crashed(&self) -> bool {
        self.crashed.get()
    }

    #[must_use]
    pub fn is_leaf_element(&self, node: Node) -> bool {
        self.read(node, |data| data.leaf)
    }

    #[must_use]
    pub fn parent(&self, node: Node) -> Option<Node> {
        self.read(node, |data| data.parent)
    }

    #[must_use]
    pub fn prev(&self, node: Node) -> Option<Node> {
        self.read(node, |data| data.prev)
    }

    #[must_use]
    pub fn next(&self, node: Node) -> Option<Node> {
        self.read(node, |data| data.next)
    }

    #[must_use]
    pub fn first(&self, node: Node) -> Option<Node> {
        self.read(node, |data| data.first)
    }

    #[must_use]
    pub fn last(&self, node: Node) -> Option<Node> {
        self.read(node, |data| data.last)
    }

    #[must_use]
    pub fn len(&self, node: Node) -> usize {
        self.read(node, |data| data.size.len16 as usize)
    }

    #[must_use]
    pub fn is_empty(&self, node: Node) -> bool {
        self.read(node, |data| data.size.len16 == 0)
    }

    #[must_use]
    pub fn leaf_text(&self, node: Node) -> &str {
        let data = self.data(node);
        self.buffer_text(data.start as usize, data.end as usize)
    }

    pub fn first_leaf_element(&self, node: Node) -> Option<Node> {
        if self.data(node).leaf {
            return Some(node);
        }
        self.children(node)
            .find_map(|child| self.first_leaf_element(child))
    }

    pub fn last_leaf_element(&self, node: Node) -> Option<Node> {
        if self.data(node).leaf {
            return Some(node);
        }
        let mut child = self.last(node);
        while let Some(current) = child {
            if let Some(leaf) = self.last_leaf_element(current) {
                return Some(leaf);
            }
            child = self.prev(current);
        }
        None
    }

    fn contiguous(&self, node: Node, end: &mut Option<(u32, u32)>) -> bool {
        let data = self.data(node);
        if data.leaf {
            if data.start == data.end {
                return true;
            }
            match end {
                None => *end = Some((data.start, data.end)),
                Some((_, last)) if *last == data.start => *last = data.end,
                Some(_) => return false,
            }
            return true;
        }
        self.children(node).all(|child| self.contiguous(child, end))
    }

    #[must_use]
    pub fn text(&self, node: Node) -> Cow<'_, str> {
        if self.data(node).leaf {
            return Cow::Borrowed(self.leaf_text(node));
        }
        let mut range = None;
        if self.contiguous(node, &mut range) {
            return range.map_or(Cow::Borrowed(""), |(start, end)| {
                Cow::Borrowed(self.buffer_text(start as usize, end as usize))
            });
        }
        let mut text = String::with_capacity(self.len(node));
        self.write_text(node, &mut text);
        Cow::Owned(text)
    }

    pub fn write_text(&self, node: Node, out: &mut String) {
        if self.data(node).leaf {
            out.push_str(self.leaf_text(node));
        }
        for child in self.children(node) {
            self.write_text(child, out);
        }
    }

    #[must_use]
    pub fn has_line_break(&self, node: Node) -> bool {
        self.read(node, |data| data.size.breaks > 0)
    }

    #[must_use]
    pub const fn children(&self, node: Node) -> Children<'_> {
        Children {
            tree: self,
            parent: node,
            next: None,
            started: false,
        }
    }

    #[must_use]
    pub const fn descendants(&self, node: Node) -> Descendants<'_> {
        Descendants {
            tree: self,
            top: node,
            current: Some(node),
        }
    }

    fn index_offsets(&mut self) {
        let mut keys = vec![0; self.nodes.len()];
        let mut starts = Vec::with_capacity(self.nodes.len());
        let mut offset = 0;
        let mut node = Some(self.root);
        while let Some(current) = node {
            starts.push(offset);
            match keys.get_mut(current.index()) {
                Some(key) => *key = to_u32(starts.len()),
                None => self.crash(),
            }
            let data = self.data(current);
            if data.leaf {
                offset += data.size.len16;
            }
            node = data.first.or_else(|| self.after_subtree(current));
        }
        self.offsets = Offsets::new(keys, starts);
    }

    pub fn refresh_offsets(&mut self) {
        if self.offsets.is_stale() {
            self.index_offsets();
        }
    }

    fn after_subtree(&self, node: Node) -> Option<Node> {
        let mut current = node;
        loop {
            let data = self.data(current);
            if data.next.is_some() {
                return data.next;
            }
            current = data.parent?;
        }
    }

    fn shift_after(&mut self, node: Node, added: u32, removed: u32) {
        if self.offsets.is_empty() || added == removed {
            return;
        }
        let mut current = node;
        while let Some(next) = self.after_subtree(current) {
            if let Some(key) = self.offsets.key(next.index()) {
                self.offsets.shift(key, added.wrapping_sub(removed));
                return;
            }
            current = next;
        }
    }

    fn forget_offsets(&mut self, node: Node) {
        if self.offsets.key(node.index()).is_none() {
            return;
        }
        let mut current = node;
        loop {
            self.offsets.forget(current.index());
            let mut next = self.data(current).first;
            while next.is_none() && current != node {
                let data = self.data(current);
                next = data.next;
                if next.is_none() {
                    let Some(parent) = data.parent else {
                        return;
                    };
                    current = parent;
                }
            }
            let Some(next) = next else {
                return;
            };
            current = next;
        }
    }

    #[must_use]
    fn start_before_next(&self, node: Node) -> Option<usize> {
        if self.offsets.has(node.index()) {
            return None;
        }
        let next = self.data(node).next?;
        if !self.offsets.has(next.index()) {
            return None;
        }
        (self.offsets.start(next.index())? as usize).checked_sub(self.len(node))
    }

    pub fn start(&self, node: Node) -> usize {
        if let Some(start) = self.start_before_next(node) {
            return start;
        }
        let mut offset = 0;
        let mut current = node;
        loop {
            if let Some(start) = self.offsets.start(current.index()) {
                return offset + start as usize;
            }
            let data = self.data(current);
            if let Some(prev) = data.prev {
                offset += self.len(prev);
                current = prev;
            } else if let Some(parent) = data.parent {
                current = parent;
            } else {
                return offset;
            }
        }
    }

    #[must_use]
    pub fn end(&self, node: Node) -> usize {
        self.start(node) + self.len(node)
    }

    pub fn watch(&mut self, comment_tags: Vec<String>) {
        self.watched = Some(comment_tags);
        self.touch(self.root);
    }

    pub fn take_touched(&mut self) -> Vec<Node> {
        std::mem::take(&mut self.touched)
    }

    fn touch(&mut self, node: Node) {
        let Some(tags) = &self.watched else {
            return;
        };
        let is_watched = |node: &Node| {
            let kind = self.kind(*node);
            kind == ANNOTATION_ENTRY
                || (!tags.is_empty() && COMMENTS.contains(kind) && {
                    let text = self.text(*node);
                    tags.iter().any(|tag| text.contains(tag.as_str()))
                })
        };
        let found: Vec<Node> = std::iter::once(node)
            .chain(self.descendants(node))
            .filter(is_watched)
            .collect();
        self.touched.extend(found);
    }

    pub(crate) fn is_attached(&self, node: Node) -> bool {
        self.offsets.has(node.index()) || self.parents(node).last().unwrap_or(node) == self.root
    }

    fn grow(&mut self, parent: Option<Node>, added: Size, removed: Size) {
        self.version += 1;
        let mut current = parent;
        while let Some(node) = current {
            let Some(data) = self.nodes.get_mut(node.index()) else {
                self.crash();
                return;
            };
            match data.size.changed(added, removed) {
                Some(size) => data.size = size,
                None => self.crashed.set(true),
            }
            current = data.parent;
            if data.kind == ANNOTATION_ENTRY && self.watched.is_some() {
                self.touched.push(node);
            }
        }
    }

    pub fn remove(&mut self, node: Node) {
        let Data {
            parent,
            prev,
            next,
            size,
            ..
        } = *self.data(node);
        self.lines_before_removal(node);
        self.shift_after(node, 0, size.len16);
        self.forget_offsets(node);
        match prev {
            Some(prev) => self.change(prev, |data| data.next = next),
            None => {
                if let Some(parent) = parent {
                    self.change(parent, |data| data.first = next);
                }
            }
        }
        match next {
            Some(next) => self.change(next, |data| data.prev = prev),
            None => {
                if let Some(parent) = parent {
                    self.change(parent, |data| data.last = prev);
                }
            }
        }
        self.change(node, |data| {
            data.parent = None;
            data.prev = None;
            data.next = None;
        });
        self.touch(node);
        self.grow(parent, Size::default(), size);
    }

    pub fn append(&mut self, parent: Node, node: Node) {
        self.add_child(parent, node, None);
    }

    pub fn add_child(&mut self, parent: Node, node: Node, before: Option<Node>) {
        let before = if before == Some(node) {
            self.next(node)
        } else {
            before
        };
        if self.parent(node).is_some() || self.prev(node).is_some() || self.next(node).is_some() {
            self.remove(node);
        }
        let prev = match before {
            Some(before) => self.prev(before),
            None => self.last(parent),
        };
        self.change(node, |data| {
            data.parent = Some(parent);
            data.prev = prev;
            data.next = before;
        });
        let size = self.data(node).size;
        match prev {
            Some(prev) => self.change(prev, |data| data.next = Some(node)),
            None => self.change(parent, |data| data.first = Some(node)),
        }
        match before {
            Some(before) => self.change(before, |data| data.prev = Some(node)),
            None => self.change(parent, |data| data.last = Some(node)),
        }
        self.shift_after(node, size.len16, 0);
        self.touch(node);
        self.grow(Some(parent), size, Size::default());
        self.lines_after_insertion(node);
    }

    pub fn insert_before(&mut self, anchor: Node, node: Node) {
        if let Some(parent) = self.parent(anchor) {
            self.add_child(parent, node, Some(anchor));
        }
    }

    pub fn insert_after(&mut self, anchor: Node, node: Node) {
        if let Some(parent) = self.parent(anchor) {
            let next = self.next(anchor);
            self.add_child(parent, node, next);
        }
    }

    pub fn replace(&mut self, old: Node, new: Node) {
        if old == new {
            return;
        }
        if self.parent(new).is_some() {
            self.remove(new);
        }
        self.insert_before(old, new);
        self.remove(old);
    }

    pub fn replace_leaf_text(&mut self, node: Node, text: &str) -> Node {
        let new = self.new_leaf(self.kind(node), text);
        self.replace(node, new);
        new
    }

    pub fn copy(&mut self, node: Node) -> Node {
        let mut data = *self.data(node);
        let children: Vec<Node> = self.children(node).collect();
        data.parent = None;
        data.prev = None;
        data.next = None;
        data.first = None;
        data.last = None;
        if !data.leaf {
            data.size = Size::default();
        }
        let copy = self.add(data);
        for child in children {
            let child = self.copy(child);
            self.append(copy, child);
        }
        copy
    }

    pub fn import(&mut self, other: &Self, node: Node) -> Node {
        if other.is_leaf_element(node) {
            return self.new_leaf(other.kind(node), other.leaf_text(node));
        }
        let new = self.new_composite(other.kind(node));
        for child in other.children(node) {
            let child = self.import(other, child);
            self.append(new, child);
        }
        new
    }
}

#[derive(Debug, Clone)]
pub struct Children<'a> {
    tree: &'a Tree,
    parent: Node,
    next: Option<Node>,
    started: bool,
}

impl Iterator for Children<'_> {
    type Item = Node;

    fn next(&mut self) -> Option<Node> {
        let node = if self.started {
            self.next
        } else {
            self.started = true;
            self.tree.first(self.parent)
        };
        self.next = node.and_then(|node| self.tree.next(node));
        node
    }
}

#[derive(Debug, Clone)]
pub struct Descendants<'a> {
    tree: &'a Tree,
    top: Node,
    current: Option<Node>,
}

impl Iterator for Descendants<'_> {
    type Item = Node;

    fn next(&mut self) -> Option<Node> {
        let mut node = self.current?;
        if let Some(first) = self.tree.first(node) {
            self.current = Some(first);
            return Some(first);
        }
        loop {
            if node == self.top {
                self.current = None;
                return None;
            }
            if let Some(next) = self.tree.next(node) {
                self.current = Some(next);
                return Some(next);
            }
            match self.tree.parent(node) {
                Some(parent) => node = parent,
                None => {
                    self.current = None;
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::{IDENTIFIER, WHITE_SPACE};
    use crate::parser::parse;

    fn other_node() -> Node {
        Node(NonZeroU32::new(1000).unwrap())
    }

    fn crashes(work: impl FnOnce(&mut Tree)) -> bool {
        let mut tree = Tree::new("a\u{e9}");
        let root = tree.root();
        let leaf = tree.new_source_leaf(IDENTIFIER, 0, 3);
        tree.append(root, leaf);
        tree.refresh_offsets();
        assert!(!tree.has_crashed());
        assert_eq!(tree.text(root), "a\u{e9}");
        work(&mut tree);
        tree.has_crashed()
    }

    #[test]
    fn a_node_of_another_tree_is_a_crash_of_the_rule() {
        assert!(crashes(|tree| assert_eq!(tree.text(other_node()), "")));
        assert!(crashes(|tree| assert_eq!(tree.start(other_node()), 0)));
        assert!(crashes(|tree| tree.remove(other_node())));
        assert!(crashes(|tree| tree.append(other_node(), tree.root())));
        assert!(crashes(|tree| tree.append(tree.root(), other_node())));
        assert!(crashes(|tree| tree.replace(tree.root(), other_node())));
        assert!(crashes(|tree| _ = tree.copy(other_node())));
    }

    #[test]
    fn a_leaf_outside_the_text_is_a_crash_of_the_rule() {
        for (start, end) in [(0, 2), (2, 3), (1, 0), (0, 4), (4, 4), (0, usize::MAX)] {
            assert!(
                crashes(|tree| {
                    let leaf = tree.new_source_leaf(WHITE_SPACE, start, end);
                    assert_eq!(tree.leaf_text(leaf), "");
                }),
                "{start} {end}"
            );
        }
    }

    #[test]
    fn a_text_is_found_from_every_place() {
        let tree = Tree::new("a\u{e9}b");
        for (needle, from, found) in [
            ("b", 0, true),
            ("b", 2, true),
            ("\u{e9}", 2, false),
            ("", 0, true),
            ("", 4, true),
            ("b", 4, false),
            ("", 5, false),
        ] {
            assert_eq!(tree.buffer_contains(needle, from), found, "{needle} {from}");
        }
    }

    fn check(tree: &Tree) {
        for node in std::iter::once(tree.root()).chain(tree.descendants(tree.root())) {
            let text = tree.text(node);
            assert_eq!(tree.has_line_break(node), text.contains('\n'), "{text:?}");
            assert_eq!(tree.len(node), utf16_len(&text), "{text:?}");
        }
    }

    #[test]
    fn a_copied_moved_or_imported_part_keeps_its_line_breaks() {
        let mut tree = parse("fun f() {\n  g()\n}\nval a = 1\n", false);
        let root = tree.root();
        let function = tree.first(root).and_then(|first| tree.next(first));
        let function = std::iter::successors(function, |node| tree.next(*node))
            .find(|node| tree.has_line_break(*node) && tree.first(*node).is_some())
            .unwrap();
        let copy = tree.copy(function);
        tree.append(root, copy);
        check(&tree);
        tree.add_child(root, function, None);
        check(&tree);
        let other = parse("class A {\n  val b = 1\n}\n", false);
        let imported = tree.import(&other, other.root());
        tree.append(root, imported);
        check(&tree);
        assert_eq!(tree.text(root).matches('\n').count(), 9);
    }

    #[test]
    fn a_node_knows_its_line_breaks_after_every_edit() {
        let mut tree = parse("fun f(\n  a: B,\n  \u{1f600}: C) {\n\n  g()\n}\n", false);
        check(&tree);
        loop {
            let root = tree.root();
            let Some(leaf) = tree
                .descendants(root)
                .find(|node| tree.is_leaf_element(*node) && tree.has_line_break(*node))
            else {
                break;
            };
            let copy = tree.copy(leaf);
            tree.insert_after(leaf, copy);
            check(&tree);
            tree.remove(copy);
            check(&tree);
            _ = tree.replace_leaf_text(leaf, " ");
            check(&tree);
        }
        assert!(!tree.has_line_break(tree.root()));
    }
}
