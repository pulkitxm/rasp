use super::word::ends_word;
use super::{Fail, Reader, Res, is_name, is_name_start, is_space};

pub(super) const CLOSING_WORDS: &[&str] = &["then", "elif", "else", "fi", "do", "done", "esac"];

const OPENERS: [&str; 7] = ["if", "while", "until", "for", "select", "case", "function"];

impl Reader {
    fn tried(&self, words: &[&str]) -> usize {
        words
            .iter()
            .map(|word| {
                let same = self.rest().iter().zip(word.chars());
                same.take_while(|(c, w)| c.eq_ignore_ascii_case(w)).count()
            })
            .max()
            .unwrap_or_default()
    }

    fn follows_test(&self) -> bool {
        let before = self.slice(0, self.at);
        before.iter().rev().find(|c| !is_space(**c)) == Some(&']')
    }

    pub(super) fn miscased(&mut self, words: &[&str]) {
        let word: String = self.rest().iter().take_while(|c| !ends_word(**c)).collect();
        if words
            .iter()
            .any(|w| word != *w && word.eq_ignore_ascii_case(w))
        {
            self.note_at(1081, self.at);
        }
    }

    fn stuck_near(&mut self, words: &[&str]) -> Fail {
        let start = self.at;
        let tested = self.follows_test();
        if tested && (self.sees_keyword("else") || self.sees_keyword("elif")) {
            return self.fail_at(start + 1);
        }
        if tested && self.closing_word().is_some() {
            let begun = words.contains(&"done") && self.sees("done");
            return self.fail_at(start + if begun { 2 } else { 0 });
        }
        if self.closing_word().is_some() || self.sees_directive() {
            return self.stuck();
        }
        if tested && self.peek() == Some('}') {
            return self.fail_at(start);
        }
        if self.eat("{") {
            if self.peek().is_some_and(is_name_start) {
                _ = self.eat_while(is_name);
                _ = self.eat("}");
            } else if !tested {
                _ = self.space();
            }
            _ = self.comment();
            return self.fail_at(self.at);
        }
        match self.tried(if tested { CLOSING_WORDS } else { words }) {
            0 => self.stuck(),
            tried => self.fail_at(start + tried),
        }
    }

    pub(super) fn compound(&mut self) -> Res<bool> {
        let start = self.at;
        match self.peek() {
            Some('{') => self.within(start, Self::group_of_commands)?,
            Some('(') if self.look(1) == Some('(') => self.arithmetic_or_subshell()?,
            Some('(') => self.within(start, Self::subshell)?,
            Some('[') => self.within(start, Self::test)?,
            Some('@') if self.sees("@test ") => self.within(start, Self::named_test)?,
            _ => return self.clause(),
        }
        Ok(true)
    }

