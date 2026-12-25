mod arithmetic;
mod command;
mod compound;
mod expansion;
mod heredoc;
mod word;

pub(super) use expansion::COMPUTED;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

pub(super) use command::Command;

const MAX_DEPTH: usize = 60;
const NO_BREAK_SPACE: char = '\u{a0}';
const MAX_RETRIED_CHARS: usize = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Halt {
    Fatal,
    Early,
}

impl Word {
    fn push_substituted(&mut self, words: &str) {
        let start = self.text.len();
        self.text.extend(["${", words, "}"]);
        self.substituted.push(start..self.text.len());
    }

    fn append(&mut self, other: Self) {
        let shift = self.text.len();
        self.text.push_str(&other.text);
        self.substituted.extend(
            other
                .substituted
                .into_iter()
                .map(|range| range.start + shift..range.end + shift),
        );
    }

    fn own_text(&self) -> String {
        let mut own = String::new();
        let mut end = 0;
        for range in &self.substituted {
            own.push_str(self.text.get(end..range.start).unwrap_or_default());
            end = range.end;
        }
        own.push_str(self.text.get(end..).unwrap_or_default());
        own
    }
}

type Step<T> = Result<T, Halt>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Commands {
    pub(super) list: Vec<Command>,
    pub(super) piped: bool,
    pub(super) unread: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Word {
    text: String,
    substituted: Vec<Range<usize>>,
    plain: bool,
    literal: bool,
    digits: bool,
}

#[derive(Debug)]
struct Reader<'a> {
    chars: &'a [char],
    position: usize,
    depth: usize,
    commands: Vec<Command>,
    piped: bool,
    heredocs: Rc<Vec<heredoc::Pending>>,
    retried: usize,
    limited: bool,
    no_braces_before: usize,
    refused: BTreeSet<usize>,
    embedded: BTreeMap<(usize, usize), Embedded>,
}

#[derive(Debug, Clone)]
struct Embedded {
    commands: Vec<Command>,
    piped: bool,
    result: Step<()>,
}

#[derive(Debug)]
struct Mark {
    position: usize,
    commands: usize,
    piped: bool,
    heredocs: Rc<Vec<heredoc::Pending>>,
}

pub(super) fn commands(text: &str) -> Commands {
    let chars: Vec<char> = text.chars().collect();
    let mut reader = Reader::new(&chars, 0);
    if reader.script() == Err(Halt::Fatal) {
        return Commands {
            unread: reader.limited,
            ..Commands::default()
        };
    }
    Commands {
        list: reader.commands,
        piped: reader.piped,
        unread: false,
    }
}

const fn is_blank(character: char) -> bool {
    matches!(
        character,
        ' ' | '\t' | NO_BREAK_SPACE | '\u{2002}'..='\u{2009}' | '\u{200b}' | '\u{202f}'
    )
}

impl<'a> Reader<'a> {
    fn new(chars: &'a [char], depth: usize) -> Self {
        Self {
            chars,
            position: 0,
            depth,
            commands: Vec::new(),
            piped: false,
            heredocs: Rc::default(),
            retried: 0,
            limited: false,
            no_braces_before: 0,
            refused: BTreeSet::new(),
            embedded: BTreeMap::new(),
        }
    }

    fn script(&mut self) -> Step<()> {
        let _ = self.list()?;
        self.finish_heredocs()?;
        if self.peek().is_some() {
            return Err(Halt::Early);
        }
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.at(0)
    }

