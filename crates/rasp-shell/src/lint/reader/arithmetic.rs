use super::word::Word;
use super::{Fail, Reader, Res, Text, is_name, is_name_start};
use crate::lexer::MASK;

const OPERATORS: [&str; 27] = [
    "<<=", ">>=", "**", "&&", "||", "<<", ">>", "<=", ">=", "==", "!=", "+=", "-=", "*=", "/=",
    "%=", "&=", "^=", "|=", "+", "-", "*", "/", "%", "&", "^", "|",
];
const COMPARISONS: [&str; 3] = ["<", ">", "="];
const TEST_OPERATORS: [&str; 6] = ["-lt", "-gt", "-le", "-ge", "-eq", "-ne"];

fn named(target: &[char]) -> bool {
    let mut open = 0_usize;
    let start = target
        .iter()
        .rposition(|c| {
            match c {
                ']' => open += 1,
                '[' => open = open.saturating_sub(1),
                _ if open > 0 || is_name(*c) => {}
                _ => return true,
            }
            false
        })
        .map_or(0, |at| at + 1);
    let before = start.checked_sub(1).and_then(|at| target.get(at));
    before.is_none_or(|c| matches!(c, '(' | '=' | ',' | '?' | ':'))
        && target.get(start).is_some_and(|c| is_name_start(*c))
}

const fn is_cased(c: char) -> bool {
    c.is_lowercase() || c.is_uppercase()
}

fn is_literal(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '#' | '.')
}

impl Reader {
    pub(super) fn arithmetic_or_subshell(&mut self) -> Res<()> {
        let start = self.at;
        self.either(2, 1105, |reader| reader.within(start, Self::subshell))
    }

    pub(super) fn arithmetic_or_commands(&mut self) -> Res<()> {
        let start = self.at;
        self.either(3, 1102, |reader| {
            reader.within(start, |reader| {
                reader.at += 2;
                reader.commands_until_paren()
            })
        })
    }

    fn arithmetic_body(&mut self, skip: usize) -> Res<()> {
        self.at += skip;
        self.arithmetic_sequence()?;
        if self.eat("))") {
            return Ok(());
        }
        let ahead = usize::from(skip == 3 && self.sees(")"));
        Err(self.fail_at(self.at + ahead))
    }

    fn either(
        &mut self,
        skip: usize,
        code: u16,
        commands: impl FnOnce(&mut Self) -> Res<()>,
    ) -> Res<()> {
        let start = self.at;
        let offset = self.offset(start);
        let mut notes = Vec::new();
        let known = self.commands_at.get(&offset).copied();
        let first = known.map_or_else(
            || {
                self.attempt(|reader| {
                    let before = reader.notes.len();
                    let read = reader.within(start, |reader| {
                        reader.within(start, |reader| reader.arithmetic_body(skip))
                    });
                    if read.is_err() {
                        let tail = reader.notes.split_off(before.min(reader.notes.len()));
                        let (reopened, rest) = tail
                            .into_iter()
                            .partition(|note| matches!(note.code, 1078 | 1079));
                        notes = reopened;
                        reader.notes.extend::<Vec<_>>(rest);
                    }
                    read
                })
            },
            Err,
        );
        let Err(fail) = first else {
            return Ok(());
        };
        _ = self.commands_at.insert(offset, fail);
        if self.attempt(commands).is_err() {
            self.notes.extend(notes);
            return Err(fail);
        }
        self.open.push(offset);
        self.plain_mark(start + skip - 2);
        self.note_at(code, start);
        Ok(())
    }

    pub(super) fn quoted_arithmetic(&mut self, word: Word) {
        let quoted = matches!(
            self.slice(word.start, word.stop),
            ['"', .., '"'] | ['\'', .., '\'']
        );
        if !quoted {
            return;
        }
        self.arithmetic_notes(word.start + 1, word.stop - 1);
    }

