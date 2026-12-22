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

    fn from_words(words: Vec<String>, assignments: Vec<(String, String)>) -> Self {
        let mut words = words.into_iter().peekable();
        let mut name = words.next().unwrap_or_default();
        while matches!(name.as_str(), "command" | "builtin" | "busybox" | "exec") {
            if name == "exec" && words.peek().is_some_and(|word| word == "-a") {
                let _ = words.next();
                let _ = words.next();
            }
            match words.peek() {
                Some(next) if !next.starts_with('-') => {
                    name = words.next().unwrap_or_default();
                }
                _ => break,
            }
        }
        Self {
            name,
            arguments: words.collect(),
            assignments,
            piped: false,
        }
    }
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

    fn simple(&mut self) -> Step<()> {
        let slot = self.commands.len();
        self.commands.push(Command::default());
        let mut words: Vec<String> = Vec::new();
        let mut assignments = Vec::new();
        let mut redirected = false;
        let result = self.simple_words(&mut words, &mut assignments, &mut redirected);
        if result.is_ok() && words.is_empty() && assignments.is_empty() && !redirected {
            return Err(Halt::Fatal);
        }
        if words.is_empty() {
            let _ = self.commands.remove(slot);
        } else if let Some(command) = self.commands.get_mut(slot) {
            *command = Command::from_words(words, assignments);
        }
        result
    }

    fn simple_words(
        &mut self,
        words: &mut Vec<String>,
        assignments: &mut Vec<(String, String)>,
        redirected: &mut bool,
    ) -> Step<()> {
        loop {
            self.skip_blanks();
            if self.redirect()? {
                *redirected = true;
                continue;
            }
            match self.peek() {
                None | Some('\n' | ';' | '&' | '|' | ')') => return Ok(()),
                Some('(') => return self.parenthesis_after(words),
                Some(_) => {}
            }
            if words.is_empty()
                && let Some(assignment) = self.assignment()?
            {
                assignments.push(assignment);
                continue;
            }
            let declares = words.first().is_some_and(|name| word::declares(name));
            if declares && let Some((name, value)) = self.assignment()? {
                words.push(format!("{name}={value}"));
                continue;
            }
            let Word { text, digits, .. } = self.word()?;
            if digits && matches!(self.peek(), Some('<' | '>')) {
                continue;
            }
            words.push(text);
        }
    }

    fn parenthesis_after(&mut self, words: &[String]) -> Step<()> {
        if words.len() != 1 {
            return Err(Halt::Fatal);
        }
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
