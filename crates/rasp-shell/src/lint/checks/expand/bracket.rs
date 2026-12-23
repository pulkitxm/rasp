use super::super::super::words::{closes_test, literal};
use crate::ast::Word;

pub(super) enum Operand {
    Unary(char, usize),
    Binary(usize, usize),
    Single(usize),
}

struct Reader {
    words: Vec<Option<String>>,
    at: usize,
    found: Vec<Operand>,
}

fn unary(word: &str) -> Option<char> {
    let mut op = word.strip_prefix('-')?.chars();
    let letter = op.next().filter(char::is_ascii_alphabetic)?;
    op.next().is_none().then_some(letter)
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
            } else if let Some(op) = self.text(at).and_then(unary)
                && !self.ends(at + 1)
            {
                self.found.push(Operand::Unary(op, at + 1));
                self.at += 2;
            } else {
                self.found.push(Operand::Single(at));
                self.at += 1;
            }
        }
    }
}

pub(super) fn operands(args: &[Word]) -> Vec<Operand> {
    let mut reader = Reader {
        words: args
            .iter()
            .map(|word| literal(word).map(String::from))
            .collect(),
        at: 1,
        found: Vec::new(),
    };
    if matches!(reader.words.last(), Some(Some(end)) if closes_test(end)) {
        drop(reader.words.pop());
    }
    reader.read();
    reader.found
}
