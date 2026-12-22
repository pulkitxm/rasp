use crate::ast::{BinaryTest, Command, TestExpr, Word, WordPart};
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{brace_spans, closes_test, part_literal, unescape};
use crate::token::Token;
use crate::walk::Node;

pub(super) const NUMERIC_OPS: &[&str] = &["-eq", "-ne", "-lt", "-le", "-gt", "-ge"];
pub(super) const FILE_OPS: &[&str] = &["-nt", "-ot", "-ef"];
pub(super) const UNARY_OPS: &str = "abcdefghknoprstuvwxzGLNORS";

#[derive(Clone, Copy)]
pub(super) struct Operand<'a> {
    pub(super) id: Id,
    pub(super) word: &'a Word,
}

#[derive(Clone)]
pub(super) struct Op {
    pub(super) text: String,
    pub(super) raw: String,
    pub(super) span: (usize, usize),
}

pub(super) enum Cond<'a> {
    Word(Operand<'a>),
    Unary(Op, Operand<'a>),
    Binary(Op, Operand<'a>, Operand<'a>),
    Not(usize, Box<Self>),
    Group(Box<Self>),
    And(Op, Box<Self>, Box<Self>),
    Or(Op, Box<Self>, Box<Self>),
}

pub(super) struct Test<'a> {
    pub(super) id: Id,
    pub(super) double: bool,
    pub(super) cond: Cond<'a>,
}

impl Cond<'_> {
    pub(super) fn each(&self, visit: &mut impl FnMut(&Self)) {
        visit(self);
        match self {
            Self::Word(_) | Self::Unary(..) | Self::Binary(..) => {}
            Self::Not(_, x) | Self::Group(x) => x.each(visit),
            Self::And(_, x, y) | Self::Or(_, x, y) => {
                x.each(visit);
                y.each(visit);
            }
        }
    }

    fn join(op: Op, x: Self, y: Self) -> Self {
        if matches!(op.text.as_str(), "&&" | "-a") {
            Self::And(op, Box::new(x), Box::new(y))
        } else {
            Self::Or(op, Box::new(x), Box::new(y))
        }
    }
}

struct Chain<'a> {
    first: Cond<'a>,
    rest: Vec<(Op, Cond<'a>)>,
}

impl<'a> Chain<'a> {
    fn build(self) -> Cond<'a> {
        let mut whole: Option<(Op, Cond<'a>)> = None;
        let mut run = self.first;
        for (op, next) in self.rest {
            if matches!(op.text.as_str(), "&&" | "-a") {
                let left = std::mem::replace(&mut run, next);
                let left = match whole {
                    Some((before, x)) => Cond::join(before, x, left),
                    None => left,
                };
                whole = Some((op, left));
            } else {
                run = Cond::join(op, run, next);
            }
        }
        match whole {
            Some((op, x)) => Cond::join(op, x, run),
            None => run,
        }
    }
}

pub(super) fn tests<'a>(tree: &Tree<'a>) -> Vec<Test<'a>> {
    (0..tree.len())
        .filter_map(|id| {
            let (double, cond) = match tree.node(id) {
                Node::Command(Command::Test(test)) => {
                    let child = tree.children(id).next()?;
                    (true, double_chain(tree, child, &test.x)?.build())
                }
                Node::Command(Command::Call(_)) => (false, single(tree, id)?),
                _ => return None,
            };
            Some(Test { id, double, cond })
        })
        .collect()
}

fn double_chain<'a>(tree: &Tree<'a>, id: Id, expr: &'a TestExpr) -> Option<Chain<'a>> {
    let only = |first| {
        Some(Chain {
            first,
            rest: Vec::new(),
        })
    };
    let child = tree.children(id).next();
    match expr {
        TestExpr::Word(_) => only(Cond::Word(operand(tree, child?)?)),
        TestExpr::Paren(expr) => only(Cond::Group(Box::new(
            double_chain(tree, child?, &expr.x)?.build(),
        ))),
        TestExpr::Unary(expr) if expr.op == Token::ExclMark => {
            let mut chain = double_chain(tree, child?, &expr.x)?;
            chain.first = Cond::Not(expr.op_pos.offset() as usize, Box::new(chain.first));
            Some(chain)
        }
        TestExpr::Unary(expr) => {
            let start = expr.op_pos.offset() as usize;
            let start = tree
                .src
                .get(..start)?
                .rfind(|c: char| !c.is_ascii_alphabetic() && c != '-')?
                + 1;
            let text = first_sign(tree.src.get(start..)?)?;
            only(Cond::Unary(
                op(text, start),
                operand(tree, inner_word(tree, child?)?)?,
            ))
        }
        TestExpr::Binary(expr) => double_binary(tree, id, expr),
    }
}

