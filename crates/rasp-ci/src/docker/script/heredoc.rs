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
        self.heredocs.push(Pending {
            delimiter: raw,
            indented,
            quoted: !word.plain,
        });
        Ok(())
    }

    pub(super) const fn finish_heredocs(&self) -> Step<()> {
        if self.heredocs.is_empty() {
            Ok(())
        } else {
            Err(Halt::Fatal)
        }
    }

    pub(super) fn read_heredocs(&mut self) -> Step<()> {
        for pending in std::mem::take(&mut self.heredocs) {
            self.read_heredoc(&pending)?;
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
        let body = self.chars.get(start..end).unwrap_or_default();
        let mut inner = Reader::new(body, self.depth);
        inner.expansions()?;
        self.commands.extend(inner.commands);
        self.piped |= inner.piped;
        Ok(())
    }
}
