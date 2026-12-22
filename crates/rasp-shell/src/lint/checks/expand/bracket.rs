use super::super::super::words::literal;
use crate::ast::Word;

pub(super) enum Operand {
    Unary(usize),
    Binary(usize, usize),
}

struct Reader {
    words: Vec<Option<String>>,
    at: usize,
    found: Vec<Operand>,
}

fn unary(word: &str) -> bool {
    word.strip_prefix('-')
        .is_some_and(|op| op.len() == 1 && op.chars().all(|c| c.is_ascii_alphabetic()))
}

fn binary(word: &str) -> bool {
    matches!(
        word,
        "=" | "=="
            | "!="
            | "=~"
            | "<"
            | ">"
            | "<="
            | ">="
            | "-eq"
            | "-ne"
            | "-lt"
            | "-le"
            | "-gt"
            | "-ge"
            | "-nt"
            | "-ot"
            | "-ef"
    )
}

impl Reader {
    fn text(&self, at: usize) -> Option<&str> {
        self.words.get(at)?.as_deref()
    }

    fn ends(&self, at: usize) -> bool {
        at >= self.words.len() || matches!(self.text(at), Some("-a" | "-o" | ")"))
    }

    fn read(&mut self) {
        while self.at < self.words.len() {
            let at = self.at;
            let compared = self.text(at + 1).is_some_and(binary);
            if matches!(self.text(at), Some("!" | "(" | ")" | "-a" | "-o"))
                && (!compared || self.ends(at + 2))
            {
                self.at += 1;
            } else if compared && at + 2 < self.words.len() {
                self.found.push(Operand::Binary(at, at + 2));
                self.at += 3;
            } else if self.text(at).is_some_and(unary) && !self.ends(at + 1) {
                self.found.push(Operand::Unary(at + 1));
                self.at += 2;
            } else {
                self.at += 1;
            }
        }
    }
}

pub(super) fn operands(args: &[Word]) -> Vec<Operand> {
    let mut reader = Reader {
        words: args.iter().map(literal).collect(),
        at: 1,
        found: Vec::new(),
    };
    if matches!(reader.words.last(), Some(Some(end)) if end == "]") {
        drop(reader.words.pop());
    }
    reader.read();
    reader.found
}