fn double_binary<'a>(tree: &Tree<'a>, id: Id, expr: &'a BinaryTest) -> Option<Chain<'a>> {
    let mut children = tree.children(id);
    let (left, right) = (children.next()?, children.next()?);
    let start = operator_start(tree.src, tree.span(left).1);
    let logical = matches!(expr.op, Token::AndAnd | Token::OrOr);
    let written = first_sign(tree.text((start, tree.span(right).0))).unwrap_or_default();
    let op = op(if logical { expr.op.text() } else { written }, start);
    if logical {
        let mut chain = double_chain(tree, left, &expr.x)?;
        let more = double_chain(tree, right, &expr.y)?;
        chain.rest.push((op, more.first));
        chain.rest.extend(more.rest);
        return Some(chain);
    }
    let x = operand(tree, inner_word(tree, left)?)?;
    let y = operand(tree, inner_word(tree, right)?)?;
    Some(Chain {
        first: Cond::Binary(op, x, y),
        rest: Vec::new(),
    })
}

pub(super) fn operator_start(src: &str, from: usize) -> usize {
    let mut at = from;
    while let Some(rest) = src.get(at..) {
        if rest.starts_with("\\\n") {
            at += 2;
        } else if rest.starts_with([' ', '\t', '\n', '\r']) {
            at += 1;
        } else if rest.starts_with('#') {
            at += rest.find('\n').unwrap_or(rest.len());
        } else {
            return at;
        }
    }
    from
}

fn inner_word(tree: &Tree<'_>, id: Id) -> Option<Id> {
    match tree.node(id) {
        Node::Word(_) => Some(id),
        Node::Test(TestExpr::Word(_)) => tree.children(id).next(),
        _ => None,
    }
}

fn operand<'a>(tree: &Tree<'a>, id: Id) -> Option<Operand<'a>> {
    match tree.node(id) {
        Node::Word(word) => Some(Operand { id, word }),
        _ => None,
    }
}

fn op(raw: &str, start: usize) -> Op {
    Op {
        text: raw.replace(['\\', '"', '\''], ""),
        raw: raw.to_owned(),
        span: (start, start + raw.len()),
    }
}

struct Reader<'a> {
    items: Vec<(Operand<'a>, &'a str)>,
    at: usize,
}

pub(super) fn source<'a>(tree: &Tree<'a>, id: Id) -> &'a str {
    let (start, stop) = tree.span(id);
    tree.src.get(start..stop).unwrap_or_default()
}

fn single<'a>(tree: &Tree<'a>, id: Id) -> Option<Cond<'a>> {
    if !tree.leads(id) {
        return None;
    }
    let words: Vec<Id> = tree.words(id).map(|(id, _)| id).collect();
    let (first, words) = words.split_first()?;
    if source(tree, *first) != "[" {
        return None;
    }
    let (last, words) = words.split_last()?;
    if !closes_test(source(tree, *last)) {
        return None;
    }
    let items = words
        .iter()
        .map(|id| Some((operand(tree, *id)?, source(tree, *id))))
        .collect::<Option<Vec<_>>>()?;
    let mut reader = Reader { items, at: 0 };
    let cond = reader.chain()?;
    (reader.at == reader.items.len()).then_some(cond)
}

pub(super) fn first_sign(text: &str) -> Option<&str> {
    let quote = text
        .chars()
        .next()
        .filter(|c| matches!(c, '\\' | '"' | '\''));
    let bare = text.get(usize::from(quote.is_some())..)?;
    let len = if let Some(name) = bare.strip_prefix('-') {
        1 + name
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(name.len())
    } else {
        ["==", "!=", "=~", "<=", ">=", "&&", "||", "=", "<", ">", "!"]
            .iter()
            .find(|sign| bare.starts_with(**sign))?
            .len()
    };
    let around = match quote {
        None => 0,
        Some('\\') => 1,
        Some(_) => 2,
    };
    text.get(..len + around)
}

