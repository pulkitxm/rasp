#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stop(pub(super) usize);

pub(super) type Parsed<T> = Result<T, Stop>;

#[derive(Debug, Clone)]
pub(super) struct Cursor<'a> {
    chars: &'a [char],
    pub(super) position: usize,
    pub(super) escape: char,
}

pub(super) const fn is_blank(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

pub(super) const fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n')
}

impl<'a> Cursor<'a> {
    pub(super) const fn new(chars: &'a [char]) -> Self {
        Self {
            chars,
            position: 0,
            escape: '\\',
        }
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

    pub(super) fn raw_text(&self, from: usize, to: usize) -> String {
        self.chars
            .get(from..to)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    fn after_continuation(&self, position: usize) -> Option<usize> {
        if self.raw(position) != Some(self.escape) {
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
                        return Some(end);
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
        Err(Stop(self.here()))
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
        for character in wanted.chars() {
            if !self.next().is_some_and(|found| same(found, character)) {
                self.position = start;
                return false;
            }
        }
        true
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
        skipped
    }

    pub(super) fn blanks(&mut self) -> Parsed<()> {
        if self.skip_blanks() {
            Ok(())
        } else {
            self.stop()
        }
    }

    pub(super) fn take_while(&mut self, wanted: impl Fn(char) -> bool) -> String {
        let mut text = String::new();
        while let Some(character) = self.peek().filter(|&character| wanted(character)) {
            text.push(character);
            let _ = self.next();
        }
        text
    }

    pub(super) fn rest_of_line(&mut self) -> String {
        self.take_while(|character| character != '\n')
    }
}
