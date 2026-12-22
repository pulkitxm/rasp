use std::collections::BTreeSet;

use super::command::SWALLOWED;
use super::word::{QUOTES_DOUBLE, ends_word};
use super::{Fail, Reader, Res, Text, is_name, is_space};

pub(super) struct Heredoc {
    op: usize,
    outer: Option<usize>,
    strip: bool,
    quoted: bool,
    token: Vec<char>,
    start: usize,
    stop: usize,
}

enum Line {
    Text,
    Ends,
    Close(u16, usize),
}

fn unescaped(text: &[char]) -> Vec<char> {
    text.iter().copied().filter(|c| *c != '\\').collect()
}

fn classify(line: &[char], doc: &Heredoc) -> Line {
    let tabs = if doc.strip {
        line.iter().take_while(|c| **c == '\t').count()
    } else {
        0
    };
    if line.get(tabs..) == Some(doc.token.as_slice()) {
        return Line::Ends;
    }
    let indent = line.iter().take_while(|c| is_space(**c)).count();
    let Some(rest) = line
        .get(indent..)
        .and_then(|rest| rest.strip_prefix(doc.token.as_slice()))
    else {
        return Line::Text;
    };
    let after = line.len() - rest.len();
    let gap = rest.iter().take_while(|c| is_space(**c)).count();
    match rest.get(gap) {
        None if indent > tabs => Line::Close(if doc.strip { 1040 } else { 1039 }, 0),
        None if gap > 0 => Line::Close(1118, after),
        None => Line::Ends,
        Some(')') => Line::Close(1119, after + gap),
        Some('#') => Line::Close(1120, after + gap),
        Some(';' | '&' | '|' | '>') => Line::Close(1121, after + gap),
        Some(_) if gap > 0 => Line::Close(1122, after + gap),
        Some(_) => Line::Text,
    }
}

fn contains(text: &[char], token: &[char]) -> bool {
    token.is_empty() || text.windows(token.len()).any(|window| window == token)
}