fn is_unary(raw: &str) -> bool {
    raw.strip_prefix('-')
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphabetic()))
}

pub(super) fn is_known_binary(op: &str) -> bool {
    matches!(op, "=" | "==" | "!=" | "=~" | "<" | ">" | "<=" | ">=")
        || NUMERIC_OPS.contains(&op)
        || FILE_OPS.contains(&op)
}

fn is_binary(raw: &str) -> bool {
    let bare = raw
        .strip_prefix('\\')
        .or_else(|| raw.strip_prefix('"')?.strip_suffix('"'))
        .or_else(|| raw.strip_prefix('\'')?.strip_suffix('\''))
        .unwrap_or(raw);
    matches!(bare, "=" | "==" | "!=" | "=~" | "<" | ">" | "<=" | ">=")
        || (is_unary(bare) && !matches!(bare, "-a" | "-o"))
}

impl<'a> Reader<'a> {
    fn raw(&self, ahead: usize) -> Option<&'a str> {
        self.items.get(self.at + ahead).map(|(_, raw)| *raw)
    }

    fn word(&mut self) -> Option<Operand<'a>> {
        let (word, _) = self.items.get(self.at)?;
        self.at += 1;
        Some(*word)
    }

    fn start(&self) -> usize {
        self.items
            .get(self.at)
            .map_or(0, |(word, _)| word.word.pos().offset() as usize)
    }

    fn operator(&mut self) -> Option<Op> {
        let op = op(self.raw(0)?, self.start());
        self.at += 1;
        Some(op)
    }

    fn chain(&mut self) -> Option<Cond<'a>> {
        let first = self.negated()?;
        let mut rest = Vec::new();
        while matches!(self.raw(0), Some("-a" | "-o" | "&&" | "||")) {
            let op = self.operator()?;
            rest.push((op, self.negated()?));
        }
        Some(Chain { first, rest }.build())
    }

    fn negated(&mut self) -> Option<Cond<'a>> {
        let raw = self.raw(0)?;
        let quoted =
            matches!(raw, "\\!" | "'!'" | "\"!\"") && !self.raw(1).is_some_and(is_known_binary);
        if (raw == "!" || quoted) && self.raw(1).is_some() {
            let start = self.start();
            self.at += 1;
            return Some(Cond::Not(start, Box::new(self.term()?)));
        }
        self.term()
    }

    fn term(&mut self) -> Option<Cond<'a>> {
        let raw = self.raw(0)?;
        let more = self.raw(1).is_some();
        if matches!(raw, "(" | "\\(" | "\"(\"" | "'('") && more {
            self.at += 1;
            let inner = self.chain()?;
            if !matches!(self.raw(0), Some(")" | "\\)" | "\")\"" | "')'")) {
                return None;
            }
            self.at += 1;
            return Some(Cond::Group(Box::new(inner)));
        }
        if is_unary(raw) {
            let op = self.operator()?;
            return Some(Cond::Unary(op, self.word()?));
        }
        let x = self.word()?;
        if !self.raw(0).is_some_and(is_binary) {
            return Some(Cond::Word(x));
        }
        let op = self.operator()?;
        Some(Cond::Binary(op, x, self.word()?))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece<'t> {
    Text(&'t str),
    Any,
    One,
    Brace,
}

fn group_end(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0_usize;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(at + 1);
            }
        }
    }
    None
}

const MIN_BUDGET: usize = 1 << 16;

pub(super) fn chunk(text: &str, found: impl Fn(&str) -> bool) -> Option<(usize, usize)> {
    let last = text.rfind(']').unwrap_or_default();
    let mut at = 0;
    while let Some(rest) = text.get(at..).filter(|rest| !rest.is_empty()) {
        let len = plain_length(rest);
        if found(rest.get(..len)?) {
            return Some((at, at + len));
        }
        let more = rest.get(len..)?;
        at += len;
        at += Some(more)
            .filter(|more| more.starts_with('[') && at < last)
            .and_then(bracket_end)
            .unwrap_or(1);
    }
    None
}