    fn at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.position + offset).copied()
    }

    fn starts_with(&self, wanted: &str) -> bool {
        wanted
            .chars()
            .enumerate()
            .all(|(offset, character)| self.at(offset) == Some(character))
    }

    const fn advance(&mut self, count: usize) {
        self.position += count;
    }

    fn eat(&mut self, wanted: &str) -> bool {
        let found = self.starts_with(wanted);
        if found {
            self.advance(wanted.chars().count());
        }
        found
    }

    fn mark(&self) -> Mark {
        Mark {
            position: self.position,
            commands: self.commands.len(),
            piped: self.piped,
            heredocs: Rc::clone(&self.heredocs),
        }
    }

    fn attempt<T>(&mut self, read: impl FnOnce(&mut Self) -> Step<Option<T>>) -> Step<Option<T>> {
        if self.refused.contains(&self.position) {
            return Ok(None);
        }
        let mark = self.mark();
        if let Ok(Some(value)) = read(self) {
            return Ok(Some(value));
        }
        self.retried += self.position.saturating_sub(mark.position);
        self.position = mark.position;
        self.commands.truncate(mark.commands);
        self.piped = mark.piped;
        self.heredocs = mark.heredocs;
        let _ = self.refused.insert(self.position);
        if self.retried > MAX_RETRIED_CHARS {
            self.limited = true;
            return Err(Halt::Fatal);
        }
        Ok(None)
    }

    fn embedded<'i>(
        &mut self,
        range: (usize, usize),
        chars: &'i [char],
        read: impl FnOnce(&mut Reader<'i>) -> Step<()>,
    ) -> Step<()> {
        let known = if let Some(known) = self.embedded.get(&range) {
            known.clone()
        } else {
            let mut inner = Reader::new(chars, self.depth);
            inner.retried = self.retried;
            let result = read(&mut inner);
            self.retried = inner.retried;
            self.limited |= inner.limited;
            let known = Embedded {
                commands: inner.commands,
                piped: inner.piped,
                result,
            };
            let _ = self.embedded.insert(range, known.clone());
            known
        };
        self.commands.extend(known.commands);
        self.piped |= known.piped;
        known.result
    }

    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Step<T>) -> Step<T> {
        if self.depth >= MAX_DEPTH {
            self.limited = true;
            return Err(Halt::Fatal);
        }
        self.depth += 1;
        let result = read(self);
        self.depth -= 1;
        result
    }

    fn skip_blanks(&mut self) {
        loop {
            match self.peek() {
                Some(blank) if is_blank(blank) => self.advance(1),
                Some('\\') if self.at(1) == Some('\n') => self.advance(2),
                Some('#') if self.comment_allowed() => {
                    while self
                        .peek()
                        .is_some_and(|character| !matches!(character, '\n' | '\r'))
                    {
                        self.advance(1);
                    }
                }
                _ => return,
            }
        }
    }

    fn comment_allowed(&self) -> bool {
        self.position
            .checked_sub(1)
            .and_then(|before| self.chars.get(before))
            .is_none_or(|before| {
                is_blank(*before)
                    || matches!(before, '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>')
            })
    }

    fn skip_newlines(&mut self) -> Step<()> {
        loop {
            self.skip_blanks();
            if self.peek() != Some('\n') {
                return Ok(());
            }
            self.advance(1);
            self.read_heredocs()?;
        }
    }

    fn list(&mut self) -> Step<bool> {
        self.skip_newlines()?;
        let mut any = false;
        while self.command_follows() {
            self.and_or()?;
            any = true;
            self.skip_blanks();
            match self.peek() {
                Some(';') if self.at(1) != Some(';') && self.at(1) != Some('&') => {
                    self.advance(1);
                    self.skip_newlines()?;
                    if self.peek() == Some(';') && self.at(1) != Some(';') {
                        return Err(Halt::Early);
                    }
                }
                Some('&') if self.at(1) != Some('&') => {
                    self.advance(1);
                    self.skip_blanks();
                    if self.peek() == Some(';') && self.at(1) != Some(';') {
                        self.advance(1);
                    }
                    self.skip_newlines()?;
                }
                Some('\n') => self.skip_newlines()?,
                _ => return Ok(any),
            }
        }
        Ok(any)
    }

    fn inner_list(&mut self) -> Step<bool> {
        self.nested(Self::list).map_err(|_| Halt::Fatal)
    }

    fn command_follows(&self) -> bool {
        match self.peek() {
            None | Some(')' | ';' | '&' | '|') => self.starts_with("&>"),
            Some(_) => !self.closing_word(),
        }
    }

    fn closing_word(&self) -> bool {
        const CLOSING: [&str; 7] = ["do", "done", "elif", "else", "esac", "fi", "then"];
        self.starts_with("}") || CLOSING.iter().any(|word| self.keyword(word))
    }

    fn keyword(&self, word: &str) -> bool {
        self.starts_with(word)
            && self.at(word.chars().count()).is_none_or(|next| {
                matches!(
                    next,
                    ' ' | '\t' | NO_BREAK_SPACE | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>'
                )
            })
    }

    fn eat_keyword(&mut self, word: &str) -> bool {
        let found = self.keyword(word);
        if found {
            self.advance(word.chars().count());
        }
        found
    }

    fn and_or(&mut self) -> Step<()> {
        loop {
            self.pipeline()?;
            self.skip_blanks();
            if !self.eat("&&") && !self.eat("||") {
                return Ok(());
            }
            self.skip_newlines()?;
            if !self.command_follows() {
                return Err(Halt::Fatal);
            }
        }
    }

    fn negations(&mut self) -> Step<()> {
        while self.keyword("!") {
            self.advance(1);
            self.skip_blanks();
            if !self.command_follows() || self.peek() == Some('\n') {
                return Err(Halt::Fatal);
            }
        }
        Ok(())
    }

    fn pipeline(&mut self) -> Step<()> {
        let first = self.commands.len();
        let mut stages = 1;
        loop {
            self.skip_blanks();
            self.negations()?;
            let read = self.nested(Self::command);
            if stages > 1 && read == Err(Halt::Early) {
                self.piped = true;
            }
            read?;
            self.skip_blanks();
            if self.peek() != Some('|') || self.at(1) == Some('|') {
                break;
            }
            self.advance(1);
            let _ = self.eat("&");
            stages += 1;
            self.skip_newlines()?;
            if !self.command_follows() {
                return Err(Halt::Fatal);
            }
        }
        if stages > 1 {
            self.piped = true;
            for command in self.commands.iter_mut().skip(first) {
                command.piped = true;
            }
        }
        Ok(())
    }
}
