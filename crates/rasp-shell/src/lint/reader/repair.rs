use std::borrow::Cow;

use super::word::{ACUTE, Word};
use super::{Reader, is_name};
use crate::lexer::MASK;

#[derive(Default)]
pub(in super::super) struct Repairs {
    plain: Vec<Mark>,
    needed: Vec<Edit>,
    edits: Vec<Edit>,
    forced: bool,
}

type Mark = (usize, usize);
type Edit = (usize, usize, char);

fn edited<'a>(text: &'a str, edits: impl Iterator<Item = &'a Edit>) -> Cow<'a, str> {
    let mut edits = edits.peekable();
    if edits.peek().is_none() {
        return Cow::Borrowed(text);
    }
    let mut bytes = text.as_bytes().to_vec();
    for (start, stop, fill) in edits {
        if let (Some(range), Ok(fill)) = (bytes.get_mut(*start..*stop), u8::try_from(*fill)) {
            range.fill(fill);
        }
    }
    Cow::Owned(String::from_utf8(bytes).unwrap_or_default())
}

impl Repairs {
    pub(super) const fn lengths(&self) -> (usize, usize) {
        (self.plain.len(), self.edits.len())
    }

    pub(super) const fn force(&mut self) {
        self.forced = true;
    }

    pub(in super::super) const fn forced(&self) -> bool {
        self.forced
    }

    pub(super) fn truncate(&mut self, (plain, edits): (usize, usize)) {
        self.plain.truncate(plain);
        self.edits.truncate(edits);
    }

    pub(in super::super) fn plain(&self) -> Vec<Mark> {
        let mut plain = self.plain.clone();
        plain.sort_unstable();
        plain
    }

    pub(in super::super) fn needed<'a>(&'a self, text: &'a str) -> Cow<'a, str> {
        edited(text, self.needed.iter())
    }

    pub(in super::super) fn all<'a>(&'a self, text: &'a str) -> Cow<'a, str> {
        edited(text, self.needed.iter().chain(&self.edits))
    }
}

impl Reader {
    pub(super) fn visible_nulls(&mut self, text: &str) {
        let nulls = text.match_indices('\0');
        self.repairs
            .needed
            .extend(nulls.map(|(at, _)| (at, at + 1, '\u{2}')));
    }

    pub(super) fn end_line(&mut self, at: usize) {
        let edit = (self.offset(at), self.offset(at + 1), '\n');
        self.repairs.needed.push(edit);
    }

    pub(super) fn skip_word(&mut self, start: usize, stop: usize) {
        let edits = (start..stop).map(|at| (self.offset(at), self.offset(at + 1), ' '));
        let edits: Vec<_> = edits.collect();
        self.repairs.needed.extend(edits);
    }

    pub(super) fn plain_mark(&mut self, start: usize) {
        self.repairs.plain.push((self.offset(start), 0));
    }

    pub(super) fn plain_sign(&mut self, start: usize, stop: usize) {
        let (start, stop) = (self.offset(start), self.offset(stop));
        self.repairs.plain.push((start, stop - start));
    }

    pub(super) fn join_test(&mut self, start: usize, all: bool) {
        self.repairs.force();
        self.fill(start, start + 1, '-');
        self.fill(start + 1, start + 2, if all { 'a' } else { 'o' });
    }

    pub(super) fn fill(&mut self, start: usize, stop: usize, fill: char) {
        let Some(last) = stop.checked_sub(1).filter(|last| *last >= start) else {
            return;
        };
        let size = self.char_at(last).map_or(0, char::len_utf8);
        let edit = (self.offset(start), self.offset(last) + size, fill);
        self.repairs.edits.push(edit);
    }

    pub(super) fn accent(&mut self, at: usize) {
        if self.char_at(at) == Some(ACUTE) {
            self.note_at(1077, at);
        }
    }

    pub(super) fn straighten(&mut self, at: usize, sign: usize) {
        if self.char_at(at) == Some(ACUTE) {
            self.repairs.force();
            let start = self.offset(at);
            self.repairs.edits.push((start, start + 2, ' '));
            self.repairs
                .edits
                .push((start + sign, start + sign + 1, '`'));
        }
    }

    pub(super) fn blank(&mut self, start: usize, stop: usize) {
        self.mask_with(start, stop, ' ');
    }

    pub(super) fn blank_line(&mut self, start: usize) {
        let rest = self.slice(start, self.end_at()).iter();
        let length = rest.take_while(|c| !matches!(c, '\n' | '\r')).count();
        self.blank(start, start + length);
    }

    pub(super) fn mask_with(&mut self, start: usize, stop: usize, fill: char) {
        for at in start..stop {
            if self.char_at(at) != Some('\n') {
                self.fill(at, at + 1, fill);
            }
        }
    }

    pub(super) fn mask(&mut self, start: usize, stop: usize, odd: impl Fn(char) -> bool) {
        for at in start..stop {
            if self.char_at(at).is_some_and(&odd) {
                self.fill(at, at + 1, MASK);
            }
        }
    }

    pub(super) fn mask_index(&mut self, start: usize, stop: usize) {
        let index = self.slice(start, stop);
        if index == ['-'] {
            self.fill(start, stop, '0');
            return;
        }
        if index
            .iter()
            .any(|c| matches!(c, '.' | ':' | '#' | '?' | '!'))
            && !index
                .iter()
                .any(|c| matches!(c, '$' | '`' | '"' | '\'' | '\\'))
        {
            self.mask(start, stop, |c| !is_name(c));
        }
    }

    pub(super) fn mask_assigned(&mut self, word: Word) {
        let text = self.slice(word.start, word.stop);
        let name = text.iter().position(|c| *c == '=').unwrap_or_default();
        let plain = !text
            .iter()
            .take(name)
            .any(|c| matches!(c, '[' | '"' | '\'' | '`' | '('));
        if plain {
            let name = name
                - usize::from(
                    text.get(..name)
                        .is_some_and(|name| name.last() == Some(&'+')),
                );
            self.mask(word.start, word.start + name, |c| !is_name(c));
        }
    }
}
