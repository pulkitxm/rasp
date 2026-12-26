use std::cell::Cell;

use crate::config::MAX_LINE_LENGTH_OFF;
use crate::ext::{Flow, OrCrash};
use crate::kind::{EOL_COMMENT, WHITE_SPACE};
use crate::tree::{Node, Tree, utf16_len};

#[derive(Debug, Clone, Copy)]
struct Stretch {
    opening: Option<Node>,
    checked: Node,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    LineEnd,
    Leaf(Option<Node>),
}

type Search = Cell<Option<Stretch>>;

#[derive(Debug, Default)]
pub struct Lines {
    indents: Search,
    openings: Search,
    breaks: Search,
}

impl Lines {
    const fn all(&self) -> [&Search; 3] {
        [&self.indents, &self.openings, &self.breaks]
    }
}

impl Tree {
    fn find_opening(
        &self,
        node: Node,
        search: &Search,
        is_opening: impl Fn(Node) -> bool,
    ) -> Option<Node> {
        let previous = self.prev_leaf_any(node)?;
        let is_attached = self.is_attached(node);
        let known = search.get().filter(|_| is_attached);
        if let Some(Stretch { opening, checked }) = known
            && opening.is_none_or(|opening| self.end(opening) <= self.start(node))
            && self.start(node) <= self.start(checked)
        {
            return opening;
        }
        let mut opening = None;
        let mut leaf = Some(previous);
        while let Some(current) = leaf {
            if is_opening(current) {
                opening = Some(current);
                break;
            }
            if let Some(known) = known.filter(|known| known.checked == current) {
                opening = known.opening;
                break;
            }
            leaf = self.prev_leaf_any(current);
        }
        if is_attached {
            search.set((opening != Some(previous)).then_some(Stretch {
                opening,
                checked: previous,
            }));
        }
        opening
    }

    fn move_checked(&self, search: &Search, before: Node) {
        let known = search.take();
        search.set(known.and_then(|known| {
            let checked = self.prev_leaf_any(before)?;
            (known.opening != Some(checked)).then_some(Stretch { checked, ..known })
        }));
    }

    pub(crate) fn forget_lines(&self) {
        for search in self.lines.all() {
            search.set(None);
        }
    }

    pub(crate) fn lines_before_removal(&self, node: Node) {
        let is_within = |leaf: Node| leaf == node || self.parents(leaf).any(|part| part == node);
        for search in self.lines.all() {
            let Some(known) = search.get() else {
                continue;
            };
            if known.opening.is_some_and(is_within) {
                search.set(None);
            } else if is_within(known.checked) {
                self.move_checked(search, node);
            }
        }
    }

    pub(crate) fn lines_after_insertion(&self, node: Node) {
        if self.lines.all().iter().all(|search| search.get().is_none())
            || !self.breaks_line(node)
            || !self.is_attached(node)
        {
            return;
        }
        let start = self.start(node);
        for search in self.lines.all() {
            let cuts = search.get().is_some_and(|known| {
                start <= self.start(known.checked)
                    && known
                        .opening
                        .is_none_or(|opening| self.start(opening) <= start)
            });
            if cuts {
                self.move_checked(search, node);
            }
        }
    }

    pub(crate) fn indent_leaf(&self, node: Node) -> Option<Node> {
        self.find_opening(node, &self.lines.indents, |leaf| {
            self.kind(leaf) == WHITE_SPACE && self.leaf_text(leaf).contains('\n')
        })
    }

    pub(crate) fn line_opening(&self, node: Node) -> Option<Node> {
        self.find_opening(node, &self.lines.openings, |leaf| {
            self.has_line_break(leaf) && !self.is_part_of_comment(leaf)
        })
    }

    fn line_break_before(&self, node: Node) -> Option<Node> {
        self.find_opening(node, &self.lines.breaks, |leaf| self.breaks_line(leaf))
    }

    fn breaks_line(&self, node: Node) -> bool {
        self.kind(node) == EOL_COMMENT
            || (self.is_leaf_element(node) && self.leaf_text(node).contains('\n'))
            || self.children(node).any(|child| self.breaks_line(child))
    }

    #[must_use]
    pub fn first_leaf_on_line_or_self(&self, node: Node) -> Node {
        self.line_opening(node).unwrap_or_else(|| {
            let first = self
                .first_non_empty_leaf(self.root())
                .filter(|first| self.end(*first) <= self.start(node));
            first.or_else(|| self.prev_leaf_any(node)).unwrap_or(node)
        })
    }

    pub fn exceeds_line(
        &self,
        node: Node,
        until: Until,
        keep_comment: bool,
        limit: usize,
    ) -> Flow<bool> {
        if limit >= MAX_LINE_LENGTH_OFF {
            return Ok(false);
        }
        let begin = self.first_child_leaf_or_self(node);
        let reaches = match until {
            Until::LineEnd => true,
            Until::Leaf(None) => false,
            Until::Leaf(Some(stop)) => self.start(stop) >= self.start(node) && !self.is_empty(stop),
        };
        let is_direct = reaches
            && self.is_attached(node)
            && self.is_leaf_element(begin)
            && !self.is_empty(begin)
            && self.kind(begin) != EOL_COMMENT
            && !self.has_line_break(begin)
            && self.line_opening(node) == self.line_break_before(node);
        if !is_direct {
            let leaves = self.leaves_on_line(node).take_while(|leaf| match until {
                Until::LineEnd => true,
                Until::Leaf(stop) => self.prev_leaf(*leaf) != stop,
            });
            let length = if keep_comment {
                self.line_length(leaves)?
            } else {
                self.line_length(self.drop_trailing_eol_comment(leaves))?
            };
            return Ok(length > limit);
        }
        let mut length = match self.line_opening(node) {
            None => self.start(node),
            Some(opening) => {
                let text = self.leaf_text(opening);
                let trimmed = text.trim_start_matches('\n');
                if let Some((line, _)) = trimmed.split_once('\n') {
                    return Ok(utf16_len(line) > limit);
                }
                (utf16_len(trimmed) + self.start(node))
                    .checked_sub(self.end(opening))
                    .or_crash()?
            }
        };
        for leaf in std::iter::once(begin).chain(self.leaves(begin)) {
            if length > limit {
                return Ok(true);
            }
            if self.has_line_break(leaf) && !self.is_part_of_comment(leaf) {
                break;
            }
            let ends = !keep_comment
                && (self.kind(leaf) == EOL_COMMENT
                    || (self.is_white_space(leaf)
                        && self.is_kind(self.next_leaf(leaf), EOL_COMMENT)));
            if ends {
                break;
            }
            let text = self.leaf_text(leaf);
            if let Some((line, _)) = text.split_once('\n') {
                length += utf16_len(line);
                break;
            }
            length += self.len(leaf);
            if until == Until::Leaf(Some(leaf)) {
                break;
            }
        }
        Ok(length > limit)
    }
}
