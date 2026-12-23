use super::lexer::{Kind, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Buffer {
    #[default]
    Statement,
    Create,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Behind {
    #[default]
    Nothing,
    Routine,
    End,
}

#[derive(Debug, Default)]
pub(super) struct Plsql {
    buffer: Buffer,
    start: usize,
    depth: usize,
    is_package: bool,
    behind: Behind,
    waits_for_begin: usize,
    is_wrong: bool,
}

impl Plsql {
    pub(super) fn is_in_a_block(&self) -> bool {
        self.buffer == Buffer::Block
    }

    pub(super) fn finish(&mut self) -> Option<usize> {
        let mut block = std::mem::take(self);
        if block.behind == Behind::End {
            block.close();
        }
        let is_whole = block.depth == 0 && block.waits_for_begin == 0 && !block.is_wrong;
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
                    self.depth = 1;
                } else {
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
                if is_one_of(&["procedure", "function"]) {
                    self.behind = Behind::Routine;
                }
                self.is_package = is("package");
                self.depth = usize::from(self.is_package);
            }
            Buffer::Create | Buffer::Statement => self.buffer = Buffer::Statement,
        }
    }

    fn take_in_a_block(&mut self, token: &Token<'_>, is: &dyn Fn(&str) -> bool) {
        if self.behind == Behind::End {
            self.behind = Behind::Nothing;
            if is("if") || is("loop") {
                return;
            }
            self.close();
            if is("case") {
                return;
            }
        }
        if token.text == ";" {
            self.behind = Behind::Nothing;
        } else if is("procedure") || is("function") {
            self.behind = Behind::Routine;
        } else if self.behind == Behind::Routine && (is("is") || is("as")) {
            self.behind = Behind::Nothing;
            self.waits_for_begin += 1;
        } else if is("language") || is("external") {
            self.waits_for_begin = self.waits_for_begin.saturating_sub(1);
        } else if is("declare") {
            self.waits_for_begin += 1;
        } else if is("begin") {
            if self.waits_for_begin > 0 {
                self.waits_for_begin -= 1;
                self.depth += 1;
            } else if self.is_package && self.depth == 1 {
                self.is_package = false;
            } else {
                self.depth += 1;
            }
        } else if is("case") || is("compound") || (is("body") && !self.is_package) {
            self.depth += 1;
        } else if is("end") {
            self.behind = Behind::End;
        }
    }

    const fn close(&mut self) {
        self.is_wrong |= self.depth == 0;
        self.depth = self.depth.saturating_sub(1);
    }
}
