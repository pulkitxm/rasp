use std::ops::ControlFlow;

use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION_ENTRY, BLOCK, CHARACTER_LITERAL, CLOSING_QUOTE, COMMENTS,
    EOL_COMMENT, FILE, FILE_ANNOTATION_LIST, FLOAT_LITERAL, INTEGER_LITERAL, INTERPOLATION_PREFIX,
    KDOC_PARTS, Kind, KindSet, MODIFIER_LIST, OPEN_QUOTE, SCRIPT, SCRIPT_INITIALIZER,
    STRING_TEMPLATE, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, WHITE_SPACE,
};
use crate::parser::parse;
use crate::tree::{Node, Tree, utf16_len};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crash;

pub type Flow<T = ()> = Result<T, Crash>;

pub trait OrCrash<T> {
    fn or_crash(self) -> Flow<T>;
}

impl<T> OrCrash<T> for Option<T> {
    fn or_crash(self) -> Flow<T> {
        self.ok_or(Crash)
    }
}

impl Tree {
    pub fn create_from_text(&mut self, text: &str) -> Option<Node> {
        let other = parse(text, true);
        let script = other.find_child(other.root(), SCRIPT)?;
        let block = other.find_child(script, BLOCK)?;
        let node = other.find_child(block, SCRIPT_INITIALIZER).unwrap_or(block);
        Some(self.import(&other, node))
    }

    fn next_leaf_strict(&self, node: Node) -> Option<Node> {
        let mut current = node;
        loop {
            if let Some(next) = self.next(current) {
                return Some(self.first_child_leaf_or_self(next));
            }
            current = self.parent(current)?;
        }
    }

    fn next_leaf_any(&self, node: Node) -> Option<Node> {
        if self.first(node).is_none() {
            self.next_leaf_strict(node)
        } else {
            Some(self.first_child_leaf_or_self(node))
        }
    }

    pub(crate) fn prev_leaf_any(&self, node: Node) -> Option<Node> {
        let mut current = node;
        loop {
            if let Some(prev) = self.prev(current) {
                return Some(self.last_child_leaf_or_self(prev));
            }
            current = self.parent(current)?;
        }
    }

    #[must_use]
    pub fn next_leaf(&self, node: Node) -> Option<Node> {
        let mut leaf = self.next_leaf_any(node);
        while let Some(current) = leaf {
            if !self.is_empty(current) {
                break;
            }
            leaf = self.next_leaf_any(current);
        }
        leaf
    }

    #[must_use]
    pub fn prev_leaf(&self, node: Node) -> Option<Node> {
        let mut leaf = self.prev_leaf_any(node);
        while let Some(current) = leaf {
            if !self.is_empty(current) {
                break;
            }
            leaf = self.prev_leaf_any(current);
        }
        leaf
    }

    #[must_use]
    pub fn is_glued(&self, first: Node, second: Node) -> bool {
        let is_word = |char: char| char.is_alphanumeric() || matches!(char, '_' | '`');
        let is_literal = |node: Node, quote: Kind| {
            let kind = self.kind(node);
            kind == quote || matches!(kind, INTEGER_LITERAL | FLOAT_LITERAL | CHARACTER_LITERAL)
        };
        let follows = is_literal(first, CLOSING_QUOTE);
        let leads = is_literal(second, OPEN_QUOTE) || self.kind(second) == INTERPOLATION_PREFIX;
        (follows && self.leaf_text(second).starts_with(is_word))
            || (leads && self.leaf_text(first).ends_with(is_word))
    }

    #[must_use]
    pub fn first_non_empty_leaf(&self, node: Node) -> Option<Node> {
        if self.is_empty(node) {
            return None;
        }
        let mut current = node;
        while let Some(child) = self.children(current).find(|child| !self.is_empty(*child)) {
            current = child;
        }
        Some(current)
    }

    pub fn next_leaf_where(
        &self,
        node: Node,
        mut predicate: impl FnMut(Node) -> bool,
    ) -> Option<Node> {
        let mut leaf = self.next_leaf_any(node);
        while let Some(current) = leaf {
            if predicate(current) {
                break;
            }
            leaf = self.next_leaf_any(current);
        }
        leaf
    }

