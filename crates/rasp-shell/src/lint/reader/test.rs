use super::command::SWALLOWED;
use super::word::{Word, ends_word};
use super::{Reader, Res, is_space};

const COMMANDS: [&str; 24] = [
    "awk", "cat", "command", "cut", "echo", "egrep", "exec", "fgrep", "find", "grep", "head", "ls",
    "printf", "ps", "sed", "sort", "tail", "test", "tr", "uniq", "wc", "xargs", "[", "[[",
];

const fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2010}'..='\u{2015}')
}

impl Reader {
    pub(super) fn test(&mut self) -> Res<()> {
        let start = self.at;
        let double = self.sees("[[");
        self.at += if double { 2 } else { 1 };
        let after = self.at;
        let spaced = self.test_space(double)?;
        if !spaced {
            self.note(1035, start, after);
        }
        if self.peek() == Some(']') {
            if !spaced {
                return Err(self.fail_at(self.at + 1));
            }
        } else {
            self.command_in_test();
            self.alternatives(double)?;
            _ = self.test_space(double)?;
        }
        if self.peek() != Some(']') {
            return Err(self.fail_at(self.at));
        }
        let close = self.at;
        self.at += 1;
        if self.peek() == Some(']') {
            self.at += 1;
            if !double {
                self.note_at(1034, start);
            }
        } else if double {
            self.note_at(1033, close);
        }
        Ok(())
    }

    fn command_in_test(&mut self) {
        let word: String = self.rest().iter().take_while(|c| !ends_word(**c)).collect();
        if COMMANDS.contains(&word.as_str()) && !word.starts_with('[') {
            self.note_at(1014, self.at);
        }
        if self.peek() == Some('[') {
            self.note_at(1026, self.at);
        }
    }

    fn test_space(&mut self, double: bool) -> Res<bool> {
        let start = self.at;
        let mut commented = false;
        loop {
            _ = self.space();
            if self.comment() {
                commented = true;
                continue;
            }
            if self.peek() != Some('\n') {
                break;
            }
            if !double {
                self.note_at(1080, if commented { start } else { self.at });
            }
            _ = self.newline()?;
        }
        Ok(self.at > start)
    }

    fn alternatives(&mut self, double: bool) -> Res<()> {
        loop {
            self.negated(double)?;
            _ = self.test_space(double)?;
            let joined = self.eat("&&") || self.eat("||") || self.joins();
            if !joined {
                return Ok(());
            }
            _ = self.test_space(double)?;
        }
    }

    fn sees_join(&self) -> bool {
        (self.sees("-a") || self.sees("-o")) && !self.look(2).is_some_and(char::is_alphanumeric)
    }

    fn joins(&mut self) -> bool {
        let found = self.sees_join();
        if found {
            self.at += 2;
        }
        found
    }

    fn negated(&mut self, double: bool) -> Res<()> {
        if self.peek() == Some('!') && self.look(1) != Some('=') {
            self.at += 1;
            if !self.test_space(double)? {
                self.note_at(1035, self.at);
            }
        }
        self.primary(double)
    }

    fn primary(&mut self, double: bool) -> Res<()> {
        let escaped = self.sees("\\(");
        if escaped || self.peek() == Some('(') {
            return self.parentheses(double, escaped);
        }
        if self.peek().is_some_and(is_dash) && self.look(1).is_some_and(|c| c.is_ascii_alphabetic())
        {
            return self.unary_test(double);
        }
        let left = self.operand_word(double)?;
        self.glued_equals(left);
        let before = self.at;
        _ = self.space();
        if self.newline_ahead() {
            if !self.comment() {
                self.at = before;
            }
            return Ok(());
        }
        self.binary(double)
    }

    fn glued_equals(&mut self, left: Word) {
        let word = self.slice(left.start, left.stop);
        let signs = word.iter().rev().take_while(|c| **c == '=').count();
        if signs == 0 {
            return;
        }
        let plain = word
            .iter()
            .rev()
            .take_while(|c| !matches!(c, '$' | '"' | '\'' | '`' | '}' | '*' | '!' | '?' | ']'))
            .count();
        let expansion = word
            .len()
            .checked_sub(plain + 1)
            .and_then(|at| word.get(at))
            .is_some_and(|c| *c == '$');
        let width = if expansion { signs } else { plain };
        self.note(1108, left.stop - width, left.stop);
    }

    fn newline_ahead(&self) -> bool {
        self.peek().is_none_or(|c| matches!(c, '\n' | '#'))
    }

    fn unary_test(&mut self, double: bool) -> Res<()> {
        let start = self.at;
        if self.peek() != Some('-') {
            self.note_at(1100, start);
        }
        self.at += 1;
        _ = self.eat_while(|c| c.is_ascii_alphabetic());
        if self.at > start + 2 && self.peek().is_some_and(|c| !ends_word(c) && c != '"') {
            self.at = start;
            return self.operand_word(double).map(|_| ());
        }
        if !self.test_space(double)? {
            self.note_at(1035, self.at);
        }
        let operand = self.at;
        let read = self.operand_word(double);
        if read.is_err() {
            self.note_at(1019, operand);
        }
        read.map(|_| ())
    }

