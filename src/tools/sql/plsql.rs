use super::lexer::{Kind, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Buffer {
    #[default]
    Statement,
    Create,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Last {
    #[default]
    Other,
    Semicolon,
    As,
    Compound,
    Foreign,
    Itself,
    Kind,
    Type,
    End {
        is_at_an_edge: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    Block,
    Package,
    Case,
}

const LANGUAGES: &[&str] = &["java", "c", "mle", "javascript", "library", "name"];
const KINDS_OF_METHODS: &[&str] = &["member", "static", "map", "order", "constructor"];

#[derive(Debug, Default)]
pub(super) struct Plsql {
    buffer: Buffer,
    start: usize,
    open: Vec<Open>,
    last: Last,
    brackets: usize,
    names_a_routine: bool,
    waits_for_begin: usize,
    is_wrong: bool,
}

impl Plsql {
    pub(super) fn is_in_a_block(&self) -> bool {
        self.buffer == Buffer::Block
    }

    pub(super) fn finish(&mut self) -> Option<usize> {
        let mut block = std::mem::take(self);
        if matches!(block.last, Last::End { .. }) {
            block.close();
        }
        let is_whole = block.open.is_empty() && block.waits_for_begin == 0 && !block.is_wrong;
        (block.is_in_a_block() && !is_whole).then_some(block.start)
    }

    pub(super) fn take(&mut self, token: &Token<'_>, starts_a_statement: bool) {
        let is = |word: &str| {
            token.kind == Kind::Word && !token.member && token.text.eq_ignore_ascii_case(word)
        };
        let is_one_of = |words: &[&str]| words.iter().any(|word| is(word));
        match self.buffer {
            Buffer::Block => self.take_in_a_block(token, &is),
            _ if starts_a_statement && is_one_of(&["begin", "declare"]) => {
                self.start = token.start;
                self.buffer = Buffer::Block;
                if is("begin") {
                    self.open.push(Open::Block);
                } else {
                    self.last = Last::As;
                    self.waits_for_begin = 1;
                }
            }
            _ if starts_a_statement && is("create") => {
                self.start = token.start;
                self.buffer = Buffer::Create;
            }
            Buffer::Create if is_one_of(&["or", "replace", "editionable", "noneditionable"]) => {}
            Buffer::Create
                if is_one_of(&["procedure", "function", "package", "trigger", "type"]) =>
            {
                self.buffer = Buffer::Block;
                self.names_a_routine = is_one_of(&["procedure", "function"]);
                if is("package") {
                    self.open.push(Open::Package);
                } else if is("type") {
                    self.last = Last::Type;
                }
            }
            Buffer::Create | Buffer::Statement => self.buffer = Buffer::Statement,
        }
    }

    fn take_in_a_block(&mut self, token: &Token<'_>, is: &dyn Fn(&str) -> bool) {
        let mut last = std::mem::take(&mut self.last);
        if let Last::End { is_at_an_edge } = last {
            last = Last::Other;
            let ends_a_case = self.open.last() == Some(&Open::Case) && !is_at_an_edge;
            if is("if") || (is("loop") && !ends_a_case) {
                return;
            }
            self.close();
            if is("case") {
                return;
            }
        }
        match token.text {
            "(" => self.brackets += 1,
            ")" => self.brackets = self.brackets.saturating_sub(1),
            _ => {}
        }
        let may_declare = matches!(last, Last::Semicolon | Last::As | Last::Kind);
        if token.text == ";" {
            self.brackets = 0;
            self.names_a_routine = false;
            self.last = Last::Semicolon;
        } else if (is("procedure") || is("function")) && may_declare {
            self.names_a_routine = true;
        } else if (is("is") || is("as")) && self.brackets == 0 && last != Last::Itself {
            self.waits_for_begin += usize::from(self.names_a_routine);
            self.names_a_routine = false;
            self.last = Last::As;
        } else if (is("language") || is("external")) && last == Last::As {
            self.last = Last::Foreign;
        } else if last == Last::Foreign && LANGUAGES.iter().any(|word| is(word)) {
            self.waits_for_begin = self.waits_for_begin.saturating_sub(1);
        } else if is("declare") {
            self.waits_for_begin += 1;
            self.last = Last::As;
        } else if is("begin") {
            self.begin();
        } else if is("case") {
            self.open.push(Open::Case);
        } else if (is("trigger") && last == Last::Compound) || (is("body") && last == Last::Type) {
            self.open.push(Open::Block);
        } else if is("end") {
            self.last = Last::End {
                is_at_an_edge: last == Last::Semicolon,
            };
        } else if is("compound") {
            self.last = Last::Compound;
        } else if is("self") {
            self.last = Last::Itself;
        } else if KINDS_OF_METHODS.iter().any(|kind| is(kind)) {
            self.last = Last::Kind;
        }
    }

    fn begin(&mut self) {
        if self.waits_for_begin > 0 {
            self.waits_for_begin -= 1;
            self.open.push(Open::Block);
        } else if self.open == [Open::Package] {
            self.open = vec![Open::Block];
        } else {
            self.open.push(Open::Block);
        }
    }

    fn close(&mut self) {
        self.is_wrong |= self.open.pop().is_none();
    }
}