    pub fn prev_leaf_where(
        &self,
        node: Node,
        mut predicate: impl FnMut(Node) -> bool,
    ) -> Option<Node> {
        let mut leaf = self.prev_leaf_any(node);
        while let Some(current) = leaf {
            if predicate(current) {
                break;
            }
            leaf = self.prev_leaf_any(current);
        }
        leaf
    }

    #[must_use]
    pub fn first_child_leaf_or_self(&self, node: Node) -> Node {
        let mut current = node;
        while let Some(first) = self.first(current) {
            current = first;
        }
        current
    }

    #[must_use]
    pub fn last_child_leaf_or_self(&self, node: Node) -> Node {
        let mut current = node;
        while let Some(last) = self.last(current) {
            current = last;
        }
        current
    }

    #[must_use]
    pub fn is_code(&self, node: Node) -> bool {
        !self.is_white_space(node) && !self.is_part_of_comment(node)
    }

    #[must_use]
    pub fn prev_code_leaf(&self, node: Node) -> Option<Node> {
        let mut leaf = self.prev_leaf(node);
        while let Some(current) = leaf {
            if self.is_code(current) {
                break;
            }
            leaf = self.prev_leaf(current);
        }
        leaf
    }

    #[must_use]
    pub fn next_code_leaf(&self, node: Node) -> Option<Node> {
        let mut leaf = self.next_leaf(node);
        while let Some(current) = leaf {
            if self.is_code(current) {
                break;
            }
            leaf = self.next_leaf(current);
        }
        leaf
    }

    #[must_use]
    pub fn prev_code_sibling(&self, node: Node) -> Option<Node> {
        self.siblings_before(node)
            .find(|sibling| self.is_code(*sibling))
    }

    #[must_use]
    pub fn next_code_sibling(&self, node: Node) -> Option<Node> {
        self.siblings(node).find(|sibling| self.is_code(*sibling))
    }

    pub fn siblings(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        std::iter::successors(self.next(node), |sibling| self.next(*sibling))
    }

    pub fn siblings_before(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        std::iter::successors(self.prev(node), |sibling| self.prev(*sibling))
    }

    pub fn parents(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        std::iter::successors(self.parent(node), |parent| self.parent(*parent))
    }

    #[must_use]
    pub fn find_parent(&self, node: Node, kind: Kind) -> Option<Node> {
        self.parents(node).find(|parent| self.kind(*parent) == kind)
    }

    #[must_use]
    pub fn is_inside(&self, leaf: Node, node: Node) -> bool {
        if self.is_leaf(leaf) && !self.is_empty(leaf) {
            self.start(node) <= self.start(leaf) && self.end(leaf) <= self.end(node)
        } else {
            self.parents(leaf).any(|parent| parent == node)
        }
    }

    #[must_use]
    pub fn is_part_of(&self, node: Node, kind: Kind) -> bool {
        self.kind(node) == kind || self.find_parent(node, kind).is_some()
    }

    #[must_use]
    pub fn is_part_of_any(&self, node: Node, kinds: &KindSet) -> bool {
        kinds.contains(self.kind(node))
            || self
                .parents(node)
                .any(|parent| kinds.contains(self.kind(parent)))
    }

    #[must_use]
    pub fn is_part_of_string(&self, node: Node) -> bool {
        self.find_parent(node, STRING_TEMPLATE).is_some()
    }

    #[must_use]
    pub fn is_part_of_comment(&self, node: Node) -> bool {
        std::iter::once(node)
            .chain(self.parents(node))
            .enumerate()
            .take_while(|(depth, part)| *depth < 2 || KDOC_PARTS.contains(self.kind(*part)))
            .any(|(_, part)| COMMENTS.contains(self.kind(part)))
    }

    pub fn is_kind(&self, node: impl Into<Option<Node>>, kind: Kind) -> bool {
        node.into().is_some_and(|node| self.kind(node) == kind)
    }

    pub fn is_any_kind(&self, node: impl Into<Option<Node>>, kinds: &[Kind]) -> bool {
        node.into()
            .is_some_and(|node| kinds.contains(&self.kind(node)))
    }

