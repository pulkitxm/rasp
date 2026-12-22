use super::super::tree::{Id, Tree};
use super::super::words::{brace_spans, closes_test, literal, outside};
use super::commands::{Cmd, globs};
use super::tests::only_braces;
use super::{Lint, Severity};
use crate::ast::{Command, DblQuoted, TestExpr, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const COMPARE: &[&str] = &[
    "=", "==", "!=", "=~", "<", ">", "\\<", "\\>", "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-nt",
    "-ot", "-ef",
];
const DEEPEST: usize = 100;

type Span = (usize, usize);

pub(super) enum Cond<'a> {
    Word(&'a Word),
    Unary(&'a str, &'a Word),
    Binary,
    Not(Box<Self>),
    Group(Box<Self>),
    Join(Vec<Self>),
}

fn bounds(word: &Word) -> Span {
    (word.pos().offset() as usize, word.end().offset() as usize)
}

const fn bare(word: &Word) -> Option<&str> {
    match word.parts.as_slice() {
        [WordPart::Lit(lit)] => Some(lit.value.as_str()),
        _ => None,
    }
}

struct Reader<'s, 'a> {
    words: &'s [&'a Word],
    at: usize,
    depth: usize,
}

impl<'a> Reader<'_, 'a> {
    fn peek(&self, ahead: usize) -> Option<&'a str> {
        self.words.get(self.at + ahead).and_then(|word| bare(word))
    }

    fn next(&mut self) -> Option<&'a Word> {
        let word = self.words.get(self.at).copied();
        self.at += 1;
        word
    }

    fn joined(&mut self, all: bool) -> Option<Cond<'a>> {
        let mark = if all { "-a" } else { "-o" };
        let mut items = Vec::new();
        loop {
            items.push(if all { self.one()? } else { self.joined(true)? });
            if self.peek(0) != Some(mark) {
                break;
            }
            self.at += 1;
        }
        if items.len() == 1 {
            return items.pop();
        }
        Some(Cond::Join(items))
    }

    fn compared(&mut self) -> Option<Cond<'a>> {
        let word = self.next()?;
        let flag = |op: &str| op.len() == 2 && op.starts_with('-') && !matches!(op, "-a" | "-o");
        let known = |op: &str| flag(op) || COMPARE.contains(&op);
        if self.words.len() < self.at + 2 || !self.peek(0).is_some_and(known) {
            return Some(Cond::Word(word));
        }
        self.at += 2;
        Some(Cond::Binary)
    }

    fn one(&mut self) -> Option<Cond<'a>> {
        let left = self.words.len() - self.at.min(self.words.len());
        if left >= 3 && self.peek(1).is_some_and(|op| COMPARE.contains(&op)) {
            self.at += 3;
            return Some(Cond::Binary);
        }
        if left < 2 {
            return self.next().map(Cond::Word);
        }
        match self.peek(0) {
            Some("!") => {
                self.at += 1;
                let inner = if self.peek(0) == Some("!") {
                    self.compared()
                } else {
                    self.one()
                };
                Some(Cond::Not(Box::new(inner?)))
            }
            Some("\\(") => {
                self.at += 1;
                self.depth += 1;
                if self.depth > DEEPEST {
                    return None;
                }
                let inner = self.joined(false)?;
                self.depth -= 1;
                if self.peek(0) != Some("\\)") {
                    return None;
                }
                self.at += 1;
                Some(Cond::Group(Box::new(inner)))
            }
            Some(op) if op.len() == 2 && op.starts_with('-') => {
                self.at += 1;
                Some(Cond::Unary(op, self.next()?))
            }
            _ => self.next().map(Cond::Word),
        }
    }
}

fn parse<'a>(words: &[&'a Word]) -> Option<Cond<'a>> {
    let mut reader = Reader {
        words,
        at: 0,
        depth: 0,
    };
    let cond = reader.joined(false)?;
    (reader.at == words.len()).then_some(cond)
}

