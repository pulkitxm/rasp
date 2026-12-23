use super::{Reader, Res, is_name, is_name_start, is_space, is_wide_space};
use crate::lexer::MASK;

pub(super) const ACUTE: char = '\u{b4}';
pub(super) const QUOTES_SINGLE: [char; 2] = ['\u{2018}', '\u{2019}'];
pub(super) const QUOTES_DOUBLE: [char; 2] = ['\u{201c}', '\u{201d}'];
const LETTERS: &str = "ntr";
const PLAIN_ESCAPES: &str = "|&;<>()$`\\\"' \t\n*?[]#~{},+@!.";

pub(super) const fn ends_word(c: char) -> bool {
    is_space(c)
        || is_wide_space(c)
        || matches!(c, '\n' | '\r' | '|' | '&' | ';' | '<' | '>' | '(' | ')')
}

const fn expands(c: char) -> bool {
    is_name(c) || matches!(c, '@' | '*' | '#' | '?' | '-' | '$' | '!' | '(' | '{' | '[')
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Word {
    pub(super) start: usize,
    pub(super) stop: usize,
}

impl Word {
    pub(super) const fn is_empty(self) -> bool {
        self.start == self.stop
    }
}

impl Reader {
    pub(super) fn text_of(&self, word: Word) -> String {
        self.slice(word.start, word.stop).iter().collect()
    }

    pub(super) fn word(&mut self) -> Res<Word> {
        self.word_until(|_| false)
    }

    pub(super) fn word_until(&mut self, stops: impl Fn(char) -> bool) -> Res<Word> {
        let start = self.at;
        while let Some(c) = self.peek() {
            if stops(c) || !self.part(c)? {
                break;
            }
        }
        Ok(Word {
            start,
            stop: self.at,
        })
    }

    pub(super) fn part(&mut self, c: char) -> Res<bool> {
        match c {
            '\'' => self.single_quotes()?,
            '"' => self.double_quotes()?,
            '`' | ACUTE => self.backquotes(false)?,
            '$' => self.dollar(false)?,
            '\\' => {
                self.within(self.at, Self::escape)?;
                _ = self.eat_while(|c| c == ACUTE);
            }
            '{' => self.open_brace(),
            '}' => {
                self.note_at(1083, self.at);
                self.at += 1;
            }
            '?' | '*' | '+' | '!' | '@' if self.look(1) == Some('(') => self.extended_glob()?,
            '<' | '>' if self.look(1) == Some('(') => self.process()?,
            _ if ends_word(c) => return Ok(false),
            _ => {
                if QUOTES_SINGLE.contains(&c) || QUOTES_DOUBLE.contains(&c) {
                    self.note(1110, self.at, self.at + 1);
                }
                self.at += 1;
                _ = self.eat_while(|c| c == ACUTE);
            }
        }
        Ok(true)
    }

    fn escape(&mut self) -> Res<()> {
        let start = self.at;
        self.at += 1;
        let Some(c) = self.peek() else {
            return Err(self.fail());
        };
        self.at += 1;
        if c == '\n' {
            return Ok(());
        }
        let mut rest = self.rest().iter().skip_while(|c| matches!(c, ' ' | '\t'));
        if c == ' ' && rest.next().is_none_or(|next| matches!(next, '\n' | '\r')) {
            self.note_at(1101, start);
        } else if LETTERS.contains(c) {
            self.note_at(1012, start);
        } else if !PLAIN_ESCAPES.contains(c) && c != '\r' {
            self.note_at(1001, start);
        }
        Ok(())
    }

    fn open_brace(&mut self) {
        let start = self.at;
        if self.sees("{}") {
            self.at += 2;
            return;
        }
        let offset = self.offset(start);
        let read = if self.literal_braces.contains(&offset) {
            Err(self.fail())
        } else if let Some(fail) = self.unclosed_braces.get(&offset) {
            Err(*fail)
        } else {
            self.attempt(Self::brace_expansion)
        };
        if let Err(fail) = read {
            if self.literal_braces.insert(offset) {
                self.broken_brace = Some((offset, fail));
            }
            self.note_at(1083, start);
            self.at = start + 1;
        }
    }

    pub(super) fn brace_expansion(&mut self) -> Res<()> {
        let start = self.at;
        self.at += 1;
        let mut split = false;
        let mut signs = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.fail());
            };
            match c {
                '}' if split => {
                    self.at += 1;
                    self.mask_signs(start, &signs);
                    return Ok(());
                }
                ',' => {
                    split = true;
                    self.at += 1;
                }
                '.' if self.look(1) == Some('.') => {
                    split = true;
                    self.at += 2;
                }
                '{' => {
                    let offset = self.offset(self.at);
                    if let Err(fail) = self.deeper(Self::brace_expansion) {
                        _ = self.unclosed_braces.insert(offset, fail);
                        return Err(fail);
                    }
                }
                '\'' => self.within(self.at, Self::single_quotes)?,
                '"' => self.within(self.at, Self::double_quotes)?,
                '$' if self.look(1).is_some_and(expands) => {
                    self.within(self.at, |reader| reader.dollar(false))?;
                }
                '`' => self.backquotes(false)?,
                '\\' => self.at += 2,
                '$' | '}' | ' ' | '\t' | '\n' | '\r' => return Err(self.fail()),
                _ => {
                    if ";|&<>()".contains(c) {
                        signs.push(self.at);
                    }
                    self.at += 1;
                }
            }
        }
    }

    fn mask_signs(&mut self, start: usize, signs: &[usize]) {
        if signs.is_empty() {
            return;
        }
        if !self.slice(start, self.at).contains(&'(') {
            self.repairs.force();
        }
        for at in signs {
            self.fill(*at, *at + 1, MASK);
        }
    }

    pub(super) fn extended_glob(&mut self) -> Res<()> {
        self.at += 1;
        let start = self.at - 1;
        self.within(start, |reader| {
            reader.at += 1;
            loop {
                let Some(c) = reader.peek() else {
                    return Err(reader.fail());
                };
                match c {
                    ')' => {
                        reader.at += 1;
                        return Ok(());
                    }
                    '(' => reader.group()?,
                    ' ' | '\t' | '\n' | '\r' | ';' | '&' | '|' | '<' | '>' => reader.at += 1,
                    _ => {
                        if !reader.part(c)? {
                            reader.at += 1;
                        }
                    }
                }
            }
        })
    }

    pub(super) fn group(&mut self) -> Res<()> {
        self.at -= 1;
        self.extended_glob()
    }

    fn process(&mut self) -> Res<()> {
        let start = self.at;
        self.within(start, |reader| {
            reader.at += 2;
            reader.commands_until_paren()
        })
    }

    pub(super) fn commands_until_paren(&mut self) -> Res<()> {
        self.all_space()?;
        if self.peek() != Some(')') {
            self.list()?;
        }
        self.all_space()?;
        if self.eat(")") {
            Ok(())
        } else {
            Err(self.stuck())
        }
    }

    fn commands_in_braces(&mut self) -> Res<()> {
        _ = self.eat("|");
        self.all_space()?;
        self.list()?;
        self.all_space()?;
        if self.eat("}") {
            Ok(())
        } else {
            Err(self.stuck())
        }
    }

    pub(super) fn dollar(&mut self, quoted: bool) -> Res<()> {
        let start = self.at;
        let Some(next) = self.look(1) else {
            self.at += 1;
            return Ok(());
        };
        match next {
            '(' | '{' | '[' => {
                self.bracketed(next)?;
                self.spans(start);
                Ok(())
            }
            '\'' if !quoted => self.within(start, Self::escaped_quotes),
            '"' if !quoted => {
                self.at += 1;
                let notes = self.notes.len();
                self.quoted_text(self.at)?;
                self.forget(notes, &[1078, 1079]);
                Ok(())
            }
            _ => {
                self.variable(next);
                Ok(())
            }
        }
    }

    pub(super) fn spans(&mut self, start: usize) {
        let (start, stop) = (self.offset(start), self.offset(self.at));
        _ = self.expansions.insert(start, stop);
    }

    fn bracketed(&mut self, open: char) -> Res<()> {
        let start = self.at;
        match open {
            '(' if self.look(2) == Some('(') => self.arithmetic_or_commands(),
            '(' => self.within(start, |reader| {
                reader.at += 2;
                reader.commands_until_paren()
            }),
            '{' => self.within(start, |reader| {
                reader.at += 2;
                if matches!(reader.peek(), Some(' ' | '\t' | '\n' | '|')) {
                    return reader.commands_in_braces();
                }
                reader.parameter()
            }),
            _ => self.within(start, |reader| {
                reader.at += 2;
                reader.arithmetic_sequence()?;
                if reader.eat("]") {
                    Ok(())
                } else {
                    Err(reader.fail())
                }
            }),
        }
    }

    fn variable(&mut self, next: char) {
        let start = self.at;
        self.at += 1;
        if next.is_ascii_digit() {
            self.at += 1;
            if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.note_at(1037, start);
            }
        } else if is_name_start(next) {
            _ = self.eat_while(is_name);
            if self.peek() == Some('[') {
                self.note_at(1087, start);
            }
        } else if matches!(next, '@' | '*' | '#' | '?' | '-' | '$' | '!') {
            self.at += 1;
        }
    }

    fn fill_all(&mut self, at: usize) {
        if matches!(self.char_at(at), Some('*' | '@'))
            && self.char_at(at + 1) == Some(']')
            && self.char_at(at.saturating_sub(1)) == Some('[')
        {
            self.fill(at, at + 1, '_');
        }
    }

    fn parameter_name(&mut self, start: usize, open: &mut Vec<usize>, c: char) -> bool {
        let at = self.at;
        match c {
            '[' => {
                open.push(at + 1);
                if self.look(1) == Some('-') && self.look(2) == Some(']') {
                    self.fill(at + 1, at + 2, '0');
                }
            }
            ']' => {
                let key = open.pop();
                if open.is_empty()
                    && let Some(from) = key
                {
                    self.expanded_key(from, at);
                }
                if open.is_empty() && self.look(1) == Some('.') {
                    self.fill_all(at.saturating_sub(1));
                    self.at += 1;
                    let stop = at + 1 + self.eat_while(|c| is_name(c) || c == '.');
                    self.at = stop - 1;
                    let again = self.char_at(stop) == Some('[');
                    self.fill(at, stop - 1, if again { '_' } else { ' ' });
                    self.fill(stop - 1, stop, ']');
                }
            }
            '\n' if !open.is_empty() => self.fill(at, at + 1, ' '),
            _ if !open.is_empty() || is_name(c) => {}
            '.' => self.fill(at, at + 1, MASK),
            '@' if self.look(1).is_some_and(is_name) && self.look(2).is_some_and(is_name) => {
                self.fill(at, at + 1, MASK);
            }
            '@' if at > start && self.look(1) == Some('}') => self.fill(at, at + 1, MASK),
            '!' | '#' if at == start => {}
            _ => return false,
        }
        true
    }

    fn unnamed(&mut self) {
        let start = self.at;
        while self.sees("\\\n") {
            self.fill(self.at, self.at + 2, '_');
            self.at += 2;
        }
        let fine = |c: char| c.is_ascii_alphanumeric() || "_!#-?*@%+/:=$}\"'`".contains(c);
        if self.peek().is_none_or(fine) || self.sees("\\$") {
            return;
        }
        let mut stop = self.at;
        while let Some(c) = self.char_at(stop)
            && !matches!(c, '$' | '}' | '"' | '\'' | '`')
        {
            stop += if c == '\\' { 2 } else { 1 };
        }
        self.note(2296, start, stop);
    }

    fn odd_slice(&mut self, start: usize, slice: usize) {
        let stop = self.at;
        for at in slice..stop {
            if self.char_at(at) == Some('\n') {
                self.fill(at, at + 1, ' ');
            }
        }
        let mut from = slice;
        let mut sums = 0;
        for at in slice..=stop {
            if at < stop && self.char_at(at) != Some(':') {
                continue;
            }
            let part = Word {
                start: from,
                stop: at,
            };
            let blank = self.slice(from, at).iter().all(|c| c.is_whitespace());
            let first = from == slice && at < stop;
            let sum = !blank && self.char_at(from) != Some('#') && self.is_sum(part);
            if !(blank && first || sum) {
                break;
            }
            sums += 1;
            from = at + 1;
        }
        let whole = Word { start: slice, stop };
        if !(1..=2).contains(&sums) || from <= stop && !self.is_sum(whole) {
            self.plain_mark(start - 2);
        }
    }

    fn parameter(&mut self) -> Res<()> {
        let start = self.at;
        self.unnamed();
        if self.peek() == Some('$') && matches!(self.look(1), Some('?' | '-' | '#')) {
            self.plain_mark(start - 2);
        }
        let flagged = matches!(self.peek(), Some('(' | '=' | '^' | '~'));
        if matches!(self.peek(), Some('@' | '*' | '?')) && self.look(1) == Some('(') {
            self.extended_glob()?;
        }
        let mut head = !flagged;
        let mut open = Vec::new();
        let mut slice = None;
        while let Some(c) = self.peek() {
            let special = self.at == start + 1 && matches!(self.char_at(start), Some('@' | '*'));
            if head || special {
                head = head && self.parameter_name(start, &mut open, c);
                let operator = self.look(1);
                if !head && c == ':' && !matches!(operator, Some('-' | '=' | '+' | '?')) {
                    slice = Some(self.at + 1);
                }
            }
            match c {
                '}' => {
                    if let Some(slice) = slice {
                        self.odd_slice(start, slice);
                    }
                    if let Some(index) = open.first().filter(|index| **index > start + 1) {
                        self.fill(index - 1, *index, '%');
                        self.mask_with(*index, self.at, '_');
                    }
                    self.at += 1;
                    return Ok(());
                }
                '\'' => self.single_quotes()?,
                '"' => self.double_quotes()?,
                '`' => self.backquotes(false)?,
                '$' => self.dollar(false)?,
                '\\' => self.quoted_escape(),
                _ => self.at += 1,
            }
        }
        self.at = self.end_at();
        Err(self.fail())
    }
}