fn contains_any_case(text: &[char], token: &[char]) -> bool {
    !token.is_empty()
        && text.windows(token.len()).any(|window| {
            window
                .iter()
                .zip(token)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
}

impl Heredoc {
    pub(super) const fn context(&self) -> (usize, Option<usize>) {
        (self.op, self.outer)
    }
}

impl Reader {
    pub(super) fn heredoc(&mut self, op: usize) -> Res<()> {
        self.at += 2;
        if self.peek() == Some('(') {
            self.note_at(1038, op);
            return Err(self.fail());
        }
        let strip = self.eat("-");
        self.space_on_line()?;
        if self.comment() {
            return Err(self.fail());
        }
        let start = self.at;
        let (backquotes, notes) = (self.backquotes.len(), self.notes.len());
        let read = self.word();
        self.backquotes.truncate(backquotes);
        self.notes.truncate(notes);
        let word = read.map_err(|fail| Fail {
            at: fail.at,
            ..self.fail()
        })?;
        if word.is_empty() {
            return Err(self.fail());
        }
        let returned = self.peek() == Some('\r');
        let raw = self.slice(start, self.at + usize::from(returned));
        let whole = match raw {
            [open @ ('\'' | '"'), inner @ .., close] if open == close && !inner.contains(open) => {
                Some(inner.to_vec())
            }
            _ => None,
        };
        let quoted = whole.is_some() || raw.contains(&'\\');
        let token = whole.unwrap_or_else(|| unescaped(raw));
        if !quoted && token.contains(&'$') {
            self.mask(start, self.at, |c| !is_name(c));
        }
        self.heredocs.push(Heredoc {
            op: self.offset(op),
            outer: self.open.iter().rev().nth(1).copied(),
            strip,
            quoted,
            token,
            start: self.offset(start),
            stop: self.offset(self.at + usize::from(returned)),
        });
        Ok(())
    }

    pub(super) fn heredoc_bodies(&mut self) -> Res<()> {
        for doc in std::mem::take(&mut self.heredocs) {
            self.heredoc_body(&doc)?;
        }
        Ok(())
    }

    fn heredoc_body(&mut self, doc: &Heredoc) -> Res<()> {
        let start = self.at;
        let mut close = false;
        while !self.done() {
            let line = self.at;
            let length = self.rest().iter().take_while(|c| **c != '\n').count();
            let stop = line + length;
            let kind = classify(self.slice(line, stop), doc);
            self.at = (stop + 1).min(self.end_at());
            match kind {
                Line::Text => {}
                Line::Ends => {
                    if !doc.quoted && doc.token.contains(&'$') {
                        self.mask(line, stop, |c| !is_name(c) && c != '\t');
                    }
                    return self.expansions(doc, start, line);
                }
                Line::Close(code, at) => {
                    self.note_at(code, line + at);
                    if code == 1118 {
                        self.end_line(line + at);
                        return self.expansions(doc, start, line);
                    }
                    close = true;
                }
            }
        }
        if doc.token.is_empty() && self.at == start {
            return self.expansions(doc, start, self.at);
        }
        if !close {
            self.missing_token(doc, start);
        }
        let keyword = self.keyword_before(start);
        let keyword = keyword.filter(|at| self.offset(*at) > doc.stop);
        if let Some(at) = keyword {
            self.note_at(1010, at);
        }
        if start == self.at {
            let own = keyword.map(|at| self.offset(at));
            let inner = own.filter(|at| self.open.last() == Some(at));
            let start = inner.and_then(|_| self.open.pop());
            let fail = self.fail();
            self.open.extend(start);
            return Err(fail);
        }
        Err(Fail {
            at: self.offset(self.at),
            inner: Some(doc.op),
            outer: doc.outer,
        })
    }

    fn keyword_before(&self, line: usize) -> Option<usize> {
        let stop = line
            .checked_sub(1)
            .filter(|at| self.char_at(*at) == Some('\n'))?;
        let before = self.slice(0, stop);
        let start = stop - before.iter().rev().take_while(|c| !ends_word(**c)).count();
        let word = self.slice(start, stop).iter();
        let word: String = word.collect();
        SWALLOWED.contains(&word.as_str()).then_some(start)
    }

    fn missing_token(&mut self, doc: &Heredoc, start: usize) {
        let body = self.slice(start, self.end_at());
        let code = if contains(body, &doc.token) {
            1041
        } else if contains_any_case(body, &doc.token) {
            1043
        } else {
            1044
        };
        let close: BTreeSet<String> = body
            .split(|c| *c == '\n')
            .filter(|line| code == 1041 && *line != doc.token && contains(line, &doc.token))
            .map(|line| line.iter().collect())
            .collect();
        self.note_offsets(code, doc.start, doc.stop);
        for line in close {
            self.note_offsets(1042, doc.start, doc.stop);
            if let Some(note) = self.notes.last_mut() {
                note.message = format!("This line has the end token next to other text: `{line}`.");
            }
        }
    }

    fn expansions(&mut self, doc: &Heredoc, start: usize, stop: usize) -> Res<()> {
        if doc.quoted
            || !self
                .slice(start, stop)
                .iter()
                .any(|c| matches!(c, '$' | '`' | '\r') || QUOTES_DOUBLE.contains(c))
        {
            return Ok(());
        }
        let offsets = (start..=stop).map(|at| self.offset(at)).collect();
        let body = Text {
            chars: self.slice(start, stop).to_vec(),
            offsets,
        };
        let text = std::mem::replace(&mut self.text, body);
        let at = std::mem::take(&mut self.at);
        let read = self.within_offset(doc.op, |reader| {
            while let Some(c) = reader.peek() {
                match c {
                    '\\' => reader.quoted_escape(),
                    '$' => reader.dollar(true)?,
                    '`' => reader.backquotes(false)?,
                    _ => {
                        if QUOTES_DOUBLE.contains(&c) {
                            reader.note_at(1111, reader.at);
                        }
                        reader.at += 1;
                    }
                }
            }
            Ok(())
        });
        self.text = text;
        self.at = at;
        read
    }
}
