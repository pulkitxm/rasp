use super::{Halt, Reader, Step};

impl Reader<'_> {
    pub(super) fn compound(&mut self) -> Step<bool> {
        if self.starts_with("((") && self.arithmetic_command()? {
            return Ok(true);
        }
        if self.eat("(") {
            return self.group(")").map(|()| true);
        }
        if self.eat_keyword("{") {
            return self.group("}").map(|()| true);
        }
        if self.eat_keyword("[[") {
            return self.condition("]]").map(|()| true);
        }
        if self.eat_keyword("[") {
            return self.condition("]").map(|()| true);
        }
        self.keyword_compound()
    }

    fn keyword_compound(&mut self) -> Step<bool> {
        if self.eat_keyword("if") {
            self.if_clause()?;
        } else if self.eat_keyword("while") || self.eat_keyword("until") {
            self.body("do")?;
            self.body("done")?;
        } else if self.eat_keyword("for") || self.eat_keyword("select") {
            self.for_clause()?;
        } else if self.eat_keyword("case") {
            self.case_clause()?;
        } else if self.eat_keyword("function") {
            self.function_clause()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn arithmetic_command(&mut self) -> Step<bool> {
        let start = self.position;
        let known = self.commands.len();
        self.advance(1);
        if self.nested(|reader| reader.balanced('(', ')')).is_ok() && self.eat(")") {
            return Ok(true);
        }
        self.retry_from(start, known)?;
        Ok(false)
    }

    fn group(&mut self, close: &str) -> Step<()> {
        let any = self.nested(Self::list)?;
        let closed = if close == ")" {
            self.eat(close)
        } else {
            self.eat_keyword(close)
        };
        if any && closed {
            Ok(())
        } else {
            Err(Halt::Fatal)
        }
    }

    fn body(&mut self, close: &str) -> Step<()> {
        let any = self.nested(Self::list)?;
        if any && self.eat_keyword(close) {
            Ok(())
        } else {
            Err(Halt::Fatal)
        }
    }

    fn if_clause(&mut self) -> Step<()> {
        self.body("then")?;
        loop {
            if !self.nested(Self::list)? {
                return Err(Halt::Fatal);
            }
            if self.eat_keyword("fi") {
                return Ok(());
            }
            if self.eat_keyword("elif") {
                self.body("then")?;
            } else if self.eat_keyword("else") {
                return self.body("fi");
            } else {
                return Err(Halt::Fatal);
            }
        }
    }

    fn for_clause(&mut self) -> Step<()> {
        self.skip_blanks();
        if self.starts_with("((") {
            self.advance(1);
            self.balanced('(', ')')?;
            if !self.eat(")") {
                return Err(Halt::Fatal);
            }
        } else {
            let _ = self.word()?;
            self.skip_newlines()?;
            if self.eat_keyword("in") {
                self.words_until_separator()?;
            }
        }
        self.skip_blanks();
        let _ = self.eat(";");
        self.skip_newlines()?;
        if self.eat_keyword("do") {
            self.body("done")
        } else if self.eat_keyword("{") {
            self.group("}")
        } else {
            Err(Halt::Fatal)
        }
    }

    fn words_until_separator(&mut self) -> Step<()> {
        loop {
            self.skip_blanks();
            match self.peek() {
                Some(';' | '\n') => return Ok(()),
                None | Some('&' | '|' | '(' | ')') => return Err(Halt::Fatal),
                Some('<' | '>') if self.at(1) != Some('(') => return Err(Halt::Fatal),
                Some(_) => {
                    let _ = self.word()?;
                }
            }
        }
    }

    fn case_clause(&mut self) -> Step<()> {
        self.skip_blanks();
        let _ = self.word()?;
        self.skip_newlines()?;
        if !self.eat_keyword("in") {
            return Err(Halt::Fatal);
        }
        loop {
            self.skip_newlines()?;
            if self.eat_keyword("esac") {
                return Ok(());
            }
            self.case_patterns()?;
            let _ = self.nested(Self::list)?;
            self.skip_newlines()?;
            if self.eat(";;&") || self.eat(";;") || self.eat(";&") {
                continue;
            }
            if self.eat_keyword("esac") {
                return Ok(());
            }
            return Err(Halt::Fatal);
        }
    }

    fn case_patterns(&mut self) -> Step<()> {
        let _ = self.eat("(");
        loop {
            self.skip_blanks();
            let _ = self.word()?;
            self.skip_blanks();
            if self.eat(")") {
                return Ok(());
            }
            if !self.eat("|") {
                return Err(Halt::Fatal);
            }
        }
    }

    fn function_clause(&mut self) -> Step<()> {
        self.skip_blanks();
        let _ = self.word()?;
        self.skip_blanks();
        if self.eat("(") {
            self.skip_blanks();
            if !self.eat(")") {
                return Err(Halt::Fatal);
            }
        }
        self.function_body()
    }

    fn condition(&mut self, close: &str) -> Step<()> {
        let double = close == "]]";
        let mut any = false;
        loop {
            self.skip_blanks();
            if any && self.eat_keyword(close) {
                return Ok(());
            }
            match self.peek() {
                None | Some(';') => return Err(Halt::Fatal),
                Some('&' | '|' | '\n' | '(' | ')') if !double => return Err(Halt::Fatal),
                Some('\n' | '&' | '|' | '(' | ')' | '<' | '>') => {
                    self.advance(1);
                    continue;
                }
                Some(_) => {}
            }
            any = true;
            if double && self.eat_keyword("=~") {
                self.skip_blanks();
                self.regular_expression()?;
            } else {
                let _ = self.word()?;
            }
        }
    }

    fn regular_expression(&mut self) -> Step<()> {
        let mut skipped = String::new();
        let mut depth = 0_usize;
        while let Some(character) = self.peek() {
            match character {
                ' ' | '\t' | '\n' if depth == 0 => return Ok(()),
                '\\' => self.advance(2),
                '\'' | '"' => {
                    let _ = self.word()?;
                }
                '$' | '`' => self.expansion(&mut skipped)?,
                _ => {
                    match character {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    self.advance(1);
                }
            }
        }
        Err(Halt::Fatal)
    }
}
