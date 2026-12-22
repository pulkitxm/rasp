use super::{Halt, Reader, Step, Word};

const BACKTICK_TEXT: &str = "??????";

const fn is_special(character: char) -> bool {
    matches!(character, '@' | '*' | '#' | '?' | '-' | '$' | '!')
}

impl Reader<'_> {
    pub(super) fn expansion(&mut self, text: &mut String) -> Step<()> {
        if self.peek() == Some('`') {
            text.push_str(BACKTICK_TEXT);
            return self.nested(Self::backticks);
        }
        self.advance(1);
        match self.peek() {
            Some('(') if self.at(1) == Some('(') => self.arithmetic_or_command(text),
            Some('(') => {
                self.advance(1);
                let words = self.command_substitution()?;
                text.push_str("${");
                text.push_str(&words);
                text.push('}');
                Ok(())
            }
            Some('{') => self.parameter(text),
            Some('[') => self.balanced('[', ']'),
            Some('\'') => self.dollar_single(text),
            Some('"') => Ok(()),
            Some(character) if character.is_ascii_digit() || is_special(character) => {
                self.advance(1);
                text.extend(['$', '{', character, '}']);
                Ok(())
            }
            Some(character) if character.is_ascii_alphabetic() || character == '_' => {
                text.push_str("${");
                while let Some(next) = self
                    .peek()
                    .filter(|next| next.is_ascii_alphanumeric() || *next == '_')
                {
                    text.push(next);
                    self.advance(1);
                }
                text.push('}');
                Ok(())
            }
            _ => {
                text.push('$');
                Ok(())
            }
        }
    }

    pub(super) fn expansions(&mut self) -> Step<()> {
        let mut skipped = String::new();
        while let Some(character) = self.peek() {
            match character {
                '\\' => self.advance(2),
                '$' | '`' => self.expansion(&mut skipped)?,
                _ => self.advance(1),
            }
        }
        Ok(())
    }

    pub(super) fn command_substitution(&mut self) -> Step<String> {
        let first = self.commands.len();
        let outer = std::mem::take(&mut self.heredocs);
        let _ = self.nested(Self::list)?;
        self.finish_heredocs()?;
        self.heredocs = outer;
        if !self.eat(")") {
            return Err(Halt::Fatal);
        }
        Ok(self
            .commands
            .iter()
            .skip(first)
            .filter(|command| !command.piped)
            .flat_map(super::Command::words)
            .collect())
    }

    fn arithmetic_or_command(&mut self, text: &mut String) -> Step<()> {
        let start = self.position;
        let known = self.commands.len();
        self.advance(1);
        if self.nested(|reader| reader.balanced('(', ')')).is_ok() && self.eat(")") {
            text.push_str(BACKTICK_TEXT);
            return Ok(());
        }
        self.retry_from(start + 1, known)?;
        let words = self.command_substitution()?;
        text.extend(["${", &words, "}"]);
        Ok(())
    }

    fn dollar_single(&mut self, text: &mut String) -> Step<()> {
        self.advance(1);
        while let Some(character) = self.peek() {
            self.advance(1);
            match character {
                '\'' => return Ok(()),
                '\\' => {
                    text.push(character);
                    text.extend(self.peek());
                    self.advance(1);
                }
                _ => text.push(character),
            }
        }
        Err(Halt::Fatal)
    }

    fn parameter(&mut self, text: &mut String) -> Step<()> {
        let start = self.position;
        self.advance(1);
        let mut skipped = Word::default();
        self.nested(|reader| reader.parameter_body(&mut skipped))?;
        text.push('$');
        text.extend(self.chars.get(start..self.position).unwrap_or_default());
        Ok(())
    }

    fn parameter_body(&mut self, skipped: &mut Word) -> Step<()> {
        while let Some(character) = self.peek() {
            match character {
                '}' => {
                    self.advance(1);
                    return Ok(());
                }
                '\\' => self.advance(2),
                '\'' => {
                    self.advance(1);
                    while self.peek().is_some_and(|character| character != '\'') {
                        self.advance(1);
                    }
                    if !self.eat("'") {
                        return Err(Halt::Fatal);
                    }
                }
                '$' | '`' => self.expansion(&mut skipped.text)?,
                '"' => {
                    self.advance(1);
                    self.quoted_part(skipped)?;
                }
                _ => self.advance(1),
            }
        }
        Err(Halt::Fatal)
    }

    fn quoted_part(&mut self, skipped: &mut Word) -> Step<()> {
        while let Some(character) = self.peek() {
            match character {
                '"' => {
                    self.advance(1);
                    return Ok(());
                }
                '\\' => self.advance(2),
                '$' | '`' => self.expansion(&mut skipped.text)?,
                _ => self.advance(1),
            }
        }
        Err(Halt::Fatal)
    }

    fn backticks(&mut self) -> Step<()> {
        self.advance(1);
        let mut inner = Vec::new();
        loop {
            match self.peek() {
                None => return Err(Halt::Fatal),
                Some('`') => break,
                Some('\\') => {
                    self.advance(1);
                    match self.peek() {
                        Some(next @ ('`' | '\\' | '$')) => inner.push(next),
                        Some(next) => inner.extend(['\\', next]),
                        None => return Err(Halt::Fatal),
                    }
                    self.advance(1);
                }
                Some(character) => {
                    inner.push(character);
                    self.advance(1);
                }
            }
        }
        self.advance(1);
        let mut reader = Reader::new(&inner, self.depth);
        let result = reader.script();
        self.commands.append(&mut reader.commands);
        self.piped |= reader.piped;
        result
    }
}