    pub(super) fn sum_word(&mut self, word: Word) {
        let plain = self.bare(word.start, word.stop);
        let quoted = matches!(
            self.slice(word.start, word.stop),
            ['"', .., '"'] | ['\'', .., '\'']
        );
        let dotted = plain.iter().any(|at| self.char_at(*at) == Some('.'));
        let sum = self.is_sum(word) && !dotted && (plain.is_empty() || !quoted);
        if !sum {
            self.repairs.force();
            for at in plain {
                self.fill(at, at + 1, MASK);
            }
            return;
        }
        let whole = self.slice(word.start, word.stop).to_vec();
        for at in plain {
            if self.char_at(at) == Some('#') && !self.char_at(at - 1).is_some_and(is_name) {
                self.repairs.force();
                self.fill(at, at + 1, '0');
            }
            let near = |back: usize| {
                (at - word.start)
                    .checked_sub(back)
                    .and_then(|at| whole.get(at))
            };
            let sign = |c: &char| "+-*/%&|^<>!=".contains(*c);
            if self.char_at(at) != Some('=') || self.char_at(at + 1) == Some('=') {
                continue;
            }
            let shift = usize::from(near(1).is_some_and(sign));
            if near(1) == Some(&'=') {
                continue;
            }
            let target = whole.get(..at - word.start - shift).unwrap_or_default();
            if named(target) {
                continue;
            }
            self.fill(at, at + 1, if shift == 0 { '+' } else { '~' });
        }
    }

    pub(super) fn key(&mut self, name: &str, start: usize, stop: usize) {
        if self.maps.contains(name) {
            if !self.is_sum(Word { start, stop }) {
                self.repairs.force();
                self.mask_bare(start, stop);
                self.mask(start, stop, |c| c == '\n');
            }
            return;
        }
        let after = std::mem::replace(&mut self.at, start);
        let gap = self.rest().iter().take_while(|c| c.is_whitespace()).count();
        let read = self.within(start, |reader| {
            reader.attempt(|reader| {
                reader.arithmetic_sequence()?;
                Ok(reader.at)
            })
        });
        self.at = after;
        match read {
            Err(fail) if fail.at > self.offset(start + gap) => {
                let fail = Fail {
                    outer: None,
                    ..fail
                };
                self.broken_key = self.broken_key.or(Some(fail));
            }
            Ok(read) if read < stop => {
                self.repairs.force();
                self.blank(read, stop);
            }
            Err(_) if !matches!(self.slice(start, stop), ['*' | '@' | '-']) => {
                self.repairs.force();
                self.mask_with(start, stop, MASK);
            }
            _ => self.mask_index(start, stop),
        }
    }

    pub(super) fn expanded_key(&mut self, start: usize, stop: usize) {
        let whole = self.slice(start, stop);
        if !matches!(whole, [] | ['*' | '@' | '-']) && !self.is_sum(Word { start, stop }) {
            self.repairs.force();
            let bare = self.bare(start, stop);
            for at in &bare {
                let named = bare.binary_search(&(at - 1)).is_err()
                    && is_name(self.char_at(at - 1).unwrap_or(' '));
                let fill = match self.char_at(*at) {
                    Some('\n') => continue,
                    Some(c) if named && at + 1 < stop && !is_name(c) => '+',
                    _ => '0',
                };
                self.fill(*at, at + 1, fill);
            }
        }
    }

    fn mask_bare(&mut self, start: usize, stop: usize) {
        for at in self.bare(start, stop) {
            if self.char_at(at) != Some('\n') {
                self.fill(at, at + 1, MASK);
            }
        }
    }

    pub(super) fn bare(&mut self, start: usize, stop: usize) -> Vec<usize> {
        let mut bare = Vec::new();
        if self.reads_again {
            return bare;
        }
        self.reads_again = true;
        let outer = std::mem::replace(&mut self.at, start);
        _ = self.attempt(|reader| {
            while reader.at < stop
                && let Some(c) = reader.peek()
            {
                if matches!(c, '\'' | '"' | '`' | '$' | '\\') {
                    _ = reader.part(c)?;
                } else {
                    bare.push(reader.at);
                    reader.at += 1;
                }
            }
            Err::<(), _>(reader.fail())
        });
        self.at = outer;
        self.reads_again = false;
        bare
    }

    pub(super) fn is_sum(&mut self, word: Word) -> bool {
        let place = (self.offset(word.start), self.offset(word.stop));
        if let Some(sum) = self.sums.get(&place) {
            return *sum;
        }
        let sum = self.apart(word.start, word.stop, |reader| {
            let mut whole = false;
            _ = reader.attempt(|reader| {
                reader.arithmetic_sequence()?;
                whole = reader.peek().is_none();
                Err::<(), _>(reader.fail())
            });
            whole
        });
        _ = self.sums.insert(place, sum);
        sum
    }

    pub(super) fn arithmetic_notes(&mut self, start: usize, stop: usize) {
        self.apart(start, stop, |reader| {
            _ = reader.attempt(|reader| {
                reader.arithmetic_sequence()?;
                Err::<(), _>(reader.fail())
            });
        });
    }