fn plain_length(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if "!@{}[*?+".contains(c) {
            return at;
        } else {
            escaped = c == '\\';
        }
    }
    text.len()
}

pub(super) fn bracket_end(text: &str) -> Option<usize> {
    let body = text.get(1..)?;
    let skip = usize::from(body.starts_with(['!', '^']));
    let skip = skip + usize::from(body.get(skip..)?.starts_with(']'));
    let end = body.get(skip..)?.find(']')?;
    (skip + end > 0).then_some(skip + end + 2)
}

fn expands(text: &str) -> bool {
    text.replace("\\,", "").contains(',') || text.contains("..")
}

pub(super) fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut at = 0;
    let mut budget = text.len() * 8 + MIN_BUDGET;
    while let Some(rest) = text.get(at..)
        && let Some(c) = rest.chars().next()
    {
        let found = match c {
            '\\' => {
                at += 1 + rest.chars().nth(1).map_or(0, char::len_utf8);
                continue;
            }
            '*' => Some((Piece::Any, 1)),
            '?' => Some((Piece::One, 1)),
            '[' | '{' if budget < rest.len() => None,
            '[' => bracket_end(rest).map(|len| (Piece::One, len)),
            '{' => group_end(rest, '{', '}')
                .filter(|len| expands(rest.get(..*len).unwrap_or_default()))
                .map(|len| (Piece::Brace, len)),
            _ => None,
        };
        let Some((piece, len)) = found else {
            if matches!(c, '[' | '{') {
                budget = budget.saturating_sub(rest.len());
            }
            at += c.len_utf8();
            continue;
        };
        if from < at {
            out.push(Piece::Text(text.get(from..at).unwrap_or_default()));
        }
        out.push(piece);
        at += len;
        from = at;
    }
    if from < text.len() {
        out.push(Piece::Text(text.get(from..).unwrap_or_default()));
    }
    out
}

pub(super) fn skeleton(word: &Word) -> String {
    let mut out = String::new();
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => out.push_str(&lit.value),
            _ => out.push('\u{1}'),
        }
    }
    out
}

fn has_empty_class(text: &str) -> bool {
    ["[]", "[!]", "[^]"].iter().any(|class| {
        let mut found = text.match_indices(class);
        found.any(|(at, _)| !text.get(..at).is_some_and(|before| before.ends_with('\\')))
    })
}

pub(super) fn is_glob(word: &Word) -> bool {
    let text = skeleton(word);
    word.parts
        .iter()
        .any(|part| matches!(part, WordPart::Glob(_)))
        || has_empty_class(&text)
        || pieces(&text)
            .iter()
            .any(|piece| matches!(piece, Piece::Any | Piece::One))
}

pub(super) fn is_brace(word: &Word) -> bool {
    pieces(&skeleton(word)).contains(&Piece::Brace)
}

pub(in crate::lint::checks) fn only_braces(word: &Word) -> bool {
    let text = skeleton(word);
    let found = pieces(&text);
    found.contains(&Piece::Brace)
        && !found
            .iter()
            .any(|piece| matches!(piece, Piece::Text(text) if text.chars().any(|c| c != '\u{1}')))
}

pub(super) fn constant(word: &Word) -> Option<String> {
    if !brace_spans(word).is_empty() {
        return None;
    }
    let mut out = String::new();
    for (at, part) in word.parts.iter().enumerate() {
        match part {
            WordPart::Lit(lit) => {
                if at == 0 && lit.value.starts_with('~') {
                    return None;
                }
                for piece in pieces(&lit.value) {
                    let Piece::Text(text) = piece else {
                        return None;
                    };
                    out.push_str(&unescape(text, false));
                }
            }
            WordPart::Single(single) if single.dollar => return None,
            WordPart::Double(double) if double.dollar => return None,
            _ => out.push_str(&part_literal(part, false)?),
        }
    }
    Some(out)
}

pub(super) const fn only_part(word: &Word) -> Option<&WordPart> {
    match word.parts.as_slice() {
        [WordPart::Double(double)] => match double.parts.as_slice() {
            [part] => Some(part),
            _ => None,
        },
        [part] => Some(part),
        _ => None,
    }
}
