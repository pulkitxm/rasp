#[derive(Debug, Clone, Copy)]
pub(crate) struct Position {
    pub(crate) offset: usize,
    pub(crate) line: usize,
    pub(crate) column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookahead {
    Unread,
    End,
    Char(char),
}

#[derive(Debug)]
pub(crate) struct Scanner<'a> {
    pub(crate) source: &'a str,
    read: usize,
    line: usize,
    column: usize,
    last_line_length: usize,
    last_char_length: usize,
    ahead: Lookahead,
    nul: Option<Position>,
}

impl<'a> Scanner<'a> {
    pub(crate) const fn new(source: &'a str) -> Self {
        Self {
            source,
            read: 0,
            line: 1,
            column: 0,
            last_line_length: 0,
            last_char_length: 0,
            ahead: Lookahead::Unread,
            nul: None,
        }
    }

    fn read_char(&mut self) -> Lookahead {
        let Some(c) = self.source.get(self.read..).and_then(|s| s.chars().next()) else {
            if self.last_char_length > 0 {
                self.column += 1;
            }
            self.last_char_length = 0;
            return Lookahead::End;
        };
        self.read += c.len_utf8();
        self.last_char_length = c.len_utf8();
        self.column += 1;
        if c == '\0' {
            self.nul = Some(self.position());
        } else if c == '\n' {
            self.line += 1;
            self.last_line_length = self.column;
            self.column = 0;
        }
        Lookahead::Char(c)
    }

    pub(crate) fn peek(&mut self) -> Option<char> {
        if self.ahead == Lookahead::Unread {
            self.ahead = self.read_char();
            if self.ahead == Lookahead::Char('\u{feff}') {
                self.ahead = self.read_char();
            }
        }
        match self.ahead {
            Lookahead::Char(c) => Some(c),
            Lookahead::Unread | Lookahead::End => None,
        }
    }

    pub(crate) fn next(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.ahead = self.read_char();
        }
        c
    }

    pub(crate) const fn position(&self) -> Position {
        let (line, column) = if self.column > 0 {
            (self.line, self.column)
        } else if self.last_line_length > 0 {
            (self.line - 1, self.last_line_length)
        } else {
            (1, 1)
        };
        Position {
            offset: self.read.saturating_sub(self.last_char_length),
            line,
            column,
        }
    }

    pub(crate) const fn take_nul(&mut self) -> Option<Position> {
        self.nul.take()
    }
}