fn convert<'a>(tree: &Tree<'_>, expr: &'a TestExpr) -> Cond<'a> {
    match expr {
        TestExpr::Word(word) => Cond::Word(word),
        TestExpr::Paren(paren) => Cond::Group(Box::new(convert(tree, &paren.x))),
        TestExpr::Unary(unary) => {
            let start = unary.op_pos.offset() as usize;
            if unary.op == Token::ExclMark {
                return Cond::Not(Box::new(convert(tree, &unary.x)));
            }
            let op = if tree
                .src
                .get(start..)
                .is_some_and(|rest| rest.starts_with("-a"))
            {
                "-a"
            } else {
                unary.op.text()
            };
            match &unary.x {
                TestExpr::Word(word) => Cond::Unary(op, word),
                other => convert(tree, other),
            }
        }
        TestExpr::Binary(binary) => {
            if matches!(
                (&binary.x, &binary.y),
                (TestExpr::Word(_), TestExpr::Word(_))
            ) && !matches!(binary.op, Token::AndAnd | Token::OrOr)
            {
                return Cond::Binary;
            }
            let mut items = vec![convert(tree, &binary.x)];
            let mut rest = &binary.y;
            while let TestExpr::Binary(next) = rest
                && next.op == binary.op
            {
                items.push(convert(tree, &next.x));
                rest = &next.y;
            }
            items.push(convert(tree, rest));
            Cond::Join(items)
        }
    }
}

pub(super) fn is_test(tree: &Tree<'_>, stmt: Id) -> bool {
    tree.children(stmt).any(|id| match tree.node(id) {
        Node::Command(Command::Test(_)) => true,
        Node::Command(Command::Call(call)) if call.assigns.is_empty() => {
            let cmd = Cmd::new(tree, id);
            (tree.leads(id) && call.args.first().and_then(bare) == Some("["))
                || cmd.name.as_deref().and_then(|name| name.rsplit('/').next()) == Some("test")
        }
        _ => false,
    })
}

