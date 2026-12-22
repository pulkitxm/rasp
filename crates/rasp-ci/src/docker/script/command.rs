use super::{Halt, Reader, Step, Word, word};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::docker) struct Command {
    pub(in crate::docker) name: String,
    pub(in crate::docker) arguments: Vec<String>,
    pub(in crate::docker) assignments: Vec<(String, String)>,
    pub(super) piped: bool,
}

impl Command {
    pub(super) fn words(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.arguments.iter().map(String::as_str))
    }

    fn from_words(words: Vec<Word>, assignments: Vec<(String, String)>) -> Option<Self> {
        let mut words = words.into_iter().peekable();
        let mut name = words.next()?;
        while matches!(
            name.text.as_str(),
            "command" | "builtin" | "busybox" | "exec"
        ) {
            if name.text == "exec" && words.peek().is_some_and(|word| word.text == "-a") {
                let _ = words.next();
                let _ = words.next();
            }
            match words.next_if(|next| !next.text.starts_with('-')) {
                Some(next) => name = next,
                None => break,
            }
        }
        name.literal.then(|| Self {
            name: name.text,
            arguments: words.map(|word| word.text).collect(),
            assignments,
            piped: false,
        })
    }
}

const fn is_function_name(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(
            character,
            '_' | '-' | '.' | '/' | ':' | '+' | '?' | '@' | ',' | '^' | '%'
        )
}

impl Reader<'_> {
    pub(super) fn command(&mut self) -> Step<()> {
        self.skip_blanks();
        if self.eat_keyword("time") {
            self.skip_blanks();
            let _ = self.eat_keyword("-p");
            self.skip_blanks();
            if !self.command_follows() || self.peek() == Some('\n') {
                return Ok(());
            }
            self.commands.push(Command {
                name: String::from("time"),
                ..Command::default()
            });
            return self.nested(Self::command);
        }
        if self.compound()? {
            return self.after_compound();
        }
        self.simple()
    }

    fn after_compound(&mut self) -> Step<()> {
        loop {
            self.skip_blanks();
            if !self.redirect()? {
                break;
            }
        }
        match self.peek() {
            None | Some(';' | '&' | '|' | ')' | '\n') => Ok(()),
            Some(_) if self.closing_word() => Ok(()),
            Some(_) => Err(Halt::Early),
        }
    }

    fn opens_broken_function(&self) -> bool {
        let mut offset = 0;
        while self.at(offset).is_some_and(is_function_name) {
            offset += 1;
        }
        if offset == 0 || self.at(offset) != Some('(') {
            return false;
        }
        offset += 1;
        while matches!(self.at(offset), Some(' ' | '\t')) {
            offset += 1;
        }
        self.at(offset) != Some(')')
    }

    fn simple(&mut self) -> Step<()> {
        if self.opens_broken_function() {
            return Err(Halt::Fatal);
        }
        let slot = self.commands.len();
        self.commands.push(Command::default());
        let mut words: Vec<Word> = Vec::new();
        let mut assignments = Vec::new();
        let mut settled = false;
        let result = self.simple_words(&mut words, &mut assignments, &mut settled);
        if result.is_ok() && words.is_empty() && assignments.is_empty() && !settled {
            return Err(Halt::Fatal);
        }
        match (
            Command::from_words(words, assignments),
            self.commands.get_mut(slot),
        ) {
            (Some(named), Some(command)) => *command = named,
            _ => {
                let _ = self.commands.remove(slot);
            }
        }
        result
    }

    fn simple_words(
        &mut self,
        words: &mut Vec<Word>,
        assignments: &mut Vec<(String, String)>,
        settled: &mut bool,
    ) -> Step<()> {
        loop {
            self.skip_blanks();
            if self.redirect()? {
                *settled = true;
                continue;
            }
            match self.peek() {
                None | Some('\n' | ';' | '&' | '|' | ')') => return Ok(()),
                Some('(') => {
                    if words.len() == 1 && assignments.is_empty() && !*settled {
                        words.clear();
                        *settled = true;
                        return self.function_definition();
                    }
                    return Err(Halt::Early);
                }
                Some(_) => {}
            }
            if words.is_empty()
                && let Some(assignment) = self.assignment()?
            {
                assignments.push(assignment);
                continue;
            }
            let declares = words.first().is_some_and(|name| word::declares(&name.text));
            if declares && let Some((name, value)) = self.assignment()? {
                words.push(Word {
                    text: format!("{name}={value}"),
                    ..Word::default()
                });
                continue;
            }
            let word = self.word()?;
            if word.digits && matches!(self.peek(), Some('<' | '>')) {
                continue;
            }
            words.push(word);
        }
    }

    fn function_definition(&mut self) -> Step<()> {
        self.advance(1);
        self.skip_blanks();
        if !self.eat(")") {
            return Err(Halt::Fatal);
        }
        self.function_body()
    }

    pub(super) fn function_body(&mut self) -> Step<()> {
        self.skip_newlines()?;
        if self.command_follows() {
            self.nested(Self::command)
        } else {
            Err(Halt::Fatal)
        }
    }

    pub(super) fn redirect(&mut self) -> Step<bool> {
        const OPERATORS: [&str; 11] = [
            "&>>", "&>", "<<<", "<<-", "<<", ">>", ">|", ">&", "<&", "<>", "<",
        ];
        if (self.starts_with("<(") || self.starts_with(">(")) && !self.starts_with("<<") {
            return Ok(false);
        }
        let Some(operator) = OPERATORS
            .into_iter()
            .chain([">"])
            .find(|operator| self.starts_with(operator))
        else {
            return Ok(false);
        };
        self.advance(operator.len());
        self.skip_blanks();
        if self
            .peek()
            .is_none_or(|character| matches!(character, '\n' | ';' | '&' | '|' | ')' | '('))
            || self.peek() == Some('<') && !self.starts_with("<(")
            || self.peek() == Some('>') && !self.starts_with(">(")
        {
            return Err(Halt::Fatal);
        }
        if operator.starts_with("<<") && operator != "<<<" {
            self.open_heredoc(operator == "<<-")?;
        } else {
            let _ = self.word()?;
        }
        Ok(true)
    }
}
