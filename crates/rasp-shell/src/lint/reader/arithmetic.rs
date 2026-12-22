use super::word::Word;
use super::{Reader, Res, Text, is_name, is_name_start};

const OPERATORS: [&str; 27] = [
    "<<=", ">>=", "**", "&&", "||", "<<", ">>", "<=", ">=", "==", "!=", "+=", "-=", "*=", "/=",
    "%=", "&=", "^=", "|=", "+", "-", "*", "/", "%", "&", "^", "|",
];
const COMPARISONS: [&str; 3] = ["<", ">", "="];
const TEST_OPERATORS: [&str; 6] = ["-lt", "-gt", "-le", "-ge", "-eq", "-ne"];

fn is_literal(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '#' | '.')
}

impl Reader {
    pub(super) fn arithmetic_or_subshell(&mut self) -> Res<()> {
        let start = self.at;
        self.either(2, 1105, |reader| reader.within(start, Self::subshell))
    }

    pub(super) fn arithmetic_or_commands(&mut self) -> Res<()> {
        let start = self.at;
        self.either(3, 1102, |reader| {
            reader.within(start, |reader| {
                reader.at += 2;
                reader.commands_until_paren()
            })
        })
    }

    fn arithmetic_body(&mut self, skip: usize) -> Res<()> {
        self.at += skip;
        self.arithmetic_sequence()?;
        if self.eat("))") {
            return Ok(());
        }
        let ahead = usize::from(skip == 3 && self.sees(")"));
        Err(self.fail_at(self.at + ahead))
    }

    fn either(
        &mut self,
        skip: usize,
        code: u16,
        commands: impl FnOnce(&mut Self) -> Res<()>,
    ) -> Res<()> {
        let start = self.at;
        let offset = self.offset(start);
        let known = self.commands_at.get(&offset).copied();
        let first = known.map_or_else(
            || {
                self.attempt(|reader| {
                    reader.within(start, |reader| {
                        reader.within(start, |reader| reader.arithmetic_body(skip))
                    })
                })
            },
            Err,
        );
        let Err(fail) = first else {
            return Ok(());
        };
        _ = self.commands_at.insert(offset, fail);
        if self.attempt(commands).is_err() {
            return Err(fail);
        }
        self.open.push(offset);
        self.plain_parentheses(start + skip - 2);
        self.note_at(code, start);
        Ok(())
    }

    pub(super) fn quoted_arithmetic(&mut self, word: Word) {
        let quoted = matches!(
            self.slice(word.start, word.stop),
            ['"', .., '"'] | ['\'', .., '\'']
        );
        if !quoted {
            return;
        }
        self.arithmetic_notes(word.start + 1, word.stop - 1);
    }

    pub(super) fn arithmetic_notes(&mut self, start: usize, stop: usize) {
        let inner = Text {
            chars: self.slice(start, stop).to_vec(),
            offsets: (start..=stop).map(|at| self.offset(at)).collect(),
        };
        let outer = std::mem::replace(&mut self.text, inner);
        let at = std::mem::take(&mut self.at);
        _ = self.attempt(|reader| {
            reader.arithmetic_sequence()?;
            Err::<(), _>(reader.fail())
        });
        self.text = outer;
        self.at = at;
    }

    pub(super) fn arithmetic_space(&mut self) -> Res<()> {
        while self.space() || self.newline()? {}
        Ok(())
    }

    pub(super) fn arithmetic_sequence(&mut self) -> Res<()> {
        self.arithmetic_space()?;
        if matches!(self.peek(), Some(')' | ']' | ';')) {
            return Ok(());
        }
        loop {
            self.expression()?;
            if !self.eat(",") {
                return Ok(());
            }
            self.arithmetic_space()?;
        }
    }

    fn expression(&mut self) -> Res<()> {
        self.deeper(|reader| {
            loop {
                reader.unary()?;
                reader.arithmetic_space()?;
                if reader.eat("?") {
                    reader.arithmetic_space()?;
                    reader.expression()?;
                    if !reader.eat(":") {
                        return Err(reader.fail());
                    }
                    reader.arithmetic_space()?;
                    return reader.expression();
                }
                if !reader.operator_sign() {
                    return Ok(());
                }
                reader.arithmetic_space()?;
            }
        })
    }

    fn operator_sign(&mut self) -> bool {
        let test = TEST_OPERATORS.iter().any(|op| self.sees(op));
        if test && matches!(self.look(3), Some(' ' | '\t')) {
            self.note_at(1106, self.at);
        }
        OPERATORS.iter().chain(&COMPARISONS).any(|op| self.eat(op))
    }

    fn unary(&mut self) -> Res<()> {
        while matches!(self.peek(), Some('!' | '~')) {
            self.at += 1;
            self.arithmetic_space()?;
        }
        if self.eat("++") || self.eat("--") {
            self.arithmetic_space()?;
        } else if matches!(self.peek(), Some('+' | '-')) {
            self.at += 1;
            self.arithmetic_space()?;
            if self.eat("~") {
                self.arithmetic_space()?;
            }
        }
        self.operand()?;
        self.arithmetic_space()?;
        _ = self.eat("++") || self.eat("--");
        Ok(())
    }

    fn operand(&mut self) -> Res<()> {
        if self.eat("(") {
            self.arithmetic_space()?;
            self.expression()?;
            while self.eat(",") {
                self.arithmetic_space()?;
                self.expression()?;
            }
            return if self.eat(")") {
                Ok(())
            } else {
                Err(self.fail())
            };
        }
        if self.peek().is_some_and(is_name_start) {
            _ = self.eat_while(is_name);
            while self.eat("[") {
                let notes = self.notes.len();
                self.arithmetic_sequence()?;
                self.forget(notes, &[1106]);
                if !self.eat("]") {
                    return Err(self.fail());
                }
            }
            return Ok(());
        }
        let start = self.at;
        while let Some(c) = self.peek() {
            match c {
                '\'' | '"' | '`' | '$' | '\\' => {
                    _ = self.part(c)?;
                }
                _ if is_literal(c) => self.at += 1,
                _ => break,
            }
        }
        if self.at == start {
            return Err(match self.peek() {
                Some('<' | '>') => self.fail_at(start),
                Some('{') => {
                    self.at += 1;
                    let inside = self.eat_while(is_literal);
                    self.fail_at(start + 2 + inside)
                }
                _ => self.fail(),
            });
        }
        self.mask(start, self.at, |c| c == '.');
        Ok(())
    }
}
