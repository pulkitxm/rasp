use super::lexer::{Kind, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Begin,
    Case,
    While,
    Loop,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Statement {
    #[default]
    Next,
    Create,
    Routine,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Last {
    #[default]
    Code,
    Edge,
    End {
        after_an_edge: bool,
    },
}

pub(super) const ROUTINES: &[&str] = &["procedure", "function", "trigger", "event"];
const OBJECTS: &[&str] = &[
    "table",
    "view",
    "index",
    "database",
    "schema",
    "user",
    "role",
    "server",
    "tablespace",
];

#[derive(Debug, Default)]
pub(super) struct Blocks {
    pub(super) is_on: bool,
    statement: Statement,
    start: usize,
    open: Vec<Block>,
    brackets: usize,
    last: Last,
    is_wrong: bool,
}

impl Blocks {
    pub(super) fn take(&mut self, token: &Token<'_>) {
        let is = |word: &str| {
            token.kind == Kind::Word && !token.member && token.text.eq_ignore_ascii_case(word)
        };
        let is_one_of = |words: &[&str]| words.iter().any(|word| is(word));
        match self.statement {
            Statement::Next => {
                self.start = token.start;
                self.is_wrong |= is("end");
                self.statement = if is("create") {
                    Statement::Create
                } else if token.text == ";" {
                    Statement::Next
                } else {
                    Statement::Other
                };
            }
            Statement::Create if is_one_of(ROUTINES) => self.statement = Statement::Routine,
            Statement::Create if is_one_of(OBJECTS) => self.statement = Statement::Other,
            Statement::Create | Statement::Other => {}
            Statement::Routine => self.take_in_routine(token, &is),
        }
        if token.text == ";" && self.open.is_empty() {
            self.statement = Statement::Next;
            self.last = Last::Code;
        }
    }

    fn take_in_routine(&mut self, token: &Token<'_>, is: &dyn Fn(&str) -> bool) {
        let top = self.open.last().copied();
        if let Last::End { after_an_edge } = self.last {
            let named = [
                ("case", Block::Case),
                ("while", Block::While),
                ("loop", Block::Loop),
                ("repeat", Block::Repeat),
            ];
            let named = named.into_iter().find(|(word, _)| is(word));
            self.last = Last::Code;
            if is("if") {
                return;
            }
            if let Some((_, block)) = named {
                self.close(block, after_an_edge || block == Block::Repeat);
                return;
            }
            self.close_plain(after_an_edge);
        }
        match token.text {
            "(" => self.brackets += 1,
            ")" => self.brackets = self.brackets.saturating_sub(1),
            _ => {}
        }
        let opened = if self.brackets == 0 && is("begin") {
            Some(Block::Begin)
        } else if is("case") {
            Some(Block::Case)
        } else if is("while") {
            Some(Block::While)
        } else if is("loop") {
            Some(Block::Loop)
        } else if is("repeat") && self.last == Last::Edge && top != Some(Block::Case) {
            Some(Block::Repeat)
        } else {
            None
        };
        self.open.extend(opened);
        let is_edge = matches!(token.text, ";" | ":")
            || matches!(opened, Some(Block::Begin | Block::Loop | Block::Repeat))
            || ["then", "else", "do"].into_iter().any(is);
        self.last = if is("end") && (self.brackets == 0 || top == Some(Block::Case)) {
            Last::End {
                after_an_edge: self.last == Last::Edge,
            }
        } else if is_edge {
            Last::Edge
        } else {
            Last::Code
        };
    }

    fn close(&mut self, block: Block, is_in_place: bool) {
        self.is_wrong |= self.open.pop() != Some(block) || !is_in_place;
    }

    fn close_plain(&mut self, after_an_edge: bool) {
        self.is_wrong |= match self.open.pop() {
            Some(Block::Begin) => !after_an_edge,
            Some(Block::Case) => false,
            _ => true,
        };
    }

    pub(super) fn finish(&mut self, text: &str) -> Result<(), String> {
        let is_on = self.is_on;
        let mut blocks = std::mem::take(self);
        self.is_on = is_on;
        if let Last::End { after_an_edge } = blocks.last {
            blocks.close_plain(after_an_edge);
        }
        if !is_on || (blocks.open.is_empty() && !blocks.is_wrong) {
            return Ok(());
        }
        let before = text.as_bytes().get(..blocks.start).unwrap_or(&[]);
        let line = memchr::memchr_iter(b'\n', before).count() + 1;
        Err(format!(
            "has a routine at line {line} in which a block and its END do not match"
        ))
    }
}
