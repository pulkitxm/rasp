use super::compound::CLOSING_WORDS;
use super::sourced::Sourcing;
use super::word::{Word, ends_word};
use super::{Fail, Reader, Res, UNREAD, is_name, is_name_start, is_space, is_wide_space};
use crate::lexer::MASK;

const CLOSING: [&str; 7] = ["then", "do", "done", "fi", "esac", "elif", "else"];
pub(super) const SWALLOWED: [&str; 5] = ["then", "do", "done", "fi", "esac"];
const DECLARING: [&str; 5] = ["declare", "export", "local", "readonly", "typeset"];
const KEYWORDS: [&str; 14] = [
    "if", "then", "elif", "else", "fi", "while", "until", "do", "done", "for", "select", "case",
    "esac", "coproc",
];

fn is_function_name(c: char) -> bool {
    is_name(c)
        || matches!(c, '-' | '+' | '.' | ':' | '/' | '@' | ',' | '?' | '#' | '^')
        || (!c.is_ascii() && c.is_alphabetic())
}

const fn ends_keyword(c: char) -> bool {
    is_space(c)
        || is_wide_space(c)
        || matches!(
            c,
            '\n' | '\r' | ';' | '|' | '&' | '(' | ')' | '<' | '>' | '#' | '['
        )
}

impl Reader {
    pub(super) fn space(&mut self) -> bool {
        let start = self.at;
        let mut continued = false;
        while let Some(c) = self.peek() {
            if is_space(c) {
                self.at += 1;
            } else if is_wide_space(c) {
                self.note_at(1018, self.at);
                self.at += 1;
            } else if c == '\r' && matches!(self.look(1), None | Some('\n')) {
                self.note_at(1017, self.at);
                self.at += 1;
            } else if c == '\\' && self.look(1) == Some('\n') {
                self.at += 2;
                continued = true;
            } else {
                break;
            }
        }
        if continued && self.peek() == Some('#') && !self.sees_directive() {
            self.continued_comment();
        }
        self.at > start
    }

    fn continued_comment(&mut self) {
        let length = self.rest().iter().take_while(|c| **c != '\n').count();
        let last = self.at + length - 1;
        if self.char_at(last) == Some('\\') && self.char_at(last + 1).is_some() {
            self.note_at(1143, last + 1);
        }
    }

    pub(super) fn comment(&mut self) -> bool {
        if self.peek() != Some('#') || self.sees_directive() {
            return false;
        }
        self.rest_of_line();
        true
    }

    pub(super) fn rest_of_line(&mut self) {
        _ = self.eat_while(|c| !matches!(c, '\n' | '\r'));
    }

    pub(super) fn space_and_comment(&mut self, nested: bool) -> Res<()> {
        _ = self.space();
        if self.comment() {
            return Ok(());
        }
        if self.sees_directive() {
            return Err(self.misplaced_directive(nested));
        }
        Ok(())
    }

    pub(super) fn newline(&mut self) -> Res<bool> {
        if self.sees("\r\n") {
            self.note_at(1017, self.at);
            self.at += 1;
        }
        if self.peek() != Some('\n') {
            return Ok(false);
        }
        self.at += 1;
        self.heredoc_bodies()?;
        Ok(true)
    }

    pub(super) fn all_space(&mut self) -> Res<()> {
        loop {
            _ = self.space();
            if !self.comment() && !self.newline()? {
                return Ok(());
            }
        }
    }

    fn strict_space(&mut self) -> Res<()> {
        loop {
            _ = self.space();
            if self.sees_directive() {
                return Err(self.misplaced_directive(true));
            }
            if !self.comment() && !self.newline()? {
                self.leading_operator();
                return Ok(());
            }
        }
    }

    pub(super) fn script(&mut self, whole_file: bool) -> Res<()> {
        self.all_space()?;
        if whole_file {
            self.file_directives()?;
        }
        if self.done() || !self.starts_statement() {
            return Ok(());
        }
        self.list()?;
        if whole_file && self.done() && !self.heredocs.is_empty() {
            self.heredoc_bodies().map_err(|_| self.fail())?;
        }
        Ok(())
    }

