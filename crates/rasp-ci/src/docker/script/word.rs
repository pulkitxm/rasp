use super::{Halt, NO_BREAK_SPACE, Reader, Step, Word};

const MAX_BRACE_EXPANSION: usize = 4096;

pub(super) fn declares(name: &str) -> bool {
    matches!(
        name,
        "declare" | "export" | "local" | "readonly" | "typeset"
    )
}

const fn is_name(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

impl Reader<'_> {
    pub(super) fn word(&mut self) -> Step<Word> {
        let mut word = Word {
            plain: true,
            literal: true,
            digits: true,
            ..Word::default()
        };
        let start = self.position;
        while let Some(character) = self.peek() {
            match character {
                '<' | '>' if self.at(1) == Some('(') && self.position == start => {
                    self.advance(2);
                    self.command_substitution()?;
                    word.plain = false;
                }
                '(' if self.position > start && self.glob_before() => {
                    self.extended_glob(&mut word)?;
                }
                '\r' => return Err(Halt::Fatal),
                ' ' | '\t' | NO_BREAK_SPACE | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' => {
                    break;
                }
                '\'' => self.single_quoted(&mut word)?,
                '"' => self.double_quoted(&mut word)?,
                '\\' => self.escaped(&mut word)?,
                '$' | '`' => {
                    word.plain = false;
                    self.expansion(&mut word)?;
                }
                '{' if self.brace_expansion(&mut word)? => {}
                _ => {
                    word.text.push(character);
                    word.literal &= !matches!(character, '*' | '?');
                    word.digits &= character.is_ascii_digit();
                    self.advance(1);
                }
            }
        }
        word.digits &= word.plain && !word.text.is_empty();
        if self.position == start {
            return Err(Halt::Fatal);
        }
        Ok(word)
    }

    fn escaped(&mut self, word: &mut Word) -> Step<()> {
        self.advance(1);
        word.plain = false;
        match self.peek() {
            Some('\n') => {
                self.advance(1);
                word.plain = true;
            }
            Some(character) => {
                word.text.push(character);
                self.advance(1);
            }
            None => return Err(Halt::Fatal),
        }
        Ok(())
    }

    pub(super) fn single_quoted(&mut self, word: &mut Word) -> Step<()> {
        word.plain = false;
        self.advance(1);
        while let Some(character) = self.peek() {
            self.advance(1);
            if character == '\'' {
                return Ok(());
            }
            word.text.push(character);
        }
        Err(Halt::Fatal)
    }

    pub(super) fn double_quoted(&mut self, word: &mut Word) -> Step<()> {
        word.plain = false;
        self.advance(1);
        while let Some(character) = self.peek() {
            match character {
                '"' => {
                    self.advance(1);
                    return Ok(());
                }
                '\\' => {
                    self.advance(1);
                    match self.peek() {
                        Some('\n') => {}
                        Some(next @ ('"' | '\\' | '$' | '`')) => word.text.push(next),
                        Some(next) => word.text.extend(['\\', next]),
                        None => return Err(Halt::Fatal),
                    }
                    self.advance(1);
                }
                '$' | '`' => self.quoted_expansion(word)?,
                _ => {
                    word.text.push(character);
                    self.advance(1);
                }
            }
        }
        Err(Halt::Fatal)
    }

    fn glob_before(&self) -> bool {
        self.position
            .checked_sub(1)
            .and_then(|before| self.chars.get(before))
            .is_some_and(|character| matches!(character, '?' | '*' | '+' | '@' | '!'))
    }

    fn extended_glob(&mut self, word: &mut Word) -> Step<()> {
        let _ = word.text.pop();
        word.plain = false;
        word.literal = false;
        self.balanced('(', ')')
    }

    pub(super) fn balanced(&mut self, open: char, close: char) -> Step<()> {
        let mut depth = 0;
        let mut skipped = Word::default();
        while let Some(character) = self.peek() {
            match character {
                '\'' => self.single_quoted(&mut skipped)?,
                '"' => self.double_quoted(&mut skipped)?,
                '\\' => self.advance(2),
                '$' | '`' => self.expansion(&mut skipped)?,
                _ => {
                    self.advance(1);
                    if character == open {
                        depth += 1;
                    } else if character == close {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(());
                        }
                    }
                }
            }
        }
        Err(Halt::Fatal)
    }

    fn brace_expansion(&mut self, word: &mut Word) -> Step<bool> {
        if self.position < self.no_braces_before {
            return Ok(false);
        }
        let mut depth = 0_usize;
        let mut offset = 0;
        let mut listed = false;
        let mut closed = false;
        while offset < MAX_BRACE_EXPANSION {
            match self.at(offset) {
                Some('{') => depth += 1,
                Some('}') => {
                    closed = true;
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                Some(',') => listed = true,
                Some('.') if self.at(offset + 1) == Some('.') => listed = true,
                None | Some(' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')') => {
                    listed = false;
                    break;
                }
                Some(_) => {}
            }
            offset += 1;
        }
        if !closed {
            self.no_braces_before = self.position + offset;
        }
        if !listed || depth > 0 {
            return Ok(false);
        }
        word.plain = false;
        let end = self.position + offset + 1;
        word.literal = false;
        let mut skipped = Word::default();
        while self.position < end {
            if matches!(self.peek(), Some('$' | '`')) {
                self.expansion(&mut skipped)?;
            } else {
                self.advance(1);
            }
        }
        Ok(true)
    }

    pub(super) fn assignment(&mut self) -> Step<Option<(String, Word)>> {
        let Some(name) = self.attempt(Self::assigned_name)? else {
            return Ok(None);
        };
        if self.peek() == Some('(') {
            self.array()?;
            return Ok(Some((name, Word::default())));
        }
        let value = if self.assignment_value_follows() {
            self.word()?
        } else {
            Word::default()
        };
        Ok(Some((name, value)))
    }

    fn assigned_name(&mut self) -> Step<Option<String>> {
        let mut name = String::new();
        while let Some(character) = self.peek().filter(|&character| is_name(character)) {
            name.push(character);
            self.advance(1);
        }
        if name.is_empty() || name.starts_with(|first: char| first.is_ascii_digit()) {
            return Ok(None);
        }
        if self.peek() == Some('[') {
            self.balanced('[', ']')?;
        }
        Ok((self.eat("+=") || self.eat("=")).then_some(name))
    }

    fn assignment_value_follows(&self) -> bool {
        match self.peek() {
            None | Some(' ' | '\t' | NO_BREAK_SPACE | '\n' | ';' | '&' | '|' | ')') => false,
            Some('<' | '>') => self.at(1) == Some('('),
            Some(_) => true,
        }
    }

    fn array(&mut self) -> Step<()> {
        self.advance(1);
        loop {
            self.skip_newlines()?;
            match self.peek() {
                Some(')') => {
                    self.advance(1);
                    return Ok(());
                }
                None | Some(';' | '&' | '|' | '(') => return Err(Halt::Fatal),
                Some('<' | '>') if self.at(1) != Some('(') => return Err(Halt::Fatal),
                Some(_) => {
                    let _ = self.word()?;
                    if self.peek() == Some('(') {
                        self.balanced('(', ')')?;
                    }
                }
            }
        }
    }
}
