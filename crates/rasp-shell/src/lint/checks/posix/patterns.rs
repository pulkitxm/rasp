use super::super::super::tree::Id;
use super::Posix;
use crate::ast::{Command, SubstForm, TestExpr, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

type Found = (u16, (usize, usize), &'static str);

struct Open {
    start: usize,
    separated: bool,
    broken: bool,
}

#[derive(Default)]
struct Braces {
    open: Vec<Open>,
    found: Vec<(usize, usize)>,
}

impl Braces {
    fn separate(&mut self) {
        if let Some(open) = self.open.last_mut() {
            open.separated = true;
        }
    }

    fn spoil(&mut self) {
        if let Some(open) = self.open.last_mut() {
            open.broken = true;
        }
    }

    fn close(&mut self, stop: usize) {
        let Some(open) = self.open.pop() else {
            return;
        };
        if open.separated && !open.broken {
            self.found.push((open.start, stop));
        } else {
            self.spoil();
        }
    }

    fn literal(&mut self, text: &str, at: usize) {
        let mut chars = text.char_indices().peekable();
        while let Some((offset, c)) = chars.next() {
            match c {
                '\\' => _ = chars.next(),
                '{' => self.open.push(Open {
                    start: at + offset,
                    separated: false,
                    broken: false,
                }),
                '}' => self.close(at + offset + 1),
                ',' => self.separate(),
                '.' if chars.peek().is_some_and(|(_, next)| *next == '.') => {
                    _ = chars.next();
                    self.separate();
                }
                '$' => self.spoil(),
                _ => {}
            }
        }
    }
}

fn named_class(rest: &str) -> Option<usize> {
    let name = rest.strip_prefix("[:")?;
    let len = name.find(|c: char| !c.is_alphanumeric())?;
    name.get(len..)?.starts_with(":]").then_some(len + 4)
}

fn class_end(text: &str) -> Result<usize, usize> {
    let mut at = 1;
    if text
        .get(at..)
        .is_some_and(|rest| rest.starts_with(['^', '!']))
    {
        at += 1;
    }
    let content = at;
    loop {
        let rest = text.get(at..).unwrap_or_default();
        let c = rest.chars().next().ok_or(at)?;
        if let Some(len) = named_class(rest) {
            at += len;
            continue;
        }
        match c {
            ']' if at > content => return Ok(at + 1),
            '|' | '{' | '}' | '&' | ';' | '<' | '>' | '(' | ')' => return Err(at),
            c if c.is_whitespace() => return Err(at),
            '\\' => at += 1 + rest.chars().nth(1).ok_or(at)?.len_utf8(),
            c => at += c.len_utf8(),
        }
    }
}

pub(super) fn classes(text: &str) -> impl Iterator<Item = (usize, usize)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let rest = text.get(at..)?;
            let next = at + rest.find(['[', '\\'])?;
            let found = text.get(next..)?;
            if found.starts_with('\\') {
                at = next + 1 + found.chars().nth(1).map_or(0, char::len_utf8);
                continue;
            }
            match class_end(found) {
                Ok(len) => {
                    at = next + len;
                    return Some((next, at));
                }
                Err(len) => at = next + len.max(1),
            }
        }
    })
}

impl Posix<'_, '_, '_> {
    fn outside_patterns(&self, id: Id) -> bool {
        let mut inner = id;
        for id in self.tree.ancestors(id) {
            match self.tree.node(id) {
                Node::Part(WordPart::Param(_)) | Node::Arithm(_) => return true,
                Node::Test(TestExpr::Binary(test)) => {
                    return test.op == Token::TsReMatch
                        && self.tree.children(id).next() != Some(inner);
                }
                Node::Redirect(redir) => return redir.is_hdoc(),
                Node::Test(_) | Node::List("orig" | "with" | "offset" | "length") => {}
                _ => return false,
            }
            inner = id;
        }
        false
    }

    pub(super) fn word_patterns(&mut self, id: Id, word: &Word) {
        if self.outside_patterns(id) {
            return;
        }
        let mut braces = Braces::default();
        for part in &word.parts {
            let start = part.pos().offset() as usize;
            let stop = part.end().offset() as usize;
            match part {
                WordPart::Lit(_) => braces.literal(self.text(start, stop), start),
                WordPart::Double(double) if double.dollar => braces.spoil(),
                WordPart::Single(single) if single.dollar => braces.spoil(),
                WordPart::Cmd(cmd)
                    if cmd.form == SubstForm::Backquotes
                        && self.text(start, stop).contains(char::is_whitespace) =>
                {
                    braces.spoil();
                }
                _ => {}
            }
        }
        let first = matches!(
            self.tree.parent(id).map(|id| self.tree.node(id)),
            Some(Node::Command(Command::Call(call)))
                if call.assigns.is_empty() && call.args.first().is_some_and(|first| std::ptr::eq(first, word))
        );
        for (at, part) in word.parts.iter().enumerate() {
            let start = part.pos().offset() as usize;
            let stop = part.end().offset() as usize;
            let found = match part {
                WordPart::Glob(glob) if first && at == 0 && glob.op == Token::GlobExcl => continue,
                WordPart::Lit(_) => self.negated_classes(start, stop),
                WordPart::Glob(_) => self.extended_globs(start, stop),
                _ => continue,
            };
            for (code, span, message) in found {
                if !braces
                    .found
                    .iter()
                    .any(|brace| brace.0 <= span.0 && span.1 <= brace.1)
                {
                    self.all(code, span, message);
                }
            }
        }
        for span in braces.found {
            self.all(3009, span, "POSIX sh has no brace expansion.");
        }
    }

    fn negated_classes(&self, start: usize, stop: usize) -> Vec<Found> {
        let text = self.text(start, stop);
        classes(text)
            .filter(|(from, to)| {
                text.get(*from..*to)
                    .is_some_and(|class| class.contains("[^"))
            })
            .map(|(from, to)| {
                (
                    3026,
                    (start + from, start + to),
                    "POSIX sh negates a bracket pattern with `!`, not with `^`.",
                )
            })
            .collect()
    }

    fn extended_globs(&self, start: usize, stop: usize) -> Vec<Found> {
        let mut open: Vec<Option<usize>> = Vec::new();
        let mut found = self.negated_classes(start, stop);
        let mut last = ' ';
        let mut chars = self.text(start, stop).char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => _ = chars.next(),
                '(' => open.push(matches!(last, '?' | '*' | '+' | '@' | '!').then(|| at - 1)),
                ')' => {
                    if let Some(Some(from)) = open.pop() {
                        found.push((
                            3002,
                            (start + from, start + at + 1),
                            "POSIX sh has no extended patterns.",
                        ));
                    }
                }
                _ => {}
            }
            last = c;
        }
        found
    }
}