pub(super) fn of<'a>(tree: &Tree<'a>, id: Id) -> Option<Cond<'a>> {
    match tree.node(id) {
        Node::Command(Command::Test(test)) => Some(convert(tree, &test.x)),
        Node::Command(Command::Call(call)) if call.assigns.is_empty() => {
            let words: Vec<&Word> = call.args.iter().collect();
            match words.as_slice() {
                [first, inner @ .., last]
                    if bare(first) == Some("[")
                        && bare(last).is_some_and(closes_test)
                        && tree.leads(id) =>
                {
                    parse(inner)
                }
                [first, inner @ ..] if bare(first) == Some("test") => parse(inner),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let bracketed = match tree.node(id) {
        Node::Command(Command::Test(_)) => true,
        Node::Command(Command::Call(call)) => call.args.first().and_then(bare) == Some("["),
        _ => false,
    };
    if !bracketed {
        return;
    }
    let Some(cond) = of(tree, id).filter(|_| !redirected(tree, id)) else {
        return;
    };
    inspect(lint, &cond);
}

fn redirected(tree: &Tree<'_>, id: Id) -> bool {
    let (Some(Node::Stmt(stmt)), Node::Command(Command::Call(call))) =
        (tree.parent(id).map(|id| tree.node(id)), tree.node(id))
    else {
        return false;
    };
    let last = call.args.last().map(|word| word.pos().offset());
    stmt.redirs
        .iter()
        .any(|redir| Some(redir.op_pos.offset()) < last)
}

fn inspect(lint: &mut Lint<'_, '_>, cond: &Cond<'_>) {
    match cond {
        Cond::Word(word) => alone(lint, word),
        Cond::Unary(op, word) => {
            if matches!(*op, "-n" | "-z")
                && let Some(span) = constant(word)
            {
                report_constant(lint, span);
            }
        }
        Cond::Binary => {}
        Cond::Not(inner) => {
            inspect(lint, inner);
        }
        Cond::Group(inner) => inspect(lint, inner),
        Cond::Join(items) => {
            for item in items {
                inspect(lint, item);
            }
        }
    }
}

fn alone(lint: &mut Lint<'_, '_>, word: &Word) {
    if only_braces(word) {
        return;
    }
    let text = literal(word);
    if text.as_deref() == Some("1") {
        lint.span(
            2161,
            Severity::Style,
            bounds(word),
            "This is always true. Use `true`.",
        );
        return;
    }
    let dollar = word.parts.iter().any(|part| match part {
        WordPart::Single(single) => single.dollar,
        WordPart::Double(double) => double.dollar,
        _ => false,
    });
    let glob = text.is_some()
        && word
            .parts
            .iter()
            .any(|part| matches!(part, WordPart::Lit(lit) if globs(&lit.value)));
    if (text.is_some() && !dollar && !glob && brace_spans(word).is_empty()) || equals(word) {
        return;
    }
    if let Some(span) = constant(word) {
        report_constant(lint, span);
    }
}

fn report_constant(lint: &mut Lint<'_, '_>, span: Span) {
    lint.span(
        2157,
        Severity::Error,
        span,
        "This text is never empty, so the test always gives the same result.",
    );
}

fn equals(word: &Word) -> bool {
    word.parts.iter().any(|part| {
        super::super::words::part_literal(part, false).is_some_and(|text| text.contains('='))
    })
}

fn constant(word: &Word) -> Option<Span> {
    let braces = brace_spans(word);
    word.parts.iter().find_map(|part| {
        let whole = (part.pos().offset() as usize, part.end().offset() as usize);
        let kept = outside(&braces, whole);
        if kept.is_empty() {
            return None;
        }
        match part {
            WordPart::Lit(lit) => kept.into_iter().find_map(|(from, to)| {
                let text = lit
                    .value
                    .get(from - whole.0..)
                    .map(|text| text.get(..to - from).unwrap_or(text))?;
                let (start, stop) = unquoted(text)?;
                Some((from + start, from + stop))
            }),
            WordPart::Single(single) => (!single.value.is_empty()).then_some(whole),
            WordPart::Double(double) if double.dollar => (!double.parts.is_empty()
                && double
                    .parts
                    .iter()
                    .all(|part| matches!(part, WordPart::Lit(_))))
            .then_some(whole),
            WordPart::Double(double) => quoted(double),
            _ => None,
        }
    })
}

fn quoted(double: &DblQuoted) -> Option<Span> {
    double.parts.iter().find_map(|part| {
        let WordPart::Lit(lit) = part else {
            return None;
        };
        let start = lit.pos.offset() as usize;
        let stop = match lit.value.char_indices().find(|(_, c)| *c == '$') {
            Some((0, _)) => 1,
            Some((at, _)) if !escaped(&lit.value, at) => at,
            _ => lit.value.len(),
        };
        (stop > 0).then_some((start, start + stop))
    })
}

fn escaped(text: &str, at: usize) -> bool {
    text.get(..at)
        .is_some_and(|before| before.bytes().rev().take_while(|c| *c == b'\\').count() % 2 == 1)
}

fn unquoted(text: &str) -> Option<Span> {
    let mut start = 0;
    while let Some(rest) = text.get(start..).filter(|rest| !rest.is_empty()) {
        let first = rest.chars().next()?;
        let skipped = match first {
            '*' | '?' => 1,
            '[' => class(rest),
            '{' => braces(rest),
            '}' | '@' | '!' | '+' | '$' => return Some((start, start + 1)),
            _ => return Some((start, start + run(rest))),
        };
        if skipped == 0 {
            return Some((start, start + 1));
        }
        start += skipped;
    }
    None
}

fn run(text: &str) -> usize {
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '{' | '}' | '*' | '?' | '[' | '@' | '!' | '+' | '$' => return at,
            _ => {}
        }
    }
    text.len()
}

fn class(text: &str) -> usize {
    text.char_indices()
        .skip(2)
        .find(|(_, c)| *c == ']')
        .map_or(0, |(at, _)| at + 1)
}

fn braces(text: &str) -> usize {
    text.split_once('}').map_or(0, |(inner, _)| {
        if inner.contains(',') || inner.contains("..") {
            inner.len() + 1
        } else {
            0
        }
    })
}