    fn apart<T>(&mut self, start: usize, stop: usize, read: impl FnOnce(&mut Self) -> T) -> T {
        let inner = Text {
            chars: self.slice(start, stop).to_vec(),
            offsets: (start..=stop).map(|at| self.offset(at)).collect(),
        };
        let outer = std::mem::replace(&mut self.text, inner);
        let at = std::mem::take(&mut self.at);
        let read = read(self);
        self.text = outer;
        self.at = at;
        read
    }

    pub(super) fn arithmetic_space(&mut self) -> Res<()> {
        while self.space() || self.newline()? {}
        Ok(())
    }

    pub(super) fn arithmetic_sequence(&mut self) -> Res<()> {
        self.arithmetic_space()?;
        if matches!(self.peek(), Some(')' | ']' | ';')) {
            return Ok(());
        }
        loop {
            self.expression()?;
            if !self.eat(",") {
                return Ok(());
            }
            self.arithmetic_space()?;
        }
    }

    fn expression(&mut self) -> Res<()> {
        self.deeper(|reader| {
            loop {
                reader.unary()?;
                reader.arithmetic_space()?;
                if reader.eat("?") {
                    reader.arithmetic_space()?;
                    reader.expression()?;
                    if !reader.eat(":") {
                        return Err(reader.fail());
                    }
                    reader.arithmetic_space()?;
                    return reader.expression();
                }
                if !reader.operator_sign() {
                    return Ok(());
                }
                let after = reader.at;
                reader.arithmetic_space()?;
                let glued = reader.at == after;
                if glued && matches!(reader.peek(), Some('|' | '&' | '<' | '>')) {
                    return Err(reader.fail_at(reader.at + 1));
                }
            }
        })
    }

    fn operator_sign(&mut self) -> bool {
        let test = TEST_OPERATORS.iter().any(|op| self.sees(op));
        if test && matches!(self.look(3), Some(' ' | '\t')) {
            self.note_at(1106, self.at);
        }
        OPERATORS.iter().chain(&COMPARISONS).any(|op| self.eat(op))
    }

    fn unary(&mut self) -> Res<()> {
        while matches!(self.peek(), Some('!' | '~')) {
            self.at += 1;
            self.arithmetic_space()?;
        }
        if self.eat("++") || self.eat("--") {
            self.arithmetic_space()?;
        } else if matches!(self.peek(), Some('+' | '-')) {
            self.at += 1;
            self.arithmetic_space()?;
            if self.eat("~") {
                self.arithmetic_space()?;
            }
        }
        self.operand()?;
        self.arithmetic_space()?;
        _ = self.eat("++") || self.eat("--");
        Ok(())
    }

    fn operand(&mut self) -> Res<()> {
        if self.eat("(") {
            self.arithmetic_space()?;
            if self.eat(")") {
                return Ok(());
            }
            self.expression()?;
            while self.eat(",") {
                self.arithmetic_space()?;
                self.expression()?;
            }
            return if self.eat(")") {
                Ok(())
            } else {
                Err(self.fail())
            };
        }
        if self.peek().is_some_and(|c| is_name_start(c) || is_cased(c)) {
            _ = self.eat_while(|c| is_name(c) || is_cased(c));
            while self.eat("[") {
                let notes = self.notes.len();
                self.arithmetic_sequence()?;
                self.forget(notes, &[1106]);
                if !self.eat("]") {
                    return Err(self.fail());
                }
            }
            return Ok(());
        }
        let start = self.at;
        while let Some(c) = self.peek() {
            match c {
                '\'' | '"' | '`' | '$' | '\\' => {
                    _ = self.part(c)?;
                }
                '{' if self.attempt(Self::brace_expansion).is_ok() => {}
                '{' => {
                    let inside = self.rest().iter().skip(1);
                    let inside = inside.take_while(|c| is_literal(**c)).count();
                    let fail = self.fail_at(self.at + 2 + inside);
                    self.broken_word = Some((self.offset(self.at), fail));
                    break;
                }
                _ if is_literal(c) => self.at += 1,
                _ => break,
            }
        }
        if self.at == start {
            return Err(match self.peek() {
                Some('<' | '>') => self.fail_at(start),
                _ => self.fail(),
            });
        }
        if self.char_at(start) == Some('#') {
            for at in self.bare(start, self.at) {
                self.fill(at, at + 1, '0');
            }
        }
        self.mask(start, self.at, |c| c == '.');
        Ok(())
    }
}
