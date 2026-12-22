use std::rc::Rc;

use super::{Halt, Reader, Step};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pending {
    delimiter: String,
    indented: bool,
    quoted: bool,
}

impl Reader<'_> {
    pub(super) fn open_heredoc(&mut self, indented: bool) -> Step<()> {
        let start = self.position;
        let word = self.word()?;
        let raw: String = self
            .chars
            .get(start..self.position)
            .unwrap_or_default()
            .iter()
            .filter(|character| !matches!(character, '"' | '\'' | '\\'))
            .collect();
        Rc::make_mut(&mut self.heredocs).push(Pending {
            delimiter: raw,
            indented,
            quoted: !word.plain,
        });
        Ok(())
    }

    pub(super) fn finish_heredocs(&self) -> Step<()> {
        if self.heredocs.is_empty() {
            Ok(())
        } else {
            Err(Halt::Fatal)
        }
    }

    pub(super) fn read_heredocs(&mut self) -> Step<()> {
        for pending in std::mem::take(&mut self.heredocs).iter() {
            self.read_heredoc(pending)?;
        }
        Ok(())
    }

    fn read_heredoc(&mut self, pending: &Pending) -> Step<()> {
        let start = self.position;
        loop {
            let line_start = self.position;
            while self.peek().is_some_and(|character| character != '\n') {
                self.advance(1);
            }
            let line: String = self
                .chars
                .get(line_start..self.position)
                .unwrap_or_default()
                .iter()
                .collect();
            let shown = if pending.indented {
                line.trim_start_matches('\t')
            } else {
                &line
            };
            if shown == pending.delimiter {
                return self.expand_heredoc(pending, start, line_start);
            }
            if self.peek().is_none() {
                return Err(Halt::Fatal);
            }
            self.advance(1);
        }
    }

    fn expand_heredoc(&mut self, pending: &Pending, start: usize, end: usize) -> Step<()> {
        if pending.quoted {
            return Ok(());
        }
        let chars = self.chars;
        let body = chars.get(start..end).unwrap_or_default();
        self.embedded((start, end), body, Reader::expansions)
    }
}