    pub fn is_white_space(&self, node: impl Into<Option<Node>>) -> bool {
        self.is_kind(node, WHITE_SPACE)
    }

    pub fn is_white_space_with_newline(&self, node: impl Into<Option<Node>>) -> bool {
        node.into()
            .is_some_and(|node| self.is_white_space(node) && self.has_line_break(node))
    }

    pub fn is_white_space_without_newline(&self, node: impl Into<Option<Node>>) -> bool {
        node.into()
            .is_some_and(|node| self.is_white_space(node) && !self.has_line_break(node))
    }

    pub fn is_white_space_without_newline_or_null(&self, node: impl Into<Option<Node>>) -> bool {
        let node = node.into();
        node.is_none() || self.is_white_space_without_newline(node)
    }

    #[must_use]
    pub fn is_root(&self, node: Node) -> bool {
        self.kind(node) == FILE
    }

    #[must_use]
    pub fn is_leaf(&self, node: Node) -> bool {
        self.first(node).is_none()
    }

    #[must_use]
    pub fn find_child(&self, node: Node, kind: Kind) -> Option<Node> {
        self.children(node).find(|child| self.kind(*child) == kind)
    }

    #[must_use]
    pub fn find_child_in(&self, node: Node, kinds: &[Kind]) -> Option<Node> {
        self.children(node)
            .find(|child| kinds.contains(&self.kind(*child)))
    }

    #[must_use]
    pub fn has_child(&self, node: Node, kind: Kind) -> bool {
        self.find_child(node, kind).is_some()
    }

    #[must_use]
    pub fn find_descendant(&self, node: Node, kind: Kind) -> Option<Node> {
        self.descendants(node)
            .find(|child| self.kind(*child) == kind)
    }

    fn next_leaf_element(&self, node: Node) -> Option<Node> {
        let mut current = node;
        loop {
            let mut sibling = self.next(current);
            while let Some(next) = sibling {
                if let Some(leaf) = self.first_leaf_element(next) {
                    return Some(leaf);
                }
                sibling = self.next(next);
            }
            current = self.parent(current)?;
        }
    }

    fn prev_leaf_element(&self, node: Node) -> Option<Node> {
        let mut current = node;
        loop {
            let mut sibling = self.prev(current);
            while let Some(prev) = sibling {
                if let Some(leaf) = self.last_leaf_element(prev) {
                    return Some(leaf);
                }
                sibling = self.prev(prev);
            }
            current = self.parent(current)?;
        }
    }

    pub fn leaves(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        std::iter::successors(self.next_leaf_element(node), |leaf| {
            self.next_leaf_element(*leaf)
        })
    }

    pub fn leaves_before(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        std::iter::successors(self.prev_leaf_element(node), |leaf| {
            self.prev_leaf_element(*leaf)
        })
    }

    pub fn leaves_including_self(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        self.is_leaf(node)
            .then_some(node)
            .into_iter()
            .chain(self.leaves(node))
    }