    fn clause(&mut self) -> Res<bool> {
        let start = self.at;
        if self.keyword("if") {
            self.within(start, |reader| reader.if_clause(start))?;
        } else if self.keyword("while") || self.keyword("until") {
            self.within(start, |reader| reader.while_clause(start))?;
        } else if self.keyword("for") {
            self.within(start, |reader| reader.for_clause(start))?;
        } else if self.keyword("select") {
            self.within(start, |reader| reader.select_clause(start))?;
        } else if self.keyword("case") {
            self.within(start, Self::case_clause)?;
        } else if self.sees_keyword("function") && self.look(8) != Some('[') {
            return self.function_clause();
        } else if self.sees_keyword("coproc") {
            return self.deeper(Self::coproc);
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    pub(super) fn named_test(&mut self) -> Res<()> {
        self.at += 5;
        let length = self.rest().iter().take_while(|c| **c != '\n').count();
        let line = self.slice(self.at, self.at + length);
        let brace = line
            .iter()
            .enumerate()
            .rev()
            .find(|(at, c)| {
                **c == '{' && at.checked_sub(1).and_then(|before| line.get(before)) == Some(&' ')
            })
            .map(|(at, _)| at);
        let Some(brace) = brace else {
            _ = self.space();
            return Err(self.fail());
        };
        self.fill(self.at + 1, self.at + brace - 1, '_');
        self.at += brace;
        let start = self.at;
        self.within(start, Self::group_of_commands)
    }

    fn group_of_commands(&mut self) -> Res<()> {
        let start = self.at;
        self.at += 1;
        if !self.space() && !matches!(self.peek(), None | Some('\n' | '(' | '#')) {
            self.note_at(1054, self.at);
            self.plain_mark(start);
        }
        self.all_space()?;
        if self.peek() == Some('}') {
            self.note_at(1055, self.at);
            return Err(self.stuck());
        }
        self.list()?;
        self.all_space()?;
        if self.eat("}") {
            if self.peek().is_some_and(char::is_alphanumeric) {
                self.plain_mark(self.at);
            }
            return Ok(());
        }
        self.note_at(1056, self.at);
        Err(self.stuck_near(&["esac"]))
    }

    pub(super) fn subshell(&mut self) -> Res<()> {
        self.at += 1;
        self.all_space()?;
        self.list()?;
        self.all_space()?;
        if self.eat(")") {
            Ok(())
        } else {
            Err(self.stuck_near(&["esac"]))
        }
    }

    fn condition(&mut self) -> Res<()> {
        self.all_space()?;
        self.list()?;
        self.all_space()
    }

    fn if_clause(&mut self, start: usize) -> Res<()> {
        self.branch(start, true)?;
        loop {
            let at = self.at;
            if !self.keyword("elif") {
                break;
            }
            self.within(at, |reader| reader.branch(at, false))?;
        }
        let at = self.at;
        if self.keyword("else") {
            self.within(at, |reader| {
                let after = reader.at;
                _ = reader.space();
                if reader.peek() == Some(';') && reader.look(1) != Some(';') {
                    reader.note_at(1053, reader.at);
                    reader.fill(reader.at, reader.at + 1, ' ');
                    reader.at += 1;
                } else if reader.sees_keyword("if") && reader.at > after {
                    reader.note_at(1075, at);
                }
                reader.body(1048)
            })?;
        }
        if self.keyword("fi") {
            return Ok(());
        }
        self.note_at(1046, start);
        self.note_at(1047, self.at);
        Err(self.stuck_near(&["elif", "else", "fi", "esac"]))
    }

    fn branch(&mut self, start: usize, first: bool) -> Res<()> {
        self.condition()?;
        let at = self.at;
        if !self.keyword("then") {
            if self.sees_keyword("fi") || self.sees_keyword("else") || self.sees_keyword("elif") {
                self.note_at(1049, start);
            }
            if first {
                self.note_at(1050, at);
            }
            return Err(self.stuck_near(&["then", "elif", "else", "fi", "esac"]));
        }
        if first {
            self.within(at, |reader| reader.then_body(1051))
        } else {
            self.then_body(1052)
        }
    }

    fn then_body(&mut self, code: u16) -> Res<()> {
        _ = self.space();
        if self.peek() == Some(';') && self.look(1) != Some(';') {
            self.note_at(code, self.at);
            self.fill(self.at, self.at + 1, ' ');
            self.at += 1;
        }
        self.body(1048)
    }

    fn body(&mut self, empty: u16) -> Res<()> {
        self.all_space()?;
        if self.closing_word().is_some() {
            if ["else", "elif", "fi"]
                .iter()
                .any(|word| self.sees_keyword(word))
            {
                self.note_at(empty, self.at);
            }
            return Err(self.stuck());
        }
        self.list()?;
        self.all_space()
    }

    fn while_clause(&mut self, start: usize) -> Res<()> {
        self.condition()?;
        self.do_group(start, 5)
    }

    fn do_group(&mut self, head: usize, width: usize) -> Res<()> {
        let start = self.at;
        let after_command = width == 5 && self.peek().is_some_and(|c| !ends_word(c));
        if !self.keyword("do") {
            let done = self.sees_keyword("done");
            if done {
                self.note(1057, head, head + width);
            }
            self.note_at(1058, start);
            if !after_command {
                self.miscased(&["do", "done"]);
            }
            return Err(match (width, done) {
                (5, _) => self.stuck_near(&["do", "done", "esac"]),
                (_, true) => self.fail_at(start + 2),
                _ if self.sees(";;") => self.stuck(),
                _ => self.fail_at(start + self.tried(&["do", "done"])),
            });
        }
        _ = self.space();
        if self.peek() == Some(';') && self.look(1) != Some(';') {
            self.note_at(1059, self.at);
            self.fill(self.at, self.at + 1, ' ');
            self.at += 1;
        }
        self.all_space()?;
        if self.sees_keyword("done") {
            self.note(1060, start, start + 2);
            return Err(self.stuck());
        }
        self.list()?;
        self.all_space()?;
        if self.keyword("done") {
            return Ok(());
        }
        self.note(1061, start, start + 2);
        self.note_at(1062, self.at);
        Err(self.stuck_near(&["do", "done", "esac"]))
    }

    fn for_clause(&mut self, head: usize) -> Res<()> {
        _ = self.space();
        if self.peek() == Some('(') {
            let start = self.at;
            return self.within(start, |reader| {
                reader.for_arithmetic()?;
                _ = reader.space();
                _ = !reader.sees(";;") && reader.eat(";");
                reader.all_space()?;
                reader.loop_body(head)
            });
        }
        self.loop_over_words(head)
    }

    fn for_arithmetic(&mut self) -> Res<()> {
        self.arithmetic_parenthesis('(')?;
        for last in [false, false, true] {
            self.arithmetic_space()?;
            if !matches!(self.peek(), Some(';' | ')')) {
                self.arithmetic_sequence()?;
            }
            if !self.eat(if last { ")" } else { ";" }) {
                return Err(self.fail());
            }
        }
        self.at -= 1;
        self.arithmetic_parenthesis(')')
    }

    fn arithmetic_parenthesis(&mut self, sign: char) -> Res<()> {
        self.at += 1;
        let gap = self.at;
        let spaced = self.space();
        if self.peek() != Some(sign) {
            self.note_at(1137, gap);
            _ = self.comment();
            return Err(self.fail());
        }
        if spaced {
            self.note(1138, gap, self.at);
            self.fill(gap, gap + 1, sign);
            self.fill(self.at, self.at + 1, ' ');
        }
        self.at += 1;
        Ok(())
    }

    fn loop_body(&mut self, head: usize) -> Res<()> {
        if self.peek() == Some('{') {
            let start = self.at;
            return self.within(start, Self::group_of_commands);
        }
        self.do_group(head, 3)
    }

    fn select_clause(&mut self, head: usize) -> Res<()> {
        _ = self.space();
        if self.comment() || !self.peek().is_some_and(is_name_start) {
            return Err(self.fail_at(self.at));
        }
        _ = self.eat_while(is_name);
        _ = self.space();
        let named = self.at;
        self.all_space()?;
        self.miscased(&["in"]);
        let split = self.slice(named, self.at).contains(&'\n');
        if !split && self.sees("in") && !self.look(2).is_some_and(is_name) {
            self.at += 2;
            self.end_of_in()?;
            self.loop_words()?;
        } else if self.sees(";;") {
            return Err(self.stuck());
        } else if self.eat(";") {
            self.all_space()?;
        } else if !split {
            return Err(self.fail_at(self.at + self.tried(&["in"])));
        }
        self.do_group(head, 6)
    }

    fn loop_over_words(&mut self, head: usize) -> Res<()> {
        _ = self.space();
        if self.comment() {
            return Err(self.fail());
        }
        if self.peek() == Some('$') {
            self.note_at(1086, self.at);
            self.repairs.force();
            self.fill(self.at, self.at + 1, ' ');
            self.at += 1;
        }
        if !self.peek().is_some_and(is_name_start) {
            return Err(self.fail_at(self.at));
        }
        _ = self.eat_while(is_name);
        self.all_space()?;
        if self.sees("in") && !self.look(2).is_some_and(is_name) {
            self.at += 2;
            let at = self.at - 2;
            if let Err(fail) = self.end_of_in() {
                self.note_at(1058, at);
                return Err(fail);
            }
            self.loop_words()?;
        } else {
            let tried = self.tried(&["in"]);
            if tried > 0 {
                self.miscased(&["in"]);
                self.note_at(1058, self.at);
                return Err(self.fail_at(self.at + tried));
            }
            if !self.sees(";;") {
                _ = self.eat(";");
                self.all_space()?;
            }
        }
        self.loop_body(head)
    }

    fn end_of_in(&mut self) -> Res<()> {
        let skipped = self.after_continuations(0);
        if self.peek() == Some('#') {
            self.note_at(1099, self.at);
            self.blank_line(self.at);
        } else if self.peek() == Some('[') {
            self.note_at(1069, self.at);
            self.plain_sign(self.at - 2, self.at);
        } else if !self.keyword_ends(0) {
            return Err(self.fail_at(self.at + skipped));
        }
        Ok(())
    }

    fn loop_words(&mut self) -> Res<()> {
        loop {
            self.space_and_comment(false)?;
            match self.peek() {
                Some(';') => {
                    if self.look(1) == Some(';') {
                        return Ok(());
                    }
                    self.at += 1;
                    return self.all_space();
                }
                Some('\n') => return self.all_space(),
                _ if self.sees("\r\n") => return self.all_space(),
                _ => {}
            }
            let start = self.at;
            if self.sees_keyword("do") {
                self.note_at(1063, start);
                if start > 0 && self.char_at(start - 1).is_some_and(is_space) {
                    self.fill(start - 1, start, ';');
                }
                return Ok(());
            }
            if self.sees("DO") && self.look(2).is_none_or(ends_word) {
                self.note_at(1081, start);
            }
            if self.checked_word()?.is_empty() {
                if self.peek() == Some('(') {
                    self.note_at(1036, start);
                } else if matches!(self.peek(), Some('<' | '>')) {
                    self.note_at(1058, start);
                    return Err(self.fail());
                }
                return Ok(());
            }
        }
    }

    fn case_clause(&mut self) -> Res<()> {
        _ = self.space();
        if self.comment() {
            return Err(self.fail());
        }
        if self.checked_word()?.is_empty() {
            if self.peek() == Some('(') {
                self.note_at(1036, self.at);
            }
            return Err(self.fail());
        }
        if self.peek() == Some('(') {
            self.note_at(1036, self.at);
        }
        let glued = matches!(self.peek(), Some('<' | '>'));
        self.all_space()?;
        if !self.sees("in") {
            self.miscased(&["in"]);
            let tried = self.tried(&["in"]);
            return Err(self.fail_at(self.at + tried + usize::from(glued)));
        }
        self.at += 2;
        self.end_of_in()?;
        _ = self.space();
        if self.sees_directive() {
            self.note_at(1126, self.at);
            self.rest_of_line();
        }
        loop {
            self.all_space()?;
            self.leading_operator();
            if self.keyword("esac") {
                return Ok(());
            }
            if self.done() {
                return Err(self.fail());
            }
            if self.sees_directive() {
                self.note_at(1124, self.at);
            }
            let opens = self.look(usize::from(matches!(self.peek(), Some('<' | '>'))));
            if opens != Some('(') && self.peek().is_some_and(ends_word) {
                return Err(self.fail());
            }
            let start = self.at;
            if self.within(start, Self::case_item)? {
                continue;
            }
            self.all_space()?;
            if self.keyword("esac") {
                return Ok(());
            }
            return Err(self.stuck());
        }
    }

    fn case_item(&mut self) -> Res<bool> {
        _ = self.eat("(");
        let first = self.at;
        let mut glued;
        loop {
            _ = self.space();
            let start = self.at;
            let word: String = self.slice(self.at, self.at + 4).iter().collect();
            if word != "esac" && word.eq_ignore_ascii_case("esac") {
                self.note_at(1081, self.at);
            }
            self.keyword_as_word(&["esac"]);
            let word = self.word()?;
            if self.peek() == Some('(') {
                self.note_at(1036, self.at);
            }
            if word.is_empty() {
                return Err(self.fail());
            }
            glued = start == first && matches!(self.peek(), Some('<' | '>'));
            _ = self.space();
            if !self.eat("|") {
                break;
            }
        }
        if !self.eat(")") {
            self.note_at(1085, self.at);
            return Err(self.fail_at(self.at + usize::from(glued)));
        }
        self.all_space()?;
        self.leading_operator();
        self.separated = true;
        let filled = self.sees_directive() || self.starts_statement();
        if filled {
            self.list()?;
            self.all_space()?;
        }
        if self.eat(";;&") || self.eat(";;") || self.eat(";&") {
            return Ok(true);
        }
        if self.sees_keyword("esac") {
            return Ok(false);
        }
        if self.peek() == Some(')') && filled {
            self.note_at(1074, self.at);
            return Err(self.stuck());
        }
        Err(self.stuck_near(&["esac"]))
    }

    fn function_clause(&mut self) -> Res<bool> {
        let start = self.at;
        if self.look(8) == Some('\\') {
            return Ok(false);
        }
        self.at += 8;
        if self.space() || self.eat("\n") {
            _ = self.space();
        }
        self.fill(start + 8, self.at, ' ');
        let name = self.at;
        while self
            .peek()
            .is_some_and(|c| !ends_word(c) && !"'\"$`\\{}#~%".contains(c))
        {
            self.at += 1;
        }
        if self.at == name {
            self.at = start;
            self.plain_sign(start, start + 8);
            return Ok(false);
        }
        if self.peek() == Some('{') {
            self.note_at(1095, self.at);
            self.plain_mark(self.at);
        }
        let after = self.at;
        _ = self.space();
        if self.peek() == Some('(') && !self.parameters() {
            self.at = start;
            self.plain_sign(start, start + 8);
            return Ok(false);
        }
        self.at = after;
        let body = self.within(start, |reader| {
            _ = reader.space();
            if reader.peek() == Some('(') {
                _ = reader.parameters();
            }
            reader.function_body()
        })?;
        self.after_compound(body)?;
        Ok(true)
    }

    fn coproc(&mut self) -> Res<bool> {
        let head = self.at;
        self.at += 6;
        if !self.space() || self.peek() == Some('(') {
            if matches!(self.peek(), None | Some('\n' | ';')) {
                self.plain_sign(head, self.at);
            }
            self.at = head;
            return Ok(false);
        }
        self.within(head, |reader| {
            if reader.comment() {
                return Err(reader.fail());
            }
            match reader.peek() {
                None | Some('|' | ';' | '\n') => Err(reader.fail()),
                Some('&') if reader.look(1) != Some('>') => Err(reader.fail_at(reader.at + 1)),
                _ => Ok(()),
            }
        })?;
        let start = self.at;
        let offset = self.offset(start);
        let known = self.simple_coprocs.contains(&offset);
        let end = self.offset(self.end_at());
        let mut unclosed = false;
        self.open_coprocs.push(end);
        let mut body = |reader: &mut Self, read: fn(&mut Self) -> Res<bool>| {
            reader.noting(|reader| {
                let read = read(reader);
                unclosed |= matches!(read, Err(fail) if fail.at == end);
                read
            })
        };
        let mut read = !known && self.peek() != Some('[') && body(self, Self::compound);
        let direct = read;
        if !known && !read {
            read = body(self, Self::function) || body(self, Self::named_compound);
        }
        _ = self.open_coprocs.pop();
        if direct {
            self.after_compound(start)?;
        }
        if !read {
            _ = self.simple_coprocs.insert(offset);
            if unclosed && self.open_coprocs.last() == Some(&end) {
                self.at = self.end_at();
                return Ok(true);
            }
            self.opener_as_word();
            _ = self.eat_while(|c| !ends_word(c));
            if self.space() {
                self.opener_as_word();
            }
            self.at = start;
            self.within(start, Self::simple)?;
        }
        Ok(true)
    }

    fn opener_as_word(&mut self) {
        let keyword = OPENERS.iter().find(|word| self.sees_keyword(word));
        let length = if self.sees("[[") {
            2
        } else if self.sees("{") && self.keyword_ends(1) {
            1
        } else {
            keyword.map_or(0, |word| word.len())
        };
        if length > 0 {
            self.plain_sign(self.at, self.at + length);
        }
    }

    pub(super) fn noting(&mut self, read: impl FnOnce(&mut Self) -> Res<bool>) -> bool {
        let before = self.notes.len();
        let mut notes = Vec::new();
        let read = self.attempt(|reader| {
            let read = read(reader);
            if read.is_err() {
                notes = reader.notes.split_off(before.min(reader.notes.len()));
            }
            read
        });
        self.notes.append(&mut notes);
        read.unwrap_or_default()
    }

    fn named_compound(&mut self) -> Res<bool> {
        let start = self.at;
        if self.attempt(Self::assignment)? {
            return Err(self.fail());
        }
        _ = self.word()?;
        if self.at == start || !self.space() {
            return Err(self.fail());
        }
        let body = self.at;
        let word = self.peek() == Some('[') || self.sees_keyword("coproc");
        if word || !self.compound()? {
            return Err(self.fail());
        }
        self.after_compound(body)?;
        if self.char_at(start) == Some('{') {
            self.plain_sign(start, start + 1);
        }
        Ok(true)
    }
}