    pub(super) fn closing_word(&self) -> Option<&'static str> {
        CLOSING.into_iter().find(|word| self.sees_keyword(word))
    }

    pub(super) fn sees_keyword(&self, word: &str) -> bool {
        self.sees(word) && self.keyword_ends(word.len())
    }

    pub(super) fn keyword_ends(&self, length: usize) -> bool {
        match self.after_continuations(length) {
            0 => self.look(length).is_none_or(ends_keyword),
            skipped => self
                .look(length + skipped)
                .is_some_and(|c| is_space(c) || matches!(c, '\n' | '#')),
        }
    }

    pub(super) fn after_continuations(&self, from: usize) -> usize {
        let rest = self.slice(self.at + from, self.end_at());
        2 * rest.chunks(2).take_while(|c| *c == ['\\', '\n']).count()
    }

    pub(super) fn keyword(&mut self, word: &str) -> bool {
        if !self.sees(word) {
            return false;
        }
        let after = self.at + word.len();
        let code = match self.char_at(after) {
            Some('#') => 1099,
            Some('[') => 1069,
            Some('!') => 1129,
            Some(':') => 1130,
            Some(_) if !self.keyword_ends(word.len()) => return false,
            _ => 0,
        };
        if code > 0 {
            self.note_at(code, after);
        }
        if matches!(code, 1129 | 1130) {
            return false;
        }
        match code {
            1099 => self.blank_line(after),
            1069 => self.plain_mark(after),
            _ => {}
        }
        self.at = after;
        true
    }

    pub(super) fn starts_statement(&self) -> bool {
        match self.peek() {
            Some('&') => matches!(self.look(1), Some('<' | '>')) && self.look(2) != Some('('),
            None | Some(')' | '}' | ';' | '|') => false,
            _ => self.closing_word().is_none(),
        }
    }

    pub(super) fn stuck(&mut self) -> Fail {
        if self.sees_directive() {
            return self.fail();
        }
        let at = match self.peek() {
            Some('}' | '&') => self.at + 1,
            Some(')') => {
                if !self.separated {
                    return self.fail();
                }
                self.at += 1;
                _ = self.space();
                _ = self.comment();
                self.at
            }
            Some(';') if self.sees(";;") || self.sees(";&") => {
                let first = if self.sees(";&") { 0 } else { 2 };
                let whole = if self.sees(";;&") { 3 } else { 2 };
                let before = self.slice(0, self.at).iter().rev();
                let last = before.copied().find(|c| !is_space(*c));
                let opens = self.separated && !matches!(last, Some('}' | ')'));
                if opens && first == 0 {
                    return self.fail_at(self.at);
                }
                self.at += if opens { first } else { whole };
                _ = self.space();
                _ = self.comment();
                self.at
            }
            Some(c) if c.is_ascii_digit() => {
                let rest = self.rest().iter();
                self.at + rest.take_while(|c| c.is_ascii_digit()).count()
            }
            _ => {
                if self.closing_word().is_some_and(|word| self.keyword(word)) {
                    _ = self.space();
                    _ = self.comment();
                }
                self.at
            }
        };
        self.fail_at(at)
    }

    pub(super) fn list(&mut self) -> Res<()> {
        loop {
            self.separated = true;
            self.term()?;
            _ = self.space();
            _ = self.comment();
            if !self.separator()? {
                return Ok(());
            }
            self.all_space()?;
            self.separated = true;
            self.leading_operator();
            if !self.starts_statement() && !self.sees_directive() {
                return Ok(());
            }
        }
    }

    pub(super) fn leading_operator(&mut self) {
        let operator = !self.starts_statement() && matches!(self.peek(), Some('|' | '&'));
        let line = self.slice(0, self.at);
        if operator && line.iter().rev().find(|c| !is_space(**c)) == Some(&'\n') {
            self.note_at(1133, self.at);
        }
    }

    fn separator(&mut self) -> Res<bool> {
        match self.peek() {
            Some(';') if matches!(self.look(1), Some(';' | '&')) => Ok(false),
            Some('&') if self.look(1) == Some('&') => Ok(false),
            Some(';') => {
                self.at += 1;
                Ok(true)
            }
            Some('|') if self.starts_coprocess() => {
                self.skip_word(self.at, self.at + 1);
                self.at += 2;
                Ok(true)
            }
            Some('&') if ["&amp;", "&gt;", "&lt;"].iter().any(|name| self.sees(name)) => {
                self.note_at(1109, self.at);
                _ = self.eat("&amp") || self.eat("&gt") || self.eat("&lt");
                if !matches!(self.look(1), Some(';' | '&')) {
                    self.at += 1;
                }
                Ok(true)
            }
            Some('&') => {
                if self.look(1).is_some_and(|c| c.is_alphabetic() || c == '_') {
                    self.note_at(1132, self.at);
                }
                self.at += 1;
                let after = self.at;
                _ = self.space();
                if self.peek() == Some(';') && self.look(1) != Some(';') {
                    self.note_at(1045, self.at);
                    self.blank(self.at, self.at + 1);
                    self.at += 1;
                } else {
                    self.at = after;
                }
                Ok(true)
            }
            Some('\r') => {
                self.note_at(1017, self.at);
                Err(self.fail_at(self.at + 1))
            }
            _ => self.newline(),
        }
    }

    fn term(&mut self) -> Res<()> {
        let from = self.at;
        let marks = self.directives()?;
        if self.at > from && !self.starts_statement() {
            if !self.done() {
                self.note_at(1123, from);
            }
            return Err(self.stuck());
        }
        self.covered(marks, Self::and_or)
    }

    fn and_or(&mut self) -> Res<()> {
        loop {
            self.pipeline()?;
            _ = self.space();
            _ = self.comment();
            if !self.eat("&&") && !self.eat("||") {
                return Ok(());
            }
            self.separated = true;
            self.strict_space()?;
        }
    }

    pub(super) fn pipeline(&mut self) -> Res<()> {
        let mut piped = self.peek() == Some('!');
        loop {
            self.negation()?;
            self.command(piped)?;
            piped = true;
            _ = self.space();
            _ = self.comment();
            if self.peek() != Some('|') || self.look(1) == Some('|') || self.starts_coprocess() {
                return Ok(());
            }
            self.at += 1;
            _ = self.eat("&");
            self.separated = false;
            self.strict_space()?;
        }
    }

    fn starts_coprocess(&self) -> bool {
        self.sees("|&")
            && self.named.is_ksh(
                self.directives.shell,
                self.shebang.as_ref().map(|shebang| shebang.line.as_str()),
            )
    }

    fn negation(&mut self) -> Res<()> {
        while self.peek() == Some('!') {
            let mark = self.at;
            self.at += 1;
            self.separated = false;
            if !self.space() && self.peek() != Some('#') {
                self.plain_mark(mark);
                self.note_at(1035, self.at);
            }
            if self.comment() {
                return Err(self.fail());
            }
            if self.done() || self.peek() == Some('\n') {
                return Err(self.fail());
            }
            self.space_and_comment(true)?;
        }
        Ok(())
    }

    fn command(&mut self, piped: bool) -> Res<()> {
        let closes = piped && (self.peek() == Some('}') || self.closing_word().is_some());
        if piped && self.peek() == Some(';') {
            return Err(self.fail());
        }
        if self.done() || !(closes || self.starts_statement()) {
            return Err(self.stuck());
        }
        if self.peek() == Some('}') && self.look(1).is_none_or(ends_word) {
            self.plain_sign(self.at, self.at + 1);
        }
        let start = self.at;
        if self.sees_keyword("time") {
            self.at += 4;
            if self.peek() == Some('(') {
                self.note_at(1036, self.at);
            }
            _ = self.space();
            let mut first = true;
            while self.peek() == Some('-') {
                let option = self.at;
                _ = self.word()?;
                if !first || self.slice(option, self.at) != ['-', 'p'] {
                    self.time_option(option);
                }
                first = false;
                if self.peek() == Some('(') {
                    self.note_at(1036, self.at);
                }
                _ = self.space();
                if !self.starts_statement() || matches!(self.peek(), None | Some('\n' | '#')) {
                    return self.within(start, |reader| Err(reader.fail()));
                }
            }
            if self.sees_directive() {
                return self.within(start, |reader| Err(reader.misplaced_directive(true)));
            }
            if self.starts_statement() && !matches!(self.peek(), Some('\n' | '#')) {
                return self.within(start, Self::pipeline);
            }
            return Ok(());
        }
        if self.compound()? {
            return self.after_compound(start);
        }
        if self.function()? {
            return Ok(());
        }
        self.within(start, Self::simple)?;
        self.separated = false;
        Ok(())
    }

    fn time_option(&mut self, start: usize) {
        let known = |c: &char| c.is_ascii_alphanumeric() || "-_=+%:,./".contains(*c);
        if self.slice(start, self.at).iter().all(known) {
            self.skip_word(start, self.at);
        }
    }

    pub(super) fn after_compound(&mut self, start: usize) -> Res<()> {
        let mut direct = true;
        loop {
            _ = self.space();
            if self.comment() || !self.redirect()? {
                break;
            }
            direct = false;
        }
        let first = self.char_at(start);
        if direct && self.sees("<(") && matches!(first, Some('f' | 'w' | 'u' | 's')) {
            self.note_at(1142, self.at);
        }
        self.unexpected(first == Some('['))?;
        self.separated = first != Some('[');
        Ok(())
    }

    fn unexpected(&mut self, bracket: bool) -> Res<()> {
        let start = self.at;
        let Some(c) = self.peek() else {
            return Ok(());
        };
        if ends_word(c) && !(matches!(c, '<' | '>') && self.look(1) == Some('(')) {
            if c == '(' {
                self.note_at(1036, start);
            }
            return Ok(());
        }
        if self.sees_directive() {
            if bracket {
                self.note_at(1140, start);
            } else {
                let length = self.rest().iter().take_while(|c| !ends_word(**c)).count();
                self.note(1141, start, start + length);
            }
            return Ok(());
        }
        if matches!(c, '}' | '#') || self.sees_keyword("{") || self.closing_word().is_some() {
            if bracket {
                self.unexpected_after_test();
            }
            return Ok(());
        }
        let notes = self.notes.len();
        let read = if bracket {
            self.attempt(Self::word)
        } else {
            self.word()
        };
        let stop = match read {
            Err(fail) if bracket => {
                self.broken_word = Some((self.offset(start), fail));
                return Ok(());
            }
            read => read?.stop,
        };
        self.forget(notes, &UNREAD);
        if self.peek() == Some('(') {
            self.note_at(1036, self.at);
        }
        self.at = start;
        self.miscased(CLOSING_WORDS);
        if bracket {
            self.unexpected_after_test();
        } else {
            self.note(1141, start, stop);
        }
        Ok(())
    }

    fn unexpected_after_test(&mut self) {
        let start = self.at;
        if self.peek() == Some('{') {
            if !self.sees("{}") {
                self.note_at(1083, start);
            }
            self.note_at(1140, start);
        } else if self.peek() == Some('}') {
            self.note_at(1083, start);
        } else if SWALLOWED.iter().any(|word| self.sees_keyword(word)) {
            self.note_at(1010, start);
            if start > 0 && self.char_at(start - 1) == Some(' ') {
                self.fill(start - 1, start, ';');
            } else {
                self.plain_mark(start);
            }
        } else if let Some(word) = ["-a", "-o", "and", "or"]
            .iter()
            .find(|word| self.sees(word))
        {
            self.note(1139, start, start + word.len());
        } else if self.peek() != Some('#')
            && !self.sees_keyword("else")
            && !self.sees_keyword("elif")
        {
            self.note_at(1140, start);
        }
    }

    fn array_to_value(&mut self) {
        let start = self.at;
        if self.peek() != Some('$') || !self.look(1).is_some_and(is_name_start) {
            return;
        }
        let mut array = false;
        _ = self.attempt(|reader| {
            reader.at += 1;
            _ = reader.eat_while(is_name);
            while reader.peek() == Some('[') {
                reader.subscript()?;
            }
            _ = reader.space();
            if reader.eat("+=") || reader.eat("=") {
                _ = reader.space();
                array = reader.peek() == Some('(');
            }
            Err::<(), _>(reader.fail())
        });
        if array {
            self.note(1066, start, start + 1);
        }
    }

    pub(super) fn simple(&mut self) -> Res<()> {
        let start = self.at;
        loop {
            if !self.redirect()? && !self.assignment()? {
                self.plain_index();
                break;
            }
            _ = self.space();
            if self.sees_directive() {
                self.note_at(1126, self.at);
                self.rest_of_line();
            }
            _ = self.comment();
        }
        if self.at > start && self.timed() {
            return self.pipeline();
        }
        self.array_to_value();
        let Some(name) = self.command_name(self.at == start)? else {
            return Ok(());
        };
        let text = self.text_of(name).replace("\\\n", "");
        if matches!(text.as_str(), "@test" | "function" | "coproc") {
            self.plain_mark(name.start);
        }
        if text == "//" || text.starts_with("/*") {
            self.note(1127, name.start, name.stop);
        }
        let mut last = None;
        let mut declares = DECLARING.contains(&text.as_str());
        let mut wrapped = None;
        if declares && name.start > start && self.char_at(name.start - 1) == Some('\\') {
            self.skip_word(name.start - 1, name.start);
        }
        let mut traps = text == "trap";
        let mut sourcing = if matches!(text.as_str(), "." | "source") {
            Sourcing::Start
        } else {
            Sourcing::Off
        };
        loop {
            _ = self.space();
            let comment = self.at;
            self.space_and_comment(false)?;
            if text == "let" && self.at > comment {
                self.fill(comment, self.at, ' ');
            }
            if self.redirect()? {
                last = None;
                continue;
            }
            let assigned = self.at;
            if declares && self.assignment()? {
                if let Some(inner) =
                    wrapped.filter(|_| self.slice(assigned, self.at).ends_with(&[')']))
                {
                    self.unwrap_declaring(name, inner);
                }
                last = None;
                continue;
            }
            let Some(word) = self.argument(text != "let")? else {
                if text == "eval" && self.peek() == Some('(') {
                    self.note_at(1098, self.at);
                }
                if text == "let" && !matches!(self.peek(), Some('(' | '|' | '&' | '#')) {
                    self.quoted_arithmetic(last.unwrap_or_default());
                }
                self.sourced_nothing(&sourcing, name);
                return Ok(());
            };
            sourcing = self.sourcing(&sourcing, word);
            last = Some(word);
            if declares {
                self.mask_assigned(word);
            }
            if text == "builtin" && wrapped.is_none() {
                let inner = self.text_of(word);
                declares = DECLARING.contains(&inner.strip_prefix('\\').unwrap_or(&inner));
                wrapped = Some(word);
            }
            if text == "let" {
                self.sum_word(word);
            }
            if traps {
                self.trap(word);
                traps = false;
            }
        }
    }

    fn unwrap_declaring(&mut self, name: Word, inner: Word) {
        let escaped = |word: Word| self.char_at(word.start.wrapping_sub(1)) == Some('\\');
        let start = name.start - usize::from(escaped(name));
        self.fill(start, name.stop, ' ');
        if self.char_at(inner.start) == Some('\\') {
            self.fill(inner.start, inner.start + 1, ' ');
        }
    }

    fn timed(&mut self) -> bool {
        let start = self.at;
        if !self.sees_keyword("time") {
            return false;
        }
        self.at += 4;
        _ = self.space();
        let found = !matches!(self.peek(), Some('\n' | '#' | '-')) && self.starts_statement();
        if !found {
            self.at = start;
        }
        found
    }

    fn command_name(&mut self, first: bool) -> Res<Option<Word>> {
        if self.peek() == Some('\\')
            && self
                .look(1)
                .is_some_and(|c| c.is_alphanumeric() || c == '.')
        {
            self.at += 1;
        }
        self.keyword_case(first);
        self.argument(true)
    }

    fn after_pipe(&self) -> bool {
        let before = self.slice(0, self.at).iter().rev();
        let mut before = before.skip_while(|c| is_space(**c) || **c == '\n');
        match before.next() {
            Some('!') => true,
            Some('|') => before.next() != Some(&'|'),
            Some('&') => before.next() == Some(&'|'),
            _ => false,
        }
    }

    pub(super) fn keyword_case(&mut self, first: bool) {
        let length = self
            .rest()
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        if matches!(self.look(length), Some('!' | ':'))
            && let Some(word) = CLOSING
                .into_iter()
                .find(|word| word.len() == length && self.sees(word))
        {
            _ = self.keyword(word);
        }
        if length > 8 || self.look(length).is_some_and(|c| !ends_keyword(c)) {
            return;
        }
        let word: String = self.slice(self.at, self.at + length).iter().collect();
        if matches!(word.as_str(), "elseif" | "elsif") {
            self.note(1131, self.at, self.at + length);
        }
        let lower = word.to_ascii_lowercase();
        let kept = CLOSING.contains(&lower.as_str()) && self.after_pipe();
        if first && lower != word && KEYWORDS.contains(&lower.as_str()) && !kept {
            self.note_at(1081, self.at);
        }
    }

    fn argument(&mut self, checked: bool) -> Res<Option<Word>> {
        let notes = self.notes.len();
        if checked {
            self.keyword_as_word(&SWALLOWED);
        }
        let keyword = self.notes.len() > notes;
        let word = self.word()?;
        if keyword && self.slice(word.start, word.stop).iter().all(|c| *c != '\\') {
            self.plain_sign(word.start, word.stop);
        }
        if word.is_empty() {
            if self.peek() == Some('(') {
                self.note_at(1036, self.at);
            }
            return Ok(None);
        }
        Ok(Some(word))
    }

    pub(super) fn checked_word(&mut self) -> Res<Word> {
        self.keyword_as_word(&SWALLOWED);
        self.word()
    }

    pub(super) fn keyword_as_word(&mut self, words: &[&str]) {
        let read = self.unescaped(6);
        if words.iter().any(|word| *word == read) {
            self.note_at(1010, self.at);
        }
    }

    fn unescaped(&self, limit: usize) -> String {
        let mut read = String::new();
        let mut chars = self.rest().iter().copied();
        while let Some(c) = chars.next() {
            if c == '\\' {
                read.extend(chars.next().filter(|c| *c != '\n'));
            } else if ends_word(c) {
                break;
            } else {
                read.push(c);
            }
            if read.len() >= limit {
                break;
            }
        }
        read
    }

    pub(super) fn space_on_line(&mut self) -> Res<()> {
        _ = self.space();
        if self.peek() == Some('\n') && self.char_at(self.at - 1) == Some('\r') {
            drop(self.notes.pop());
            self.at -= 1;
            return Err(self.fail());
        }
        Ok(())
    }

    pub(super) fn redirect(&mut self) -> Res<bool> {
        let start = self.at;
        _ = self.descriptor();
        let op = self.at;
        let Some(length) = self.operator() else {
            self.at = start;
            return Ok(false);
        };
        self.within(op, |reader| {
            if length == 0 {
                return reader.heredoc(op);
            }
            let copies = reader.sees(">&") || reader.sees("<&");
            reader.at += length;
            reader.space_on_line()?;
            let digits = if copies {
                reader.eat_while(|c| c.is_ascii_digit())
            } else {
                0
            };
            if copies && (reader.eat("-") || digits > 0) {
                return Ok(());
            }
            if reader.comment() {
                return Err(reader.fail());
            }
            if reader.peek() == Some('(') {
                reader.note_at(1036, reader.at);
            }
            if !reader.checked_word()?.is_empty() {
                return Ok(());
            }
            Err(reader.fail())
        })?;
        Ok(true)
    }

    fn descriptor(&mut self) -> bool {
        if self.eat_while(|c| c.is_ascii_digit()) > 0 {
            return true;
        }
        if self.peek() == Some('&') && self.starts_statement() {
            self.at += 1;
            return true;
        }
        if self.peek() == Some('{') && self.look(1).is_some_and(is_name_start) {
            let start = self.at;
            self.at += 1;
            _ = self.eat_while(is_name);
            if self.eat("}") {
                return true;
            }
            self.at = start;
        }
        false
    }

    fn operator(&self) -> Option<usize> {
        for op in ["<<<", ">>", ">|", "<>", ">&", "<&"] {
            if self.sees(op) {
                return Some(op.len());
            }
        }
        if self.sees("<<") {
            return Some(0);
        }
        (matches!(self.peek(), Some('<' | '>')) && self.look(1) != Some('(')).then_some(1)
    }

    pub(super) fn function(&mut self) -> Res<bool> {
        let start = self.at;
        let length = self
            .rest()
            .iter()
            .take_while(|c| is_function_name(**c))
            .count();
        if length == 0 {
            return Ok(false);
        }
        let keyword = self.slice(start, start + length).iter().copied();
        let named = keyword.eq("function".chars()) && self.look(length).is_some_and(is_space);
        self.at += length;
        _ = self.space();
        if named || !self.parameters() {
            self.at = start;
            return Ok(false);
        }
        let body = self.within(start, Self::function_body)?;
        self.after_compound(body)?;
        Ok(true)
    }

    pub(super) fn parameters(&mut self) -> bool {
        if !self.eat("(") {
            return false;
        }
        _ = self.space();
        _ = self.comment();
        if self.eat(")") {
            return true;
        }
        let start = self.at;
        self.note_at(1065, start);
        _ = self.eat_while(|c| !matches!(c, ')' | '\n' | '{'));
        self.blank(start, self.at);
        self.eat(")")
    }

    pub(super) fn function_body(&mut self) -> Res<usize> {
        self.all_space()?;
        if !matches!(self.peek(), Some('{' | '(')) {
            self.note_at(1064, self.at);
            return Err(self.fail_at(self.at));
        }
        let start = self.at;
        _ = self.compound()?;
        Ok(start)
    }

    pub(super) fn assignment(&mut self) -> Res<bool> {
        let start = self.at;
        let repairs = self.repairs.lengths();
        if !self.peek().is_some_and(|c| c == '_' || c.is_alphabetic()) {
            return Ok(false);
        }
        _ = self.eat_while(|c| c == '_' || c.is_alphanumeric());
        let name = self.at;
        let mut subscripts = Vec::new();
        while self.peek() == Some('[') {
            let open = self.at;
            if self.attempt(Self::subscript).is_err() {
                self.at = start;
                return Ok(false);
            }
            subscripts.push((open + 1, self.at - 1));
        }
        self.at += self.after_continuations(0);
        let append = self.eat("+=");
        if !append && !self.eat("=") {
            self.repairs.truncate(repairs);
            self.at = start;
            return Ok(false);
        }
        if self.peek() == Some('=') && (append || self.look(1) != Some('=')) {
            self.note_at(1097, self.at);
        }
        let owner: String = self.slice(start, name).iter().collect();
        for (start, stop) in subscripts {
            self.key(&owner, start, stop);
        }
        let value = self.at;
        let blank = if self.sees("\\\n") { 2 } else { 0 };
        if self.look(blank).is_some_and(is_space) && self.space() {
            if self.gap() {
                if !matches!(self.slice(start, name), ['I', 'F', 'S']) {
                    let end = self.at;
                    self.note(1007, value, end);
                }
            } else {
                self.at = value;
            }
            return Ok(true);
        }
        if matches!(self.peek(), Some('<' | '>')) && self.look(1) != Some('(') {
            return self.within(start, |reader| Err(reader.fail()));
        }
        self.within(start, Self::value)?;
        Ok(true)
    }

    fn plain_index(&mut self) {
        let start = self.at;
        if self.peek().is_some_and(is_name_start) {
            _ = self.eat_while(is_name);
            if self.peek() == Some('[') {
                self.plain_mark(self.at);
            }
        }
        self.at = start;
    }

    fn gap(&self) -> bool {
        let ends = |c| matches!(c, '\n' | ';' | '&' | '|' | ')' | '#');
        self.sees_directive() || self.peek().is_some_and(|c| !ends(c))
    }

    fn value(&mut self) -> Res<()> {
        let skipped = self.after_continuations(0);
        if self.look(skipped) == Some('(') {
            self.at += skipped;
        }
        if self.peek() == Some('(') {
            return self.array();
        }
        let start = self.at;
        if self.comment() {
            self.repairs.force();
            self.blank(start, self.at);
            return Ok(());
        }
        self.checked_word().map(|_| ())
    }

    fn subscript(&mut self) -> Res<()> {
        self.at += 1;
        let mut depth = 1;
        let mut lines = Vec::new();
        while let Some(c) = self.peek() {
            match c {
                '[' => {
                    depth += 1;
                    self.at += 1;
                }
                ']' => {
                    depth -= 1;
                    self.at += 1;
                    if depth == 0 {
                        for line in lines {
                            self.fill(line, line + 1, ' ');
                        }
                        return Ok(());
                    }
                }
                '\'' | '"' | '$' | '`' | '\\' => {
                    _ = self.part(c)?;
                }
                '\n' if lines.len() > 50 => return Err(self.fail()),
                '\n' => {
                    lines.push(self.at);
                    self.at += 1;
                }
                _ => self.at += 1,
            }
        }
        Err(self.fail())
    }

    pub(super) fn array(&mut self) -> Res<()> {
        let start = self.at;
        if self.sees("((") {
            self.note_at(1116, start);
        }
        let before = self.slice(0, start);
        let stop = before.iter().rposition(|c| !matches!(c, '=' | '+'));
        let named = before.get(..=stop.unwrap_or(0)).unwrap_or_default();
        let from = named
            .iter()
            .rposition(|c| !is_name(*c))
            .map_or(0, |at| at + 1);
        let name: String = named.iter().skip(from).collect();
        self.within(start, |reader| {
            reader.at += 1;
            loop {
                reader.all_space()?;
                if reader.eat(")") {
                    return Ok(());
                }
                if reader.sees_directive() {
                    reader.rest_of_line();
                } else {
                    reader.element(&name)?;
                }
            }
        })
    }

    fn nested_array(&mut self) -> Res<()> {
        let start = self.at;
        self.nested += 1;
        let read = self.array();
        self.nested -= 1;
        read?;
        self.fill(start, start + 1, ' ');
        self.fill(self.at - 1, self.at, ' ');
        Ok(())
    }

    fn sets_nested(&self, close: usize) -> bool {
        let mut at = close;
        while self.char_at(at) == Some('[') {
            let Some(length) = self.slice(at, self.end_at()).iter().position(|c| *c == ']') else {
                return false;
            };
            at += length + 1;
        }
        at > close && matches!(self.char_at(at), Some('=' | '+'))
    }

    fn element(&mut self, owner: &str) -> Res<()> {
        let start = self.at;
        if self.peek() == Some('(') {
            return self.nested_array();
        }
        if self.peek() == Some('[') {
            let repairs = self.repairs.lengths();
            let read = self.attempt(Self::subscript).is_ok();
            let close = self.at;
            if read && (self.eat("=") || self.eat("+=")) {
                if self.nested > 0 {
                    self.mask_with(start + 1, close - 1, '0');
                } else {
                    self.key(owner, start + 1, close - 1);
                }
                if self.peek() == Some('(') {
                    return self.nested_array();
                }
                if self.peek() == Some('#') {
                    self.repairs.force();
                    self.fill(self.at, self.at + 1, '0');
                }
                return self.checked_word().map(|_| ());
            }
            self.at = start;
            self.repairs.truncate(repairs);
            if read
                && self
                    .look(1)
                    .is_none_or(|c| is_space(c) || matches!(c, ')' | '\n'))
            {
                self.plain_mark(start);
            } else if !read || !self.sets_nested(close) {
                self.fill(start, start + 1, MASK);
            }
        }
        let word = self.checked_word()?;
        if word.is_empty() {
            return Err(self.fail());
        }
        if self.nested > 0 {
            for at in self.bare(word.start, word.stop) {
                if self.char_at(at) == Some('=') {
                    self.fill(at, at + 1, MASK);
                }
            }
        }
        if self.peek() == Some('(') {
            self.note_at(1036, self.at);
        }
        Ok(())
    }
}