    pub fn leaves_before_including_self(
        &self,
        node: Node,
    ) -> impl Iterator<Item = Node> + Clone + '_ {
        self.is_leaf(node)
            .then_some(node)
            .into_iter()
            .chain(self.leaves_before(node))
    }

    pub fn leaves_in_open_range(
        &self,
        from: Node,
        to: Node,
    ) -> impl Iterator<Item = Node> + Clone + '_ {
        let last = self.last_child_leaf_or_self(to);
        self.leaves(from)
            .take_while(move |leaf| *leaf != to && *leaf != last)
    }

    pub fn leaves_in_closed_range(
        &self,
        from: Node,
        to: Node,
    ) -> impl Iterator<Item = Node> + Clone + '_ {
        let stop = self.next_leaf(self.last_child_leaf_or_self(to));
        self.leaves_including_self(self.first_child_leaf_or_self(from))
            .take_while(move |leaf| Some(*leaf) != stop)
    }

    #[must_use]
    pub fn has_newline_in_closed_range(&self, from: Node, to: Node) -> bool {
        self.leaves_in_closed_range(from, to)
            .any(|leaf| self.has_line_break(leaf))
    }

    #[must_use]
    pub fn no_newline_in_closed_range(&self, from: Node, to: Node) -> bool {
        !self.has_newline_in_closed_range(from, to)
    }

    #[must_use]
    pub fn no_newline_in_open_range(&self, from: Node, to: Node) -> bool {
        !self
            .leaves_in_open_range(from, to)
            .any(|leaf| self.has_line_break(leaf))
    }

    #[must_use]
    pub fn column(&self, node: Node) -> usize {
        self.indent_leaf(node).map_or_else(
            || self.start(node),
            |leaf| {
                let text = self.leaf_text(leaf);
                let after = text.rsplit_once('\n').map_or(text, |(_, last)| last);
                let line_start = self.end(leaf).checked_sub(utf16_len(after));
                line_start
                    .and_then(|line_start| self.start(node).checked_sub(line_start))
                    .unwrap_or_else(|| {
                        self.crash();
                        0
                    })
            },
        ) + 1
    }

    #[must_use]
    pub fn indent_without_newline(&self, node: Node) -> String {
        self.indent_leaf(node).map_or_default(|leaf| {
            let text = self.leaf_text(leaf);
            text.rsplit_once('\n')
                .map_or(text, |(_, last)| last)
                .to_owned()
        })
    }

    #[must_use]
    pub fn indent(&self, node: Node) -> String {
        format!("\n{}", self.indent_without_newline(node))
    }

    #[must_use]
    pub fn last_leaf_on_line_or_null(&self, node: Node) -> Option<Node> {
        self.next_leaf_where(node, |leaf| self.has_line_break(leaf))
            .and_then(|leaf| self.prev_leaf(leaf))
    }

    pub fn leaves_on_line(&self, node: Node) -> impl Iterator<Item = Node> + Clone + '_ {
        let last = self.last_leaf_on_line_or_null(node);
        self.leaves_including_self(self.first_leaf_on_line_or_self(node))
            .take_while(move |leaf| last.is_none() || self.prev_leaf(*leaf) != last)
    }

    pub fn drop_trailing_eol_comment<'a>(
        &'a self,
        leaves: impl Iterator<Item = Node> + Clone + 'a,
    ) -> impl Iterator<Item = Node> + Clone + 'a {
        leaves.take_while(move |leaf| {
            !(self.is_white_space_without_newline(*leaf)
                && self.is_kind(self.next_leaf(*leaf), EOL_COMMENT))
                && self.kind(*leaf) != EOL_COMMENT
        })
    }

    pub fn line_length(&self, leaves: impl Iterator<Item = Node>) -> Flow<usize> {
        let mut leaves = leaves.peekable();
        let Some(first) = leaves.peek().copied() else {
            return Ok(0);
        };
        if !self.has_line_break(first) && self.prev_leaf(first).is_some() {
            return Err(Crash);
        }
        let mut started = false;
        let mut length = 0;
        let _ = leaves.try_for_each(|leaf| {
            for character in self.text(leaf).chars() {
                if character == '\n' {
                    if started {
                        return ControlFlow::Break(());
                    }
                } else {
                    started = true;
                    length += character.len_utf16();
                }
            }
            ControlFlow::Continue(())
        });
        Ok(length)
    }

    pub fn joined_text(&self, leaves: impl Iterator<Item = Node>) -> String {
        let mut text = String::new();
        for leaf in leaves {
            self.write_text(leaf, &mut text);
        }
        text
    }

    #[must_use]
    pub fn after_code_sibling(&self, node: Node, kind: Kind) -> bool {
        self.siblings_before(node)
            .any(|sibling| self.is_code(sibling) && self.kind(sibling) == kind)
    }

    #[must_use]
    pub fn before_code_sibling(&self, node: Node, kind: Kind) -> bool {
        self.siblings(node)
            .any(|sibling| self.is_code(sibling) && self.kind(sibling) == kind)
    }

    #[must_use]
    pub fn between_code_siblings(&self, node: Node, after: Kind, before: Kind) -> bool {
        self.after_code_sibling(node, after) && self.before_code_sibling(node, before)
    }

    #[must_use]
    pub fn has_modifier(&self, node: Node, kind: Kind) -> bool {
        self.find_child(node, MODIFIER_LIST)
            .is_some_and(|modifiers| self.has_child(modifiers, kind))
    }

    pub fn new_white_space(&mut self, text: &str) -> Node {
        self.new_leaf(WHITE_SPACE, text)
    }

    pub fn replace_text_with(&mut self, node: Node, text: &str) {
        if self.leaf_text(node) != text {
            let _ = self.replace_leaf_text(node, text);
        }
    }

    pub fn upsert_white_space_before(&mut self, node: Node, text: &str) {
        if self.is_leaf(node) {
            if self.is_white_space(node) {
                self.replace_text_with(node, text);
                return;
            }
            let previous = self.prev(node).or_else(|| self.prev_leaf(node));
            if let Some(previous) = previous.filter(|previous| self.is_white_space(*previous)) {
                self.replace_text_with(previous, text);
            } else if let Some(parent) = self
                .parent(node)
                .filter(|parent| self.first(*parent) == Some(node))
            {
                self.upsert_white_space_before(parent, text);
            } else if self.is_leaf_element(node) {
                let space = self.new_white_space(text);
                self.insert_before(node, space);
            } else {
                self.crash();
            }
            return;
        }
        match self.prev(node) {
            None => {
                if let Some(parent) = self.parent(node) {
                    self.upsert_white_space_before(parent, text);
                }
            }
            Some(prev) if self.is_leaf_element(prev) => self.upsert_white_space_after(prev, text),
            Some(_) => {
                let space = self.new_white_space(text);
                self.insert_before(node, space);
            }
        }
    }

    pub fn upsert_white_space_after(&mut self, node: Node, text: &str) {
        if self.is_leaf(node) {
            if self.is_white_space(node) {
                self.replace_text_with(node, text);
                return;
            }
            let next = self.next(node).or_else(|| self.next_leaf(node));
            if let Some(next) = next.filter(|next| self.is_white_space(*next)) {
                self.replace_text_with(next, text);
            } else if let Some(parent) = self
                .parent(node)
                .filter(|parent| self.last(*parent) == Some(node))
            {
                self.upsert_white_space_after(parent, text);
            } else if self.is_leaf_element(node) {
                let space = self.new_white_space(text);
                self.insert_after(node, space);
            } else {
                self.crash();
            }
            return;
        }
        match self.next(node) {
            None => {
                if let Some(parent) = self.parent(node) {
                    self.upsert_white_space_after(parent, text);
                }
            }
            Some(next) if self.is_leaf_element(next) => self.upsert_white_space_before(next, text),
            Some(next) => {
                let space = self.new_white_space(text);
                self.insert_before(next, space);
            }
        }
    }

    pub fn replace_with(&mut self, node: Node, new: Node) {
        if self.parent(node).is_some() {
            self.insert_before(node, new);
        }
        self.remove(node);
    }

    fn contains_max_line_length_suppression(&self, node: Option<Node>) -> bool {
        node.and_then(|node| self.find_child(node, ANNOTATION_ENTRY))
            .and_then(|entry| self.find_child(entry, VALUE_ARGUMENT_LIST))
            .is_some_and(|arguments| {
                self.children(arguments).any(|argument| {
                    self.kind(argument) == VALUE_ARGUMENT
                        && self.text(argument) == "\"ktlint:standard:max-line-length\""
                })
            })
    }

    fn is_annotated_with_max_line_length_suppression(&self, node: Node) -> bool {
        (self.kind(node) == ANNOTATED_EXPRESSION
            && self.contains_max_line_length_suppression(Some(node)))
            || self.contains_max_line_length_suppression(self.find_child(node, MODIFIER_LIST))
            || (self.is_root(node)
                && self.contains_max_line_length_suppression(
                    self.find_child(node, FILE_ANNOTATION_LIST),
                ))
    }

    #[must_use]
    pub fn has_no_max_line_length_suppression(&self, node: Node) -> bool {
        !self.allows_long_lines()
            || !self.is_annotated_with_max_line_length_suppression(node)
                && !self
                    .parents(node)
                    .any(|parent| self.is_annotated_with_max_line_length_suppression(parent))
    }
}