    fn parentheses(&mut self, double: bool, escaped: bool) -> Res<()> {
        self.bracket(double, escaped);
        if !self.test_space(double)? && !double {
            self.note_at(1035, self.at);
        }
        self.alternatives(double)?;
        _ = self.test_space(double)?;
        let escaped = self.sees("\\)");
        if !escaped && self.peek() != Some(')') {
            return Err(self.fail());
        }
        self.bracket(double, escaped);
        if !self.test_space(double)? && !double {
            self.note_at(1035, self.at);
        }
        Ok(())
    }

    fn bracket(&mut self, double: bool, escaped: bool) {
        match (double, escaped) {
            (true, true) => self.note_at(1029, self.at),
            (false, false) => self.note_at(1028, self.at),
            _ => {}
        }
        self.at += if escaped { 2 } else { 1 };
    }

    fn binary(&mut self, double: bool) -> Res<()> {
        let op = self.at;
        let regex = self.sees("=~");
        if !self.comparison() {
            if self
                .peek()
                .is_some_and(|c| matches!(c, '+' | '-' | '*' | '/' | '%'))
                && self.look(1).is_some_and(is_space)
            {
                self.note_at(1076, op);
            }
            let ahead = matches!(self.peek(), Some('-' | '"' | '\'')) && !self.sees_join();
            return if ahead {
                Err(self.fail_at(op + 1))
            } else {
                Ok(())
            };
        }
        let after = self.at;
        if !self.test_space(double)? {
            self.note_at(1035, after);
        }
        if regex {
            return self.regex();
        }
        if self.peek() == Some('(') && double {
            self.note_at(1027, op);
            self.note_at(1036, self.at);
            return Err(self.fail());
        }
        let operand = self.at;
        if self.peek() == Some(']') {
            self.note_at(1027, op);
            return Err(self.fail_at(operand + 1));
        }
        let read = self.operand_word(double);
        if read.is_err() && self.at == operand {
            self.note_at(1027, op);
        }
        read.map(|_| ())
    }

    fn comparison(&mut self) -> bool {
        for op in ["==", "!=", "<=", ">=", "=~", "=", "\\<", "\\>", "<", ">"] {
            if self.eat(op) {
                return true;
            }
        }
        for op in [
            "\"=\"", "'='", "\"==\"", "'=='", "\"!=\"", "'!='", "\"<\"", "\">\"",
        ] {
            if self.sees(op) && self.look(op.len()).is_some_and(ends_word) {
                self.at += op.len();
                return true;
            }
        }
        if self.peek().is_some_and(is_dash) && self.look(1).is_some_and(|c| c.is_ascii_alphabetic())
        {
            if self.joins() {
                self.at -= 2;
                return false;
            }
            if self.peek() != Some('-') {
                self.note_at(1100, self.at);
            }
            self.at += 1;
            _ = self.eat_while(|c| c.is_ascii_alphabetic());
            return true;
        }
        false
    }

    fn regex(&mut self) -> Res<()> {
        let start = self.at;
        while let Some(c) = self.peek() {
            match c {
                '(' => {
                    let open = self.at;
                    self.within(open, |reader| reader.within(open, Self::regex_group))?;
                }
                '\'' | '"' | '$' | '`' => {
                    _ = self.part(c)?;
                }
                '\\' => self.at += 2,
                '|' => self.at += 1,
                _ if ends_word(c) => break,
                _ => self.at += 1,
            }
        }
        if self.at == start {
            return Err(self.fail_at(self.at));
        }
        Ok(())
    }

    fn regex_group(&mut self) -> Res<()> {
        self.at += 1;
        while let Some(c) = self.peek() {
            match c {
                ')' => {
                    self.at += 1;
                    return Ok(());
                }
                '(' => self.regex_group()?,
                '\'' | '"' | '$' | '`' => {
                    _ = self.part(c)?;
                }
                '\\' => self.at += 2,
                _ => self.at += 1,
            }
        }
        self.at = self.end_at();
        Err(self.fail())
    }

    fn operand_word(&mut self, double: bool) -> Res<Word> {
        let start = self.at;
        self.keyword_as_word(&SWALLOWED);
        let mut closes = false;
        while let Some(c) = self.peek() {
            if c == '[' {
                closes = false;
                self.class();
                continue;
            }
            if c == '\\' && !double && self.look(1) == Some(')') && self.at > start {
                self.at += 2;
                self.note_at(1021, self.at);
                return Err(self.fail());
            }
            let bracket = c == ']' || self.sees("\\]");
            if !self.part(c)? {
                break;
            }
            closes = bracket;
        }
        if self.at == start {
            return Err(self.fail());
        }
        if self.peek() == Some('(') {
            self.note_at(1036, self.at);
        }
        if closes {
            if self.char_at(start) != Some(']') {
                self.note_at(1020, self.at);
            }
            return Err(self.fail());
        }
        Ok(Word {
            start,
            stop: self.at,
        })
    }

    fn class(&mut self) {
        let length = self
            .rest()
            .iter()
            .skip(1)
            .take_while(|c| !ends_word(**c) && **c != ']')
            .count();
        if length > 0 && self.look(length + 1) == Some(']') {
            self.at += length + 2;
        } else {
            self.at += 1;
        }
    }
}
