use super::command::SWALLOWED;
use super::word::{Word, ends_word};
use super::{Fail, Reader, Res, is_name, is_name_start, is_space};
use crate::lexer::MASK;

const KNOWN: [&str; 9] = [
    "-nt", "-ot", "-ef", "-eq", "-ne", "-lt", "-gt", "-le", "-ge",
];

const COMMANDS: [&str; 168] = [
    "admin",
    "alias",
    "ar",
    "asa",
    "at",
    "awk",
    "basename",
    "batch",
    "bc",
    "bg",
    "break",
    "c99",
    "cal",
    "cat",
    "cd",
    "cflow",
    "chgrp",
    "chmod",
    "chown",
    "cksum",
    "cmp",
    "comm",
    "command",
    "compress",
    "continue",
    "cp",
    "crontab",
    "csplit",
    "ctags",
    "cut",
    "cxref",
    "date",
    "dd",
    "delta",
    "df",
    "diff",
    "dirname",
    "dot",
    "du",
    "echo",
    "ed",
    "egrep",
    "env",
    "eval",
    "ex",
    "exec",
    "exit",
    "expand",
    "export",
    "expr",
    "fc",
    "fg",
    "fgrep",
    "file",
    "find",
    "fold",
    "fuser",
    "gencat",
    "get",
    "getconf",
    "getopts",
    "gettext",
    "grep",
    "hash",
    "head",
    "iconv",
    "ipcrm",
    "ipcs",
    "jobs",
    "join",
    "kill",
    "lex",
    "link",
    "ln",
    "locale",
    "localedef",
    "logger",
    "logname",
    "lp",
    "ls",
    "m4",
    "mailx",
    "make",
    "man",
    "mesg",
    "mkdir",
    "mkfifo",
    "more",
    "msgfmt",
    "mv",
    "newgrp",
    "ngettext",
    "nice",
    "nl",
    "nm",
    "nohup",
    "od",
    "paste",
    "patch",
    "pathchk",
    "pax",
    "pr",
    "printf",
    "prs",
    "ps",
    "pwd",
    "read",
    "readlink",
    "readonly",
    "realpath",
    "renice",
    "return",
    "rm",
    "rmdel",
    "rmdir",
    "sact",
    "sccs",
    "sed",
    "set",
    "sh",
    "shift",
    "sleep",
    "sort",
    "split",
    "strings",
    "strip",
    "stty",
    "tabs",
    "tail",
    "talk",
    "tee",
    "test",
    "time",
    "timeout",
    "times",
    "touch",
    "tput",
    "tr",
    "trap",
    "tsort",
    "tty",
    "type",
    "ulimit",
    "umask",
    "unalias",
    "uname",
    "uncompress",
    "unexpand",
    "unget",
    "uniq",
    "unlink",
    "unset",
    "uucp",
    "uudecode",
    "uuencode",
    "uustat",
    "uux",
    "val",
    "vi",
    "wait",
    "wc",
    "what",
    "who",
    "write",
    "xargs",
    "xgettext",
    "yacc",
    "zcat",
];

