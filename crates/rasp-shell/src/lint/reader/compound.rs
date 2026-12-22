use super::word::ends_word;
use super::{Reader, Res, is_name, is_name_start, is_space};

impl Reader {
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
        } else if self.sees_keyword("function") {
            return self.function_clause();
        } else if self.sees_keyword("coproc") {
            return self.coproc();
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
        self.at += 1;
        if !self.space() && !matches!(self.peek(), None | Some('\n' | '(' | '#')) {
            self.note_at(1054, self.at);
        }
        self.all_space()?;
        if self.peek() == Some('}') {
            self.note_at(1055, self.at);
            return Err(self.stuck());
        }
        self.list()?;
        self.all_space()?;
        if self.eat("}") {
            return Ok(());
        }
        self.note_at(1056, self.at);
        Err(self.stuck())
    }

    pub(super) fn subshell(&mut self) -> Res<()> {
        self.at += 1;
        self.all_space()?;
        self.list()?;
        self.all_space()?;
        if self.eat(")") {
            Ok(())
        } else {
            Err(self.stuck())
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
        Err(self.stuck())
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
            return Err(self.stuck());
        }
        if first {
            self.within(at, Self::then_body)
        } else {
            self.then_body()
        }
    }

    fn then_body(&mut self) -> Res<()> {
        _ = self.space();
        if self.peek() == Some(';') && self.look(1) != Some(';') {
            self.note_at(1051, self.at);
            self.at += 1;
        }
        self.body(1048)
    }

    fn body(&mut self, empty: u16) -> Res<()> {
        self.all_space()?;
        if self.closing_word().is_some() {
            self.note_at(empty, self.at);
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
        if !self.keyword("do") {
            let done = self.sees_keyword("done");
            if done {
                self.note(1057, head, head + width);
            }
            self.note_at(1058, start);
            return Err(match (width, done) {
                (5, _) => self.stuck(),
                (_, true) => self.fail_at(start + 2),
                _ => {
                    self.fail_at(start + usize::from(matches!(self.peek(), Some('d' | '<' | '>'))))
                }
            });
        }
        _ = self.space();
        if self.peek() == Some(';') && self.look(1) != Some(';') {
            self.note_at(1059, self.at);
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
        Err(self.stuck())
    }

    fn for_clause(&mut self, head: usize) -> Res<()> {
        _ = self.space();
        if self.peek() == Some('(') {
            let start = self.at;
            return self.within(start, |reader| {
                reader.for_arithmetic()?;
                _ = reader.space();
                _ = reader.eat(";");
                reader.all_space()?;
                reader.loop_body(head)
            });
        }
        self.loop_over_words(head)
    }

    fn for_arithmetic(&mut self) -> Res<()> {
        if !self.eat("((") {
            self.at += 1;
            self.note_at(1137, self.at);
            return Err(self.fail());
        }
        for last in [false, false, true] {
            self.arithmetic_space()?;
            if !matches!(self.peek(), Some(';' | ')')) {
                self.arithmetic_sequence()?;
            }
            if !self.eat(if last { ")" } else { ";" }) {
                return Err(self.fail());
            }
        }
        if self.peek() != Some(')') {
            self.note_at(1137, self.at);
            _ = self.space();
        }
        if self.eat(")") {
            Ok(())
        } else {
            Err(self.fail())
        }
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
        if !self.peek().is_some_and(is_name_start) {
            return Err(self.fail());
        }
        _ = self.eat_while(is_name);
        self.all_space()?;
        if self.sees("in") && !self.look(2).is_some_and(is_name) {
            self.at += 2;
            if self.peek().is_some_and(|c| !ends_word(c)) {
                return Err(self.fail());
            }
            self.loop_words()?;
        } else if self.eat(";") {
            self.all_space()?;
        } else if self.char_at(self.at - 1) != Some('\n') {
            return Err(self.fail_at(self.at + usize::from(self.peek() == Some('i'))));
        }
        self.do_group(head, 6)
    }

    fn loop_over_words(&mut self, head: usize) -> Res<()> {
        _ = self.space();
        if self.peek() == Some('$') {
            self.note_at(1086, self.at);
            self.at += 1;
        }
        if !self.peek().is_some_and(is_name_start) {
            return Err(self.fail());
        }
        _ = self.eat_while(is_name);
        self.all_space()?;
        if self.sees("in") && !self.look(2).is_some_and(is_name) {
            self.at += 2;
            if self.peek().is_some_and(|c| !ends_word(c)) {
                self.note_at(1058, self.at - 2);
                return Err(self.fail());
            }
            self.loop_words()?;
        } else {
            if self.peek() == Some('i') {
                self.note_at(1058, self.at);
                return Err(self.fail_at(self.at + if self.sees("in") { 2 } else { 1 }));
            }
            _ = self.eat(";");
            self.all_space()?;
        }
        self.loop_body(head)
    }

    fn loop_words(&mut self) -> Res<()> {
        loop {
            self.space_and_comment()?;
            match self.peek() {
                Some(';') => {
                    self.at += 1;
                    return self.all_space();
                }
                Some('\n') => return self.all_space(),
                _ => {}
            }
            let start = self.at;
            if self.sees_keyword("do") {
                self.note_at(1063, start);
                return Ok(());
            }
            if self.sees("DO") && self.look(2).is_none_or(ends_word) {
                self.note_at(1081, start);
            }
            if self.checked_word()?.is_empty() {
                if self.peek() == Some('(') {
                    self.note_at(1036, start);
                }
                return Ok(());
            }
        }
    }

    fn case_clause(&mut self) -> Res<()> {
        _ = self.space();
        if self.checked_word()?.is_empty() {
            if self.peek() == Some('(') {
                self.note_at(1036, self.at);
            }
            return Err(self.fail());
        }
        self.all_space()?;
        if !self.sees("in") {
            return Err(self.fail_at(self.at + usize::from(self.peek() == Some('i'))));
        }
        self.at += 2;
        if self
            .peek()
            .is_some_and(|c| !is_space(c) && !matches!(c, '\n' | '\r' | '(' | ';' | '#'))
        {
            return Err(self.fail());
        }
        _ = self.space();
        if self.sees_directive() {
            self.note_at(1126, self.at);
            self.rest_of_line();
        }
        loop {
            self.all_space()?;
            if self.keyword("esac") {
                return Ok(());
            }
            if self.done() {
                return Err(self.fail());
            }
            if self.sees_directive() {
                self.note_at(1124, self.at);
            }
            if !matches!(self.peek(), Some('(')) && self.peek().is_some_and(ends_word) {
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
        loop {
            _ = self.space();
            let word: String = self.slice(self.at, self.at + 4).iter().collect();
            if word != "esac" && word.eq_ignore_ascii_case("esac") {
                self.note_at(1081, self.at);
            }
            self.keyword_as_word(&["esac"]);
            if self.word()?.is_empty() {
                return Err(self.fail());
            }
            _ = self.space();
            if !self.eat("|") {
                break;
            }
        }
        if !self.eat(")") {
            self.note_at(1085, self.at);
            return Err(self.fail());
        }
        self.all_space()?;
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
            return Err(self.fail());
        }
        Err(self.stuck())
    }

    fn function_clause(&mut self) -> Res<bool> {
        let start = self.at;
        self.at += 8;
        _ = self.space();
        let name = self.at;
        while self.peek().is_some_and(|c| {
            !ends_word(c) && !matches!(c, '\'' | '"' | '$' | '`' | '\\' | '{' | '}')
        }) {
            self.at += 1;
        }
        if self.at == name && self.peek() != Some('(') {
            self.at = start;
            return Ok(false);
        }
        if self.peek() == Some('{') {
            self.note_at(1095, self.at);
        }
        self.within(start, |reader| {
            _ = reader.space();
            if reader.peek() == Some('(') {
                _ = reader.parameters();
            }
            reader.function_body()
        })?;
        Ok(true)
    }

    fn coproc(&mut self) -> Res<bool> {
        self.at += 6;
        _ = self.space();
        let start = self.at;
        if self.peek().is_some_and(is_name_start) {
            _ = self.eat_while(is_name);
            _ = self.space();
            if !matches!(self.peek(), Some('{' | '(')) {
                self.at = start;
            }
        }
        if self.starts_statement() && self.peek() != Some('\n') {
            self.pipeline()?;
        }
        Ok(true)
    }
}
