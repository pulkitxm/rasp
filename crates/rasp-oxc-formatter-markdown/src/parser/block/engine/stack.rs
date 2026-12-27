//! The open containers, with the positions of the ones that decide about a whole line.
//!
//! A line that says nothing about a container matches it without a look at the container itself:
//! a directive needs no prefix, and an empty line continues everything but a blockquote.
//! The positions let the engine step over these.

use super::state::OpenContainer;

#[derive(Default)]
pub(super) struct Stack {
    containers: Vec<OpenContainer>,
    quotes: Vec<usize>,
    /// Start and end of every run of directives that sit directly in each other.
    runs: Vec<(usize, usize)>,
    /// The directives that strip an indent.
    indented: Vec<usize>,
    /// The directives by the length of their fence, in the order of the lengths.
    fences: Vec<(u32, Vec<usize>)>,
}

impl Stack {
    pub(super) fn push(&mut self, container: OpenContainer) {
        let index = self.containers.len();
        match &container {
            OpenContainer::Quote { .. } => self.quotes.push(index),
            OpenContainer::Directive { fence_len, content_indent, .. } => {
                match self.runs.last_mut() {
                    Some((_, end)) if *end == index => *end += 1,
                    _ => self.runs.push((index, index + 1)),
                }
                if *content_indent > 0 {
                    self.indented.push(index);
                }
                match self.fence(*fence_len) {
                    Ok(at) => self.fences[at].1.push(index),
                    Err(at) => self.fences.insert(at, (*fence_len, vec![index])),
                }
            }
            _ => {}
        }
        self.containers.push(container);
    }

    pub(super) fn pop(&mut self) -> Option<OpenContainer> {
        let container = self.containers.pop()?;
        let index = self.containers.len();
        self.quotes.pop_if(|quote| *quote == index);
        self.indented.pop_if(|directive| *directive == index);
        if let OpenContainer::Directive { fence_len, .. } = &container {
            if let Some((_, end)) = self.runs.last_mut() {
                *end = index;
            }
            self.runs.pop_if(|(start, end)| start == end);
            if let Ok(at) = self.fence(*fence_len) {
                self.fences[at].1.pop();
            }
        }
        Some(container)
    }

    fn fence(&self, len: u32) -> Result<usize, usize> {
        self.fences.binary_search_by_key(&len, |(len, _)| *len)
    }

    pub(super) fn len(&self) -> usize {
        self.containers.len()
    }

    pub(super) fn get(&self, index: usize) -> Option<&OpenContainer> {
        self.containers.get(index)
    }

    pub(super) fn last(&self) -> Option<&OpenContainer> {
        self.containers.last()
    }

    pub(super) fn last_mut(&mut self) -> Option<&mut OpenContainer> {
        self.containers.last_mut()
    }

    pub(super) fn has_quote(&self) -> bool {
        !self.quotes.is_empty()
    }

    /// The outermost blockquote at or after `from`.
    pub(super) fn quote_from(&self, from: usize) -> Option<usize> {
        first_from(&self.quotes, from)
    }

    /// The innermost blockquote before `end`.
    pub(super) fn quote_before(&mut self, end: usize) -> Option<&mut OpenContainer> {
        let before = self.quotes.partition_point(|quote| *quote < end);
        let index = *self.quotes.get(before.checked_sub(1)?)?;
        self.containers.get_mut(index)
    }

    pub(super) fn has_directive_from(&self, from: usize) -> bool {
        self.runs.last().is_some_and(|(_, end)| *end > from)
    }

    /// The last directive that sees a line as the one at `index` does:
    /// the next one that strips an indent, if there is an indent, or the end of the run.
    pub(super) fn last_alike(&self, index: usize, has_indent: bool) -> usize {
        let run = self.runs.partition_point(|(_, end)| *end <= index);
        let last = self.runs.get(run).map_or(index, |(_, end)| end - 1);
        if has_indent {
            first_from(&self.indented, index).map_or(last, |i| i.min(last))
        } else {
            last
        }
    }

    /// The outermost directive in `from..=last` that a fence of `len` colons closes.
    pub(super) fn closed_by(&self, len: u32, from: usize, last: usize) -> Option<usize> {
        self.fences
            .iter()
            .take_while(|(fence, _)| *fence <= len)
            .filter_map(|(_, directives)| first_from(directives, from))
            .min()
            .filter(|index| *index <= last)
    }
}

fn first_from(sorted: &[usize], from: usize) -> Option<usize> {
    sorted.get(sorted.partition_point(|index| *index < from)).copied()
}
