use super::super::flow::has_braces;
use super::word::{ACUTE, QUOTES_DOUBLE, QUOTES_SINGLE, Word};
use super::{End, Reader, Res, Text, UNREAD};

impl Reader {
    pub(super) fn single_quotes(&mut self) -> Res<()> {
        let start = self.at;
        self.at += 1;
        loop {
            let Some(c) = self.peek() else {
                return self.within(start, |reader| Err(reader.fail()));
            };
            if c == '\'' {
                break;
            }
            if QUOTES_SINGLE.contains(&c) {
                self.note_at(1112, self.at);
            }
            self.at += 1;
        }
        let close = self.at;
        self.at += 1;
        let last = close
            .checked_sub(1)
            .filter(|last| *last > start)
            .and_then(|last| self.char_at(last));
        if last == Some('\\') {
            self.note_at(1003, close - 1);
        } else if last.is_some_and(char::is_alphabetic)
            && self.peek().is_some_and(char::is_alphabetic)
        {
            self.note_at(1011, close);
        } else {
            let broken = self.slice(start, close).contains(&'\n');
            self.reopened(start, close, broken, &['\'']);
        }
        Ok(())
    }

    fn dollar_at_end(&mut self, open: usize) {
        let after = if self.look(1) == Some('"') { 2 } else { 1 };
        let continues = self
            .look(after)
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '@' | '?' | '!' | '#'));
        let dollar = self.at - 1;
        if continues && self.char_at(dollar) == Some('$') && dollar > open {
            let dollars = self
                .slice(open, self.at)
                .iter()
                .rev()
                .take_while(|c| **c == '$')
                .count();
            let escaped = self.char_at(self.at - dollars - 1) == Some('\\');
            if dollars % 2 == 1 && !escaped {
                self.note(1135, dollar, self.at);
            }
        }
    }

    fn reopened(&mut self, open: usize, close: usize, broken: bool, next: &[char]) {
        let suspicious = self
            .char_at(close + 1)
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '%') || next.contains(&c));
        if suspicious && broken && self.char_at(open + 1) != Some('\n') {
            self.note_at(1078, open);
            self.note_at(1079, close);
        }
    }

    pub(super) fn escaped_quotes(&mut self) -> Res<()> {
        self.at += 2;
        while let Some(c) = self.peek() {
            self.at += match c {
                '\'' => {
                    self.at += 1;
                    return Ok(());
                }
                '\\' => 2,
                _ => 1,
            };
        }
        self.at = self.end_at();
        Err(self.fail())
    }

    pub(super) fn quoted_escape(&mut self) {
        if self.look(1) == Some('\r') {
            self.note_at(1017, self.at + 1);
        }
        self.at += 2;
    }

    pub(super) fn double_quotes(&mut self) -> Res<()> {
        let start = self.at;
        self.within(start, |reader| reader.quoted_text(start))
    }

    pub(super) fn quoted_text(&mut self, start: usize) -> Res<()> {
        self.at += 1;
        let mut broken = false;
        while let Some(c) = self.peek() {
            match c {
                '"' => {
                    self.dollar_at_end(start);
                    self.reopened(start, self.at, broken, &['"', '$']);
                    self.at += 1;
                    return Ok(());
                }
                '\\' => self.quoted_escape(),
                '$' => self.dollar(true)?,
                '`' => self.backquotes(true)?,
                _ => {
                    broken |= c == '\n';
                    if QUOTES_DOUBLE.contains(&c) {
                        self.note_at(1111, self.at);
                    }
                    self.at += 1;
                }
            }
        }
        self.at = self.end_at();
        Err(self.fail())
    }

    pub(super) fn backquotes(&mut self, quoted: bool) -> Res<()> {
        let start = self.at;
        let mut inner = Text {
            chars: Vec::new(),
            offsets: Vec::new(),
        };
        self.accent(start);
        let mut at = start + 1;
        let mut broken = false;
        loop {
            let Some(c) = self.char_at(at) else {
                self.at = self.end_at();
                return self.within(start, |reader| Err(reader.fail()));
            };
            if matches!(c, '`' | ACUTE) {
                break;
            }
            let next = self.char_at(at + 1).filter(|_| c == '\\');
            broken |= c == '\n';
            let escaped = next
                .is_some_and(|next| matches!(next, '$' | '`' | '\\') || (quoted && next == '"'));
            let from = if escaped { at + 1 } else { at };
            inner.chars.extend(self.char_at(from));
            inner.offsets.push(self.offset(from));
            at = from + 1;
            if !escaped && next.is_some() {
                inner.chars.extend(next);
                inner.offsets.push(self.offset(at));
                at += 1;
            }
        }
        inner.offsets.push(self.offset(at));
        self.accent(at);
        self.straighten(start, 0);
        self.straighten(at, 1);
        self.backquotes
            .push((self.offset(start + 1), self.offset(at), quoted));
        let notes = self.notes.len();
        self.within(start, |reader| {
            match reader.inner_script(inner) {
                End::Broken => {
                    reader.repairs.force();
                    reader.blank(start + 1, at);
                    reader.forget(notes, &[2296]);
                }
                End::Stopped(end) => {
                    let rest = (start + 1..at).find(|at| reader.offset(*at) >= end);
                    reader.repairs.force();
                    reader.blank(rest.unwrap_or(at), at);
                }
                End::Whole => {}
            }
            Ok(())
        })?;
        self.at = at + 1;
        self.spans(start);
        self.reopened(start, at, broken, &[]);
        Ok(())
    }

    pub(super) fn trap(&mut self, word: Word) {
        let Some(chars) = self.literal(word) else {
            return;
        };
        let mut line = word.start;
        let mut column = 0;
        let mut offsets = Vec::with_capacity(chars.len() + 1);
        for c in &chars {
            offsets.push(self.offset(line + column));
            column += 1;
            if *c == '\n' {
                line += self
                    .slice(line, word.stop)
                    .iter()
                    .take_while(|c| **c != '\n')
                    .count()
                    + 1;
                column = 0;
            }
        }
        offsets.push(self.offset(line + column));
        if !chars.starts_with(&['-']) {
            let notes = self.notes.len();
            _ = self.inner_script(Text { chars, offsets });
            self.forget(notes, &[2296]);
        }
    }

    fn literal(&self, word: Word) -> Option<Vec<char>> {
        let mut out = Vec::new();
        let mut quote = None;
        let mut decodes = false;
        let mut chars = self.slice(word.start, word.stop).iter().copied().peekable();
        while let Some(c) = chars.next() {
            match (quote, c) {
                (Some(open), _) if open == c => (quote, decodes) = (None, false),
                (_, '\\') if decodes => return None,
                (None, '\'' | '"') => quote = Some(c),
                (Some('\''), _) => out.push(c),
                (_, '$') if quote.is_none() && chars.peek() == Some(&'\'') => decodes = true,
                (_, '$' | '`') | (None, '*' | '?') => return None,
                (None, '@' | '!' | '+') if chars.peek() == Some(&'(') => return None,
                (None, '{') if has_braces(&format!("{{{}", String::from_iter(chars.clone()))) => {
                    return None;
                }
                (None, '[') if chars.clone().any(|c| c == ']') => return None,
                (_, '\\') => {
                    let next = chars.next()?;
                    let escaped = quote.is_none() || matches!(next, '$' | '`' | '"' | '\\');
                    if !escaped {
                        out.push(c);
                    }
                    out.push(next);
                }
                _ => out.push(c),
            }
        }
        Some(out)
    }

    fn inner_script(&mut self, text: Text) -> End {
        let outer = std::mem::replace(&mut self.text, text);
        let at = std::mem::take(&mut self.at);
        let heredocs = std::mem::take(&mut self.heredocs);
        let notes = self.notes.len();
        let end = match self.script(false) {
            Ok(()) if self.done() => End::Whole,
            Ok(()) => {
                self.leftover();
                End::Stopped(self.offset(self.at))
            }
            Err(fail) => {
                self.report(fail);
                self.forget(notes, &UNREAD);
                End::Broken
            }
        };
        self.text = outer;
        self.at = at;
        let inner = std::mem::replace(&mut self.heredocs, heredocs);
        if end != End::Broken {
            self.heredocs.extend(inner);
        }
        end
    }
}
