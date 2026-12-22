use super::{Halt, Reader, Step, Word};

const ASSIGNMENTS: [&str; 11] = [
    "<<=", ">>=", "+=", "-=", "*=", "/=", "%=", "&=", "^=", "|=", "=",
];
const BINARY: [&str; 19] = [
    "**", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "*", "/", "%", "+", "-", "<", ">", "&",
    "^", "|",
];

const fn is_name_start(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_'
}

const fn is_name(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || character == '_'
        || character.is_lowercase()
        || character.is_uppercase()
}

const fn is_literal(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(character, '_' | '.' | '#' | '~')
        || !character.is_ascii()
}

impl Reader<'_> {
    pub(super) fn arithmetic(&mut self) -> Step<bool> {
        let read = self.attempt(|reader| {
            reader.advance(2);
            reader.nested(Self::expressions)?;
            Ok(reader.eat("))").then_some(()))
        })?;
        Ok(read.is_some())
    }

    fn arithmetic_blanks(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\n' | '\r') => self.advance(1),
                Some('\\') if self.at(1) == Some('\n') => self.advance(2),
                _ => return,
            }
        }
    }

    fn expressions(&mut self) -> Step<()> {
        self.arithmetic_blanks();
        if matches!(self.peek(), Some(')' | ']')) {
            return Ok(());
        }
        loop {
            self.choice()?;
            if !self.eat(",") && !self.assignment_operator() {
                return Ok(());
            }
        }
    }

    fn assignment_operator(&mut self) -> bool {
        !self.starts_with("==") && ASSIGNMENTS.into_iter().any(|operator| self.eat(operator))
    }

    fn binary_operator(&mut self) -> bool {
        let assigns = |operator: &&str| !self.starts_with("==") && self.starts_with(operator);
        !ASSIGNMENTS.iter().any(assigns) && BINARY.into_iter().any(|operator| self.eat(operator))
    }

    fn choice(&mut self) -> Step<()> {
        loop {
            self.operand()?;
            while self.binary_operator() {
                self.operand()?;
            }
            if !self.eat("?") {
                return Ok(());
            }
            self.nested(Self::choice)?;
            if !self.eat(":") {
                return Err(Halt::Fatal);
            }
        }
    }

    fn operand(&mut self) -> Step<()> {
        self.arithmetic_blanks();
        while matches!(self.peek(), Some('!' | '~')) {
            self.advance(1);
            self.arithmetic_blanks();
        }
        if matches!(self.peek(), Some('+' | '-')) && self.peek() != self.at(1) {
            self.advance(1);
            self.arithmetic_blanks();
        }
        if self.eat("++") || self.eat("--") {
            self.arithmetic_blanks();
        }
        if self.eat("(") {
            self.nested(Self::expressions)?;
            if !self.eat(")") {
                return Err(Halt::Fatal);
            }
        } else if self.peek().is_some_and(is_name_start) {
            self.variable()?;
        } else {
            self.literals()?;
        }
        self.arithmetic_blanks();
        if self.eat("++") || self.eat("--") {
            self.arithmetic_blanks();
        }
        Ok(())
    }

    fn variable(&mut self) -> Step<()> {
        while self.peek().is_some_and(is_name) {
            self.advance(1);
        }
        while self.eat("[") {
            self.nested(Self::expressions)?;
            if !self.eat("]") {
                return Err(Halt::Fatal);
            }
        }
        Ok(())
    }

    fn literals(&mut self) -> Step<()> {
        let start = self.position;
        let mut skipped = Word::default();
        while let Some(character) = self.peek() {
            match character {
                '\'' => self.single_quoted(&mut skipped)?,
                '"' => self.double_quoted(&mut skipped)?,
                '$' | '`' => self.expansion(&mut skipped)?,
                '\\' if self.at(1).is_some_and(|escaped| escaped != '\n') => self.advance(2),
                _ if is_literal(character) => self.advance(1),
                _ => break,
            }
        }
        if self.position == start {
            return Err(Halt::Fatal);
        }
        Ok(())
    }
}
