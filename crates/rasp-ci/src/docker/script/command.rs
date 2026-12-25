use super::{Halt, Reader, Step, Word, word};

const COMPOUNDS: [&str; 7] = ["case", "for", "function", "if", "select", "until", "while"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::docker) struct Command {
    pub(in crate::docker) name: String,
    pub(in crate::docker) arguments: Vec<String>,
    pub(in crate::docker) assignments: Vec<(String, String)>,
    pub(super) own: String,
    pub(super) piped: bool,
}

impl Command {
    fn from_words(words: Vec<Word>, assignments: Vec<(String, String)>) -> Option<Self> {
        let mut words = words.into_iter().peekable();
        let mut name = words.next()?;
        while matches!(
            name.text.as_str(),
            "builtin" | "busybox" | "command" | "exec"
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
        if !name.literal {
            return None;
        }
        let mut own = name.own_text();
        let mut arguments = Vec::new();
        for word in words {
            own.push_str(&word.own_text());
            arguments.push(word.text);
        }
        Some(Self {
            name: name.text,
            arguments,
            assignments,
            own,
            piped: false,
        })
    }
}

const fn ends_word(character: char) -> bool {
    matches!(
        character,
        ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')'
    )
}

impl Reader<'_> {
    pub(super) fn command(&mut self) -> Step<()> {
        self.skip_blanks();
        if self.eat_keyword("coproc") {
            self.skip_blanks();
            self.coprocess_name();
            if !self.command_follows() {
                return Ok(());
            }
            return self.nested(Self::timed_command);
        }
        self.timed_command()
    }

    fn timed_command(&mut self) -> Step<()> {
        if !self.eat_keyword("time") {
            return self.plain_command();
        }
        self.skip_blanks();
        let _ = self.eat_keyword("-p");
        self.skip_blanks();
        if !self.command_follows() || self.peek() == Some('\n') {
            return Ok(());
        }
        self.negations()?;
        self.commands.push(Command {
            name: String::from("time"),
            own: String::from("time"),
            ..Command::default()
        });
        self.nested(Self::command)
    }

    fn plain_command(&mut self) -> Step<()> {
        let condition = self.starts_with("[");
        if !self.compound()? {
            return self.simple();
        }
        let after = self.after_compound();
        if condition && !self.limited && after == Err(Halt::Fatal) {
            return Err(Halt::Early);
        }
        after
    }

    fn opens_compound(&self, start: usize) -> bool {
        let word: String = self
            .chars
            .iter()
            .skip(self.position + start)
            .take_while(|c| !ends_word(**c))
            .collect();
        let mut after = self
            .chars
            .iter()
            .skip(self.position + start + word.chars().count());
        let defines = after.next() == Some(&'(')
            && (word.is_empty() || after.find(|c| !matches!(c, ' ' | '\t')) == Some(&')'));
        word == "{" || COMPOUNDS.contains(&word.as_str()) || defines
    }

    fn coprocess_name(&mut self) {
        let mut quote = None;
        let mut length = 0;
        while let Some(character) = self.at(length) {
            match quote {
                Some(open) if open == character => quote = None,
                None if matches!(character, '"' | '\'') => quote = Some(character),
                None if ends_word(character) => break,
                Some('"') | None if character == '\\' => length += 1,
                _ => {}
            }
            length += 1;
        }
        let rest = self.chars.iter().skip(self.position + length);
        let blanks = rest.take_while(|c| matches!(c, ' ' | '\t')).count();
        let body = length + blanks;
        if length > 0 && blanks > 0 && !self.opens_compound(0) && self.opens_compound(body) {
            self.advance(body);
        }
    }

    fn after_compound(&mut self) -> Step<()> {
        loop {
            self.skip_blanks();
            self.redirected_descriptor();
            if !self.redirect()? {
                break;
            }
        }
        match self.peek() {
            None | Some(';' | '&' | '|' | ')' | '\n') => Ok(()),
            Some(_) if self.closing_word() => Ok(()),
            Some('(') => Err(Halt::Early),
            Some(_) => self.word().and(Err(Halt::Early)),
        }
    }

    fn redirected_descriptor(&mut self) {
        let named = self.peek() == Some('{');
        let start = usize::from(named);
        let rest = self.chars.iter().skip(self.position + start);
        let length = rest
            .take_while(|c| c.is_ascii_digit() || named && (c.is_ascii_alphabetic() || **c == '_'))
            .count();
        let end = start + length;
        let closed = !named || self.at(end) == Some('}');
        let end = end + usize::from(named);
        let redirects = matches!(self.at(end), Some('<' | '>')) && self.at(end + 1) != Some('(');
        let is_name = !named || !self.at(start).is_some_and(|first| first.is_ascii_digit());
        if length > 0 && is_name && closed && redirects {
            self.advance(end);
        }
    }

    fn simple(&mut self) -> Step<()> {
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
            if self.peek() == Some('{') {
                self.redirected_descriptor();
            }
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
                && let Some((name, value)) = self.assignment()?
            {
                assignments.push((name, value.text));
                continue;
            }
            let declares = words.first().is_some_and(|name| word::declares(&name.text));
            if declares && let Some((name, value)) = self.assignment()? {
                let mut word = Word {
                    text: format!("{name}="),
                    ..Word::default()
                };
                word.append(value);
                words.push(word);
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
        if self.eat(")") {
            return self.function_body();
        }
        let inside = self.word().is_ok_and(|word| !word.text.is_empty());
        if inside && self.peek() == Some(')') {
            return Err(Halt::Fatal);
        }
        Err(Halt::Early)
    }

    pub(super) fn function_body(&mut self) -> Step<()> {
        self.skip_newlines()?;
        if self.nested(Self::compound)? {
            self.after_compound()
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
        let start = self.position;
        self.advance(operator.len());
        self.skip_blanks();
        if self
            .peek()
            .is_none_or(|character| matches!(character, '\n' | ';' | '&' | '|' | ')' | '('))
            || self.peek() == Some('<') && !self.starts_with("<(")
            || self.peek() == Some('>') && !self.starts_with(">(")
        {
            if operator == "&>" && self.peek() == Some('&') {
                self.position = start;
                return Ok(false);
            }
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
