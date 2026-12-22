use super::word::QUOTES_DOUBLE;
use super::{Fail, Reader, Res, Text, is_space};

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
        Some(';' | '&' | '|' | '<' | '>') => Line::Close(1121, after + gap),
        Some(_) if gap > 0 => Line::Close(1122, after + gap),
        Some(_) => Line::Text,
    }
}

fn contains(text: &[char], token: &[char]) -> bool {
    !token.is_empty() && text.windows(token.len()).any(|window| window == token)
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
        _ = self.space();
        if self.comment() {
            return Err(self.fail());
        }
        let start = self.at;
        let (backquotes, notes) = (self.backquotes.len(), self.notes.len());
        if self.word()?.is_empty() {
            return Err(self.fail());
        }
        self.backquotes.truncate(backquotes);
        self.notes.truncate(notes);
        let raw = self.slice(start, self.at);
        let whole = match raw {
            [open @ ('\'' | '"'), inner @ .., close] if open == close && !inner.contains(open) => {
                Some(inner.to_vec())
            }
            _ => None,
        };
        let quoted = whole.is_some() || raw.contains(&'\\');
        let mut token = whole.unwrap_or_else(|| unescaped(raw));
        if self.line_ends_with_return() {
            token.push('\r');
        }
        self.heredocs.push(Heredoc {
            op: self.offset(op),
            outer: self.open.iter().rev().nth(1).copied(),
            strip,
            quoted,
            token,
            start,
            stop: self.at,
        });
        Ok(())
    }

    fn line_ends_with_return(&self) -> bool {
        self.rest()
            .split(|c| *c == '\n')
            .next()
            .is_some_and(|line| line.ends_with(&['\r']))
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
                Line::Ends => return self.expansions(doc, start, line),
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
        if doc.token.is_empty() && self.char_at(self.at.saturating_sub(1)) == Some('\n') {
            return self.expansions(doc, start, self.at);
        }
        if !close {
            self.missing_token(doc, start);
        }
        if start == self.at {
            return Err(self.fail());
        }
        Err(Fail {
            at: self.offset(self.at),
            inner: Some(doc.op),
            outer: doc.outer,
        })
    }

    fn missing_token(&mut self, doc: &Heredoc, start: usize) {
        let body = self.slice(start, self.end_at());
        let codes: &[u16] = if contains(body, &doc.token) {
            &[1041, 1042]
        } else if contains_any_case(body, &doc.token) {
            &[1043]
        } else {
            &[1044]
        };
        for code in codes {
            self.note(*code, doc.start, doc.stop);
        }
    }

    fn expansions(&mut self, doc: &Heredoc, start: usize, stop: usize) -> Res<()> {
        if doc.quoted
            || !self
                .slice(start, stop)
                .iter()
                .any(|c| matches!(c, '$' | '`') || QUOTES_DOUBLE.contains(c))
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
                    '\\' => reader.at += 2,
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
