use crate::ast::{File, Redirect, Word, WordPart};
use crate::parser::unquoted_word;
use crate::pos::Pos;
use crate::walk::{Node, Visitor, walk_stmts};

pub(crate) fn would_be_lost(file: &File, text: &str) -> bool {
    let is_mixed = text
        .split_once('\n')
        .is_some_and(|(first, rest)| !first.ends_with('\r') && rest.contains("\r\n"));
    if !is_mixed {
        return false;
    }
    let mut finder = Finder { text, found: false };
    walk_stmts(&file.stmts, &file.last, &mut finder);
    finder.found
}

struct Finder<'t> {
    text: &'t str,
    found: bool,
}

impl Finder<'_> {
    fn look(&mut self, from: Pos, to: Pos, more: usize) {
        let at = |pos: Pos| usize::try_from(pos.offset()).unwrap_or(usize::MAX);
        let end = at(to).saturating_add(more).min(self.text.len());
        let bytes = self.text.as_bytes().get(at(from)..end);
        self.found |=
            bytes.is_some_and(|bytes| bytes.array_windows().any(|pair: &[u8; 2]| pair == b"\r\n"));
    }

    fn look_at_hdoc(&mut self, redir: &Redirect) {
        let close = redir.close_pos();
        let start = redir.body().map_or(close, Word::pos);
        if close.is_valid() {
            let stop = unquoted_word(&redir.word).0;
            self.look(start, close, stop.len() + 2);
        } else if let Some(body) = redir.body() {
            self.look(start, body.end(), 0);
        }
    }
}

impl Visitor for Finder<'_> {
    fn enter(&mut self, node: Node<'_>) -> bool {
        match node {
            Node::Part(WordPart::Single(quoted)) => self.look(quoted.left, quoted.right, 0),
            Node::Part(WordPart::Double(quoted)) => self.look(quoted.left, quoted.right, 0),
            Node::Heredoc(redir) => self.look_at_hdoc(redir),
            _ => {}
        }
        !self.found
    }

    fn leave(&mut self) {}
}
