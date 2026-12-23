use super::{Halt, Reader, Step, Word};

pub(in super::super) const BACKTICK_TEXT: &str = "??????";

const fn is_special(character: char) -> bool {
    matches!(character, '@' | '*' | '#' | '?' | '-' | '$' | '!')
}

impl Reader<'_> {
    pub(super) fn expansion(&mut self, word: &mut Word) -> Step<()> {
        let literal = word.literal;
        word.literal = false;
        if self.peek() == Some('`') {
            word.text.push_str(BACKTICK_TEXT);
            return self.nested(Self::backticks);
        }
        self.advance(1);
        match self.peek() {
            Some('(') if self.at(1) == Some('(') => self.arithmetic_or_command(word),
            Some('(') => {
                self.advance(1);
                let words = self.command_substitution()?;
                word.push_substituted(&words);
                Ok(())
            }
            Some('{') if matches!(self.at(1), Some(' ' | '\t' | '\n' | '|')) => {
                self.advance(if self.at(1) == Some('|') { 2 } else { 1 });
                self.substituted_group()
            }
            Some('{') => self.parameter(word),
            Some('[') => self.balanced('[', ']'),
            Some('\'') => {
                word.literal = literal;
                self.dollar_single(word)
            }
            Some('"') => {
                word.literal = literal;
                Ok(())
            }
            Some(character) if character.is_ascii_digit() || is_special(character) => {
                self.advance(1);
                word.text.extend(['$', '{', character, '}']);
                Ok(())
            }
            Some(character) if character.is_ascii_alphabetic() || character == '_' => {
                word.text.push_str("${");
                while let Some(next) = self
                    .peek()
                    .filter(|next| next.is_ascii_alphanumeric() || *next == '_')
                {
                    word.text.push(next);
                    self.advance(1);
                }
                word.text.push('}');
                Ok(())
            }
            _ => {
                word.literal = literal;
                word.text.push('$');
                Ok(())
            }
        }
    }

    pub(super) fn quoted_expansion(&mut self, word: &mut Word) -> Step<()> {
        if self.starts_with("$'") {
            self.advance(1);
            word.text.push('$');
            return Ok(());
        }
        self.expansion(word)
    }

    fn substituted_group(&mut self) -> Step<()> {
        if self.inner_list()? && self.eat("}") {
            Ok(())
        } else {
            Err(Halt::Fatal)
        }
    }

    pub(super) fn expansions(&mut self) -> Step<()> {
        let mut skipped = Word::default();
        while let Some(character) = self.peek() {
            match character {
                '\\' => self.advance(2),
                '$' | '`' => self.quoted_expansion(&mut skipped)?,
                _ => self.advance(1),
            }
        }
        Ok(())
    }

    pub(super) fn command_substitution(&mut self) -> Step<String> {
        let first = self.commands.len();
        let outer = std::mem::take(&mut self.heredocs);
        let _ = self.inner_list()?;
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
            .map(|command| command.own.as_str())
            .collect())
    }

    fn arithmetic_or_command(&mut self, word: &mut Word) -> Step<()> {
        if self.arithmetic()? {
            word.text.push_str(BACKTICK_TEXT);
            return Ok(());
        }
        self.advance(1);
        let words = self.command_substitution()?;
        word.push_substituted(&words);
        Ok(())
    }

    fn dollar_single(&mut self, word: &mut Word) -> Step<()> {
        self.advance(1);
        while let Some(character) = self.peek() {
            self.advance(1);
            match character {
                '\'' => return Ok(()),
                '\\' => {
                    word.text.push(character);
                    word.text.extend(self.peek());
                    self.advance(1);
                }
                _ => word.text.push(character),
            }
        }
        Err(Halt::Fatal)
    }

    fn parameter(&mut self, word: &mut Word) -> Step<()> {
        let mut inside = Word::default();
        inside.text.push('$');
        self.keep(&mut inside, 1);
        self.nested(|reader| reader.parameter_body(&mut inside))?;
        word.text.push_str(&inside.text);
        Ok(())
    }

    fn keep(&mut self, word: &mut Word, count: usize) {
        let kept = self.chars.iter().skip(self.position).take(count);
        word.text.extend(kept);
        self.advance(count);
    }

    fn parameter_body(&mut self, inside: &mut Word) -> Step<()> {
        while let Some(character) = self.peek() {
            match character {
                '}' => {
                    self.keep(inside, 1);
                    return Ok(());
                }
                '\\' => self.keep(inside, 2),
                '\'' => {
                    self.keep(inside, 1);
                    while self.peek().is_some_and(|character| character != '\'') {
                        self.keep(inside, 1);
                    }
                    if self.peek().is_none() {
                        return Err(Halt::Fatal);
                    }
                    self.keep(inside, 1);
                }
                '$' | '`' => self.expansion(inside)?,
                '"' => {
                    self.keep(inside, 1);
                    self.quoted_part(inside)?;
                }
                _ => self.keep(inside, 1),
            }
        }
        Err(Halt::Fatal)
    }

    fn quoted_part(&mut self, inside: &mut Word) -> Step<()> {
        while let Some(character) = self.peek() {
            match character {
                '"' => {
                    self.keep(inside, 1);
                    return Ok(());
                }
                '\\' => self.keep(inside, 2),
                '$' | '`' => self.quoted_expansion(inside)?,
                _ => self.keep(inside, 1),
            }
        }
        Err(Halt::Fatal)
    }

    fn backticks(&mut self) -> Step<()> {
        let start = self.position;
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
        self.embedded((start, self.position), &inner, Reader::script)
    }
}
