use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stop(pub(super) usize);

pub(super) type Parsed<T> = Result<T, Stop>;

#[derive(Debug, Clone)]
pub(super) struct Cursor<'a> {
    chars: &'a [char],
    pub(super) position: usize,
    pub(super) escape: char,
    lines: Rc<OnceCell<HashMap<String, Vec<usize>>>>,
}

pub(super) const fn is_blank(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

pub(super) const fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n')
}

impl<'a> Cursor<'a> {
    pub(super) fn new(chars: &'a [char]) -> Self {
        Self {
            chars,
            position: 0,
            escape: '\\',
            lines: Rc::default(),
        }
    }

    pub(super) fn at(&self, position: usize) -> Self {
        Self {
            chars: self.chars,
            position,
            escape: self.escape,
            lines: Rc::clone(&self.lines),
        }
    }

    pub(super) fn line_from(&self, start: usize, text: &str) -> Option<usize> {
        let lines = self.lines.get_or_init(|| {
            let mut lines: HashMap<String, Vec<usize>> = HashMap::new();
            let mut start = 0;
            while start <= self.chars.len() {
                let end = self.line_end(start);
                lines
                    .entry(self.raw_text(start, end))
                    .or_default()
                    .push(start);
                start = end + 1;
            }
            lines
        });
        let starts = lines.get(text)?;
        let next = starts.partition_point(|known| *known < start);
        starts.get(next).copied()
    }

    pub(super) fn raw(&self, position: usize) -> Option<char> {
        self.chars.get(position).copied()
    }

    pub(super) const fn end(&self) -> usize {
        self.chars.len()
    }

    pub(super) fn skip_blanks_from(&self, mut position: usize) -> usize {
        while self.raw(position).is_some_and(is_blank) {
            position += 1;
        }
        position
    }

    pub(super) fn line_end(&self, mut position: usize) -> usize {
        while self
            .raw(position)
            .is_some_and(|character| character != '\n')
        {
            position += 1;
        }
        position
    }

    pub(super) fn raw_while(&self, from: usize, wanted: impl Fn(char) -> bool) -> String {
        self.chars
            .get(from..)
            .unwrap_or_default()
            .iter()
            .copied()
            .take_while(|&character| wanted(character))
            .collect()
    }

    pub(super) fn raw_text(&self, from: usize, to: usize) -> String {
        self.chars
            .get(from..to)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    fn follows_escape(&self, position: usize) -> bool {
        position
            .checked_sub(1)
            .is_some_and(|before| self.raw(before) == Some(self.escape))
    }

    pub(super) fn is_dangling(&self, position: usize) -> bool {
        self.raw(position) == Some(self.escape)
            && self.raw(position + 1) == Some('\n')
            && self.follows_escape(position)
    }

    fn after_continuation(&self, position: usize) -> Option<usize> {
        if self.raw(position) != Some(self.escape) || self.follows_escape(position) {
            return None;
        }
        let newline = self.skip_blanks_from(position + 1);
        if self.raw(newline) != Some('\n') {
            return None;
        }
        let mut start = newline + 1;
        loop {
            let first = self.skip_blanks_from(start);
            match self.raw(first) {
                Some('\n') if first == start => start += 1,
                Some('#') => {
                    let end = self.line_end(first);
                    if self.raw(end).is_none() {
                        return Some(start);
                    }
                    start = end + 1;
                }
                _ => return Some(start),
            }
        }
    }

    pub(super) fn settled(&self, mut position: usize) -> usize {
        while let Some(next) = self.after_continuation(position) {
            position = next;
        }
        position
    }

    pub(super) fn here(&self) -> usize {
        self.settled(self.position)
    }

    pub(super) fn stop<T>(&self) -> Parsed<T> {
        let here = self.here();
        Err(Stop(here + usize::from(self.is_dangling(here + 1))))
    }

    pub(super) fn past_escape(&self, position: usize) -> usize {
        if self.raw(position) == Some(self.escape) {
            self.skip_blanks_from(position + 1)
        } else {
            position
        }
    }

    pub(super) fn peek(&self) -> Option<char> {
        self.raw(self.here())
    }

    pub(super) fn next(&mut self) -> Option<char> {
        let position = self.here();
        let character = self.raw(position)?;
        self.position = position + 1;
        Some(character)
    }

    pub(super) fn eat(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            let _ = self.next();
        }
        found
    }