const OPERATORS: [&str; 8] = ["==", "!=", "<=", ">=", "=~", "=", "<", ">"];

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
            self.plain_mark(start);
        }
        if self.peek() == Some(']') {
            if !spaced {
                return Err(self.fail_at(self.at + 1));
            }
            self.note(2212, start, self.at);
        } else {
            self.command_in_test();
            self.alternatives(double)?;
            self.space_after_operand(double)?;
        }
        if self.peek() != Some(']') {
            let escaped = self.bracket_width(')') > 1;
            return Err(self.fail_at(self.at + usize::from(escaped)));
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
        let spaced = self.look(word.chars().count()).is_some_and(is_space);
        if spaced && COMMANDS.contains(&word.as_str()) {
            self.note_at(1014, self.at);
        }
    }

    fn test_space(&mut self, double: bool) -> Res<bool> {
        let start = self.at;
        self.test_lines(double, Some(start))?;
        Ok(self.at > start)
    }

    fn space_after_operand(&mut self, double: bool) -> Res<()> {
        self.test_lines(double, None)
    }

    fn test_lines(&mut self, double: bool, start: Option<usize>) -> Res<()> {
        let mut first = !double;
        loop {
            _ = self.space();
            let before = self.at;
            if self.comment() {
                if !double {
                    self.fill(before, self.at, ' ');
                }
                continue;
            }
            if self.peek() != Some('\n') {
                return Ok(());
            }
            if first {
                self.note_at(1080, start.unwrap_or(self.at));
                first = false;
            }
            if !double {
                self.repairs.force();
            }
            self.fill(self.at, self.at + 1, ' ');
            _ = self.newline()?;
        }
    }

    fn alternatives(&mut self, double: bool) -> Res<()> {
        loop {
            self.negated(double)?;
            self.space_after_operand(double)?;
            let start = self.at;
            let named = self.eat("-a") || self.eat("-o");
            let split = if self.eat("&&") {
                Some(2107)
            } else if self.eat("||") {
                Some(2109)
            } else {
                None
            };
            if split.is_none() && !named {
                self.sum_in_test();
                return Ok(());
            }
            let stop = self.at;
            let apart = self.test_space(double)?;
            if let Some(code) = split.filter(|_| !double) {
                self.note(code, start, stop);
                if self.char_at(start - 1).is_some_and(is_space) {
                    self.join_test(start, code == 2107);
                }
            }
            if !apart && split.is_none() {
                self.note_at(1035, stop);
            }
            if !double || split.is_none() {
                self.plain_sign(start, stop);
            }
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
        if self.peek() == Some('!') {
            let start = self.at;
            self.at += 1;
            if !self.test_space(double)? {
                self.note_at(1035, self.at);
                self.plain_sign(start, start + 1);
            }
            if double && self.peek() == Some('!') && self.look(1).is_some_and(is_space) {
                self.plain_mark(self.at);
            }
        }
        self.primary(double)
    }

    fn primary(&mut self, double: bool) -> Res<()> {
        if self.peek() == Some('[') {
            self.note_at(1026, self.at);
        }
        if self.bracket_width('(') > 0 {
            return self.parentheses(double);
        }
        if self.peek().is_some_and(is_dash) && self.look(1).is_some_and(char::is_alphabetic) {
            return self.unary_test(double);
        }
        let left = self.operand_word(double)?;
        let before = self.at;
        _ = self.space();
        if !self.compares() {
            self.glued_equals(left);
            self.glued_operator(left);
        }
        if self.newline_ahead() {
            let start = self.at;
            if !self.comment() {
                self.at = before;
            } else if !double {
                self.blank(start, self.at);
            }
            return Ok(());
        }
        self.binary(double)
    }

    fn compares(&mut self) -> bool {
        let mut found = false;
        _ = self.attempt(|reader| {
            found = reader.comparison();
            Err::<(), _>(reader.fail())
        });
        found
    }

    fn glued_operator(&mut self, left: Word) {
        let word = self.slice(left.start, left.stop);
        let text: String = word.iter().collect();
        let tail = self.literal_tail(left);
        let glued = ["-eq", "-ne", "-lt", "-gt", "-le", "-ge", "=~"]
            .iter()
            .any(|op| {
                (text.len() > op.len() || text == "=~")
                    && text.ends_with(op)
                    && tail + op.len() <= left.stop
            })
            || text.ends_with("\\<")
            || text.ends_with("\\>");
        if glued {
            self.note(1108, tail, left.stop);
        }
    }

    fn literal_tail(&self, word: Word) -> usize {
        let chars = self.slice(word.start, word.stop);
        let escaped = |at: usize| {
            let before = chars.iter().take(at).rev();
            before.take_while(|c| **c == '\\').count() % 2 == 1
        };
        let special = |(at, c): &(usize, &char)| "$\"'`)}{*!?@+[".contains(**c) && !escaped(*at);
        let last = chars.iter().enumerate().rev().find(special);
        let tail = word.start + last.map_or(0, |(at, _)| at + 1);
        let opens = self.slice(word.start, tail).iter().rev();
        let opens: Vec<_> = opens.take_while(|c| matches!(c, '[' | '!')).collect();
        let named = usize::from(opens.starts_with(&[&'[', &'[']));
        let closed = self.slice(tail, word.stop).iter().position(|c| *c == ']');
        if let Some(length) = closed.filter(|_| opens.contains(&&'[')) {
            return tail + length + 1 + named;
        }
        let before = self.slice(word.start, tail).iter().rev();
        if before.take_while(|c| **c == '$').count() % 2 == 0 {
            return tail;
        }
        let named = self.slice(tail, word.stop).iter();
        match self.char_at(tail) {
            Some(c) if is_name_start(c) => tail + named.take_while(|c| is_name(**c)).count(),
            Some(c) if c.is_ascii_digit() || matches!(c, '#' | '-' | '@') => tail + 1,
            _ => tail,
        }
    }

    fn sum_in_test(&mut self) {
        let sum = match self.peek() {
            Some('-') => self.look(1).is_some_and(is_space),
            Some('+' | '*' | '/' | '%') => true,
            _ => false,
        };
        if sum {
            self.note_at(1076, self.at);
        }
    }

    fn whole_operand(&mut self, double: bool) -> Res<Word> {
        let word = self.operand_word(double)?;
        if matches!(self.peek(), Some('<' | '>')) {
            return Err(self.fail());
        }
        Ok(word)
    }

    fn glued_equals(&mut self, left: Word) {
        let word = self.slice(left.start, left.stop);
        let signs = word.iter().rev().take_while(|c| **c == '=').count();
        if signs == 0 {
            return;
        }
        let tail = self.literal_tail(left);
        self.note(1108, tail, left.stop);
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
        _ = self.eat_while(char::is_alphabetic);
        if self.peek() == Some(']') {
            self.note_at(1035, self.at);
            self.note_at(1019, self.at);
            return Err(self.fail_at(self.at + 1));
        }
        let stop = self.at;
        let apart = self.test_space(double)?;
        if !apart {
            self.note_at(1035, stop);
        }
        self.plain_flag(start, stop, double, apart);
        let operand = self.at;
        if self.peek() == Some(']') {
            self.note_at(1019, operand);
            return Err(self.fail_at(operand + 1));
        }
        let read = self.operand_word(double);
        if read.is_err() {
            self.note_at(1019, operand);
        } else if matches!(self.peek(), Some('<' | '>')) {
            return Err(self.fail());
        }
        read.map(|_| ())
    }

    fn bracket_width(&self, sign: char) -> usize {
        let quote = self.peek().unwrap_or_default();
        if quote == sign {
            return 1;
        }
        let inner = self.look(1) == Some(sign);
        match quote {
            '\\' if inner => 2,
            '"' | '\'' if inner && self.look(2) == Some(quote) => 3,
            _ => 0,
        }
    }

    fn parentheses(&mut self, double: bool) -> Res<()> {
        let open = self.at;
        let width = self.bracket_width('(');
        let bare = width == 1 && !double;
        self.bracket(double, width);
        let mut apart = self.test_space(double)?;
        if !apart && !double {
            self.note_at(1035, self.at);
        }
        self.alternatives(double)?;
        self.space_after_operand(double)?;
        apart &= self.char_at(self.at - 1).is_some_and(is_space);
        let close = self.at;
        let width = self.bracket_width(')');
        if width == 0 {
            return Err(self.fail());
        }
        self.bracket(double, width);
        let after = self.at;
        self.space_after_operand(double)?;
        if self.at == after && !double {
            self.note_at(1035, self.at);
        }
        if bare && width == 1 {
            let fill = if apart { MASK } else { ' ' };
            self.fill(open, open + 1, fill);
            self.fill(close, close + 1, fill);
        }
        Ok(())
    }

    fn bracket(&mut self, double: bool, width: usize) {
        if double && width > 1 {
            self.note_at(1029, self.at);
            self.repairs.force();
            self.fill(self.at, self.at + 1, ' ');
            self.fill(self.at + 2, self.at + width, ' ');
        } else if !double && width == 1 {
            self.note_at(1028, self.at);
        }
        self.at += width;
    }

    fn binary(&mut self, double: bool) -> Res<()> {
        let op = self.at;
        let regex = self.sees("=~");
        if !self.comparison() {
            self.sum_in_test();
            let ahead = matches!(self.peek(), Some('-' | '"' | '\'' | '\\'))
                && !self.sees_join()
                && self.bracket_width(')') == 0;
            return if ahead {
                let quoted = if self.peek() == Some('-') {
                    0
                } else {
                    self.quoted_operator(op + 1)
                };
                Err(self.fail_at(op + 1 + quoted))
            } else {
                Ok(())
            };
        }
        let after = self.at;
        let apart = self.test_space(double)?;
        if !apart {
            self.note_at(1035, after);
        }
        self.plain_operator(op, after, double, apart);
        if regex {
            if self
                .peek()
                .is_none_or(|c| ends_word(c) && !matches!(c, '(' | '|'))
            {
                return Err(self.fail_at(self.at));
            }
            return self.within(self.at, Self::regex);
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
        let read = self.whole_operand(double);
        let missing = |fail: &Fail| self.at == operand && fail.at <= self.offset(operand + 1);
        if read.as_ref().is_err_and(missing) {
            self.note_at(1027, op);
        }
        read.map(|_| ())
    }

    fn plain_flag(&mut self, start: usize, stop: usize, double: bool, apart: bool) {
        let known = stop == start + 2
            && self
                .char_at(start + 1)
                .is_some_and(|c| "abcdefghknoprstuvwxzGLNORS".contains(c));
        if !apart || (double && !known) {
            self.plain_sign(start, stop);
        }
    }

    fn plain_operator(&mut self, start: usize, stop: usize, double: bool, apart: bool) {
        let text: String = self.slice(start, stop).iter().collect();
        let redirects = matches!(text.as_str(), "<" | ">" | "<=" | ">=");
        let known = matches!(text.as_str(), "=" | "==" | "!=" | "=~" | "<" | ">")
            || KNOWN.contains(&text.as_str());
        let plain = if double { known } else { !redirects };
        if !apart || !plain {
            self.plain_sign(start, stop);
        }
    }

    fn comparison(&mut self) -> bool {
        if OPERATORS.iter().any(|op| self.eat(op)) || self.escaped_comparison() {
            return true;
        }
        if self.peek().is_some_and(is_dash) && self.look(1).is_some_and(char::is_alphabetic) {
            if self.joins() {
                self.at -= 2;
                return false;
            }
            if self.peek() != Some('-') {
                self.note_at(1100, self.at);
            }
            self.at += 1;
            _ = self.eat_while(char::is_alphabetic);
            return true;
        }
        false
    }

    fn escaped_comparison(&mut self) -> bool {
        let Some(mark) = self.peek().filter(|c| matches!(c, '\\' | '"' | '\'')) else {
            return false;
        };
        let from = self.at + 1;
        let len = self.quoted_operator(from);
        let joins = len == 2 && matches!(self.slice(from, from + len), ['-', 'a' | 'o']);
        if len == 0 || joins || self.slice(from, from + len) == ['-'] {
            return false;
        }
        if mark == '\\' {
            self.at = from + len;
            return true;
        }
        let closed = self.char_at(from + len) == Some(mark);
        if closed {
            self.at = from + len + 1;
        }
        closed
    }

    fn quoted_operator(&self, from: usize) -> usize {
        if self.char_at(from) == Some('-') {
            let letters = self.slice(from + 1, self.end_at()).iter();
            return 1 + letters.take_while(|c| c.is_alphabetic()).count();
        }
        let sign = OPERATORS.iter().find(|op| {
            let text = self.slice(from, from + op.len());
            text.iter().copied().eq(op.chars())
        });
        sign.map_or(0, |op| op.len())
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
                '(' => self.deeper(Self::regex_group)?,
                '\'' | '"' | '$' | '`' => {
                    _ = self.part(c)?;
                }
                '\\' => self.at += 2,
                ' ' | '\t' => {
                    self.fill(self.at, self.at + 1, MASK);
                    self.at += 1;
                }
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
        let mut opened = false;
        while let Some(c) = self.peek() {
            if c == '[' {
                closes = false;
                opened |= !self.class();
                continue;
            }
            if c == '\\' && !double && self.look(1) == Some(')') && self.at > start {
                self.at += 2;
                self.note_at(1021, self.at);
                return Err(self.fail());
            }
            let bracket = !opened && (c == ']' || self.sees("\\]"));
            let from = self.at;
            if !self.part(c)? {
                break;
            }
            closes = bracket;
            opened |= c != '$' && c != '`' && self.slice(from, self.at).contains(&'[');
        }
        if self.at == start {
            if self.peek() == Some('(') {
                self.note_at(1036, self.at);
            }
            return Err(self.fail());
        }
        if self.peek() == Some('(') {
            self.note_at(1036, self.at);
        }
        if closes && !opened {
            if self.char_at(start) == Some(']') {
                return Err(self.fail_at(start + 1));
            }
            self.note_at(1020, self.at);
            return Err(self.fail());
        }
        Ok(Word {
            start,
            stop: self.at,
        })
    }

    fn class(&mut self) -> bool {
        let negated = usize::from(matches!(self.look(1), Some('!' | '^')));
        let plain = |c: &char| !ends_word(*c) && !matches!(c, ']' | '"' | '\'' | '$' | '`' | '\\');
        let until = |from: usize| {
            let mut length = from;
            let mut named = false;
            while let Some(c) = self.look(length + 1) {
                if c == ']' && named {
                    named = false;
                } else if !plain(&c) {
                    break;
                } else {
                    named |= c == '[' && self.look(length + 2) == Some(':');
                }
                length += 1;
            }
            (self.look(length + 1) == Some(']')).then_some(length)
        };
        let bracket = until(negated).filter(|length| *length == negated);
        let length = bracket
            .and_then(|length| until(length + 1))
            .or_else(|| until(negated));
        let closed = length.is_some();
        let length = length.unwrap_or_default();
        self.at += if closed { length + 2 } else { 1 };
        closed
    }
}