    pub(super) fn eat_text(&mut self, wanted: &str) -> bool {
        self.eat_matching(wanted, |left, right| left == right)
    }

    pub(super) fn eat_text_any_case(&mut self, wanted: &str) -> bool {
        self.eat_matching(wanted, |left, right| left.eq_ignore_ascii_case(&right))
    }

    fn eat_matching(&mut self, wanted: &str, same: fn(char, char) -> bool) -> bool {
        let start = self.position;
        let first = self.here();
        self.position = first;
        for character in wanted.chars() {
            if !self
                .raw(self.position)
                .is_some_and(|found| same(found, character))
            {
                self.position = start;
                return false;
            }
            self.position += 1;
        }
        true
    }

    pub(super) fn eat_raw(&mut self, wanted: &str) -> bool {
        let end = self.position + wanted.chars().count();
        let found = self.raw_text(self.position, end) == wanted;
        if found {
            self.position = end;
        }
        found
    }

    pub(super) fn digits(&mut self) -> String {
        let digits = self.raw_while(self.position, |character| character.is_ascii_digit());
        self.position += digits.len();
        digits
    }

    pub(super) fn take_folded(&mut self, wanted: impl Fn(char) -> bool) -> String {
        let mut text = String::new();
        loop {
            self.fold();
            let Some(character) = self
                .raw(self.position)
                .filter(|&character| wanted(character) && !self.is_dangling(self.position))
            else {
                return text;
            };
            text.push(character);
            self.position += 1;
        }
    }

    pub(super) fn fold(&mut self) {
        while self.continues() {
            self.position = self.skip_blanks_from(self.here());
        }
    }

    pub(super) fn continues(&self) -> bool {
        self.here() != self.position
    }

    pub(super) fn at_line_end(&self) -> bool {
        self.peek().is_none_or(|character| character == '\n')
    }

    pub(super) fn skip_blanks(&mut self) -> bool {
        let mut skipped = false;
        while self.peek().is_some_and(is_blank) {
            let _ = self.next();
            skipped = true;
        }
        if skipped {
            self.position = self.here();
        }
        skipped
    }

    pub(super) fn blanks(&mut self) -> Parsed<()> {
        if self.skip_blanks() {
            Ok(())
        } else {
            Err(Stop(self.here()))
        }
    }

    pub(super) fn take_while(&mut self, wanted: impl Fn(char) -> bool) -> String {
        let mut text = String::new();
        while let Some(character) = self.peek().filter(|&character| wanted(character)) {
            if self.is_dangling(self.here()) {
                break;
            }
            text.push(character);
            let _ = self.next();
        }
        text
    }

    pub(super) fn rest_of_line(&mut self) -> Parsed<String> {
        let text = self.take_while(|character| character != '\n');
        let end = self.here();
        if self.is_dangling(end) {
            return Err(Stop(end + 1));
        }
        Ok(text)
    }

    fn push_folded(&mut self, text: &mut String) {
        while let Some(character) = self.peek().filter(|&character| character != '\n') {
            let here = self.here();
            if self.is_dangling(here) {
                return;
            }
            if here != self.position && is_blank(character) {
                text.push(' ');
                let _ = self.skip_blanks();
                continue;
            }
            text.push(character);
            self.position = here + 1;
        }
    }

    pub(super) fn joined_line(&mut self) -> Parsed<String> {
        let mut joined = false;
        let mut text = String::new();
        loop {
            self.push_folded(&mut text);
            if !self.is_dangling(self.here()) {
                break;
            }
            joined = true;
            self.position = self.here() + 2;
            while self.raw(self.position) == Some('\n') {
                self.position += 1;
            }
        }
        if joined { self.stop() } else { Ok(text) }
    }
}
