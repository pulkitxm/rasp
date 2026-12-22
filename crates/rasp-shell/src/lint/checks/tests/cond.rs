use std::collections::HashSet;

use crate::ast::{BinaryTest, Command, Redirect, TestExpr, Word, WordPart};
use crate::lexer::is_number;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{part_literal, unescape};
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
    pub(super) number: bool,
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
    let split = split_calls(tree).into_iter().filter_map(|calls| {
        Some(Test {
            id: *calls.first()?,
            double: false,
            cond: single(tree, &calls)?,
        })
    });
    let mut tests: Vec<Test<'a>> = (0..tree.len())
        .filter_map(|id| {
            let (double, cond) = match tree.node(id) {
                Node::Command(Command::Test(test)) => {
                    let child = tree.children(id).next()?;
                    (true, double_chain(tree, child, &test.x)?.build())
                }
                Node::Command(Command::Call(_)) => (false, single(tree, &[id])?),
                _ => return None,
            };
            Some(Test { id, double, cond })
        })
        .chain(split)
        .collect();
    tests.sort_by_key(|test| test.id);
    tests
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
            let rest = tree.src.get(start..)?;
            let text = rest.get(..rest.find([' ', '\t', '\n', '\\'])?)?;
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
    let written = tree
        .text((start, tree.span(right).0))
        .split([' ', '\t', '\n'])
        .next()
        .unwrap_or_default();
    let escaped = !logical && written.starts_with(['\\', '"', '\'', '-']);
    let op = op(if escaped { written } else { expr.op.text() }, start);
    if logical {
        let mut chain = double_chain(tree, left, &expr.x)?;
        let more = double_chain(tree, right, &expr.y)?;
        chain.rest.push((op, more.first));
        chain.rest.extend(more.rest);
        return Some(chain);
    }
    let op = if escaped {
        op
    } else if expr.op == Token::Assgn || expr.op == Token::Equal {
        let text = tree.src.get(start..)?;
        self::op(if text.starts_with("==") { "==" } else { "=" }, start)
    } else {
        op
    };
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
        number: false,
    }
}

enum Item<'a> {
    Word(Operand<'a>, &'a str),
    Op(Op),
}

struct Reader<'a> {
    items: Vec<Item<'a>>,
    at: usize,
}

pub(super) fn source<'a>(tree: &Tree<'a>, id: Id) -> &'a str {
    let (start, stop) = tree.span(id);
    tree.src.get(start..stop).unwrap_or_default()
}

fn single<'a>(tree: &Tree<'a>, calls: &[Id]) -> Option<Cond<'a>> {
    let mut words: Vec<Id> = Vec::new();
    let mut signs: Vec<(usize, Item<'a>)> = Vec::new();
    for call in calls {
        let Node::Command(Command::Call(cmd)) = tree.node(*call) else {
            return None;
        };
        if !cmd.assigns.is_empty() {
            return None;
        }
        if let Some(last) = words.last() {
            let from = tree.span(*last).1;
            let between = tree.text((from, tree.span(*call).0));
            if let Some(at) = between.find(['&', '|']) {
                let sign = between.get(at..at + 2)?;
                signs.push((from + at, Item::Op(op(sign, from + at))));
            }
        }
        words.extend(tree.words(*call).map(|(id, _)| id));
    }
    let (first, words) = words.split_first()?;
    if source(tree, *first) != "[" {
        return None;
    }
    let (last, words) = words.split_last()?;
    if !matches!(source(tree, *last), "]" | "]]") {
        return None;
    }
    let mut items = signs;
    for id in words {
        let (raw, start) = (source(tree, *id), tree.span(*id).0);
        let item = Item::Word(operand(tree, *id)?, raw);
        if let Some(signs) = joined_signs(raw) {
            let mut at = start;
            for sign in signs {
                items.push((at, Item::Op(op(sign, at))));
                at += sign.len();
            }
            if at < tree.span(*id).1 {
                items.push((at, item));
            }
        } else if let Some(sign) = glued(raw) {
            let mut op = op(sign, start);
            op.number = raw.get(2..).is_some_and(is_number);
            items.push((start, Item::Op(op)));
            items.push((start + 2, item));
        } else {
            items.push((start, item));
        }
    }
    let close = tree.span(*last).0;
    for call in calls {
        let owner = tree.parent(*call)?;
        for id in tree.children(owner) {
            if let Node::Redirect(redir) = tree.node(id)
                && tree.span(id).0 < close
            {
                redirect(tree, id, redir, &mut items)?;
            }
        }
    }
    items.sort_by_key(|(start, _)| *start);
    let mut reader = Reader {
        items: items.into_iter().map(|(_, item)| item).collect(),
        at: 0,
    };
    let cond = reader.chain()?;
    (reader.at == reader.items.len()).then_some(cond)
}

fn joined_signs(raw: &str) -> Option<Vec<&str>> {
    let sign = raw.get(..2).filter(|sign| matches!(*sign, "-a" | "-o"))?;
    let rest = raw.get(2..).filter(|rest| !rest.is_empty())?;
    let not = rest.starts_with('!').then(|| rest.get(..1)).flatten();
    let rest = rest.strip_prefix('!').unwrap_or(rest);
    let unary = rest.len() == 2 && rest.starts_with('-');
    let last = unary.then_some(rest);
    (unary || rest.is_empty() || rest.starts_with('$'))
        .then(|| [Some(sign), not, last].into_iter().flatten().collect())
}

fn glued(raw: &str) -> Option<&str> {
    let sign = raw.get(..2)?;
    let next = raw.get(2..)?.chars().next()?;
    (matches!(sign, "\\<" | "\\>") && next != '=').then_some(sign)
}

fn redirect<'a>(
    tree: &Tree<'a>,
    id: Id,
    redir: &Redirect,
    items: &mut Vec<(usize, Item<'a>)>,
) -> Option<()> {
    if !matches!(redir.op, Token::RdrIn | Token::RdrOut) || redir.fd.is_some() {
        return None;
    }
    let start = redir.op_pos.offset() as usize;
    let word = tree.words(id).next()?.0;
    let mut text = redir.op.text().to_owned();
    let target = source(tree, word);
    let joined = target.starts_with('=') && tree.span(word).0 == start + 1;
    if joined {
        text.push('=');
    }
    if !joined || target != "=" {
        items.push((
            tree.span(word).0,
            Item::Word(operand(tree, word)?, "redirected"),
        ));
    }
    let mut op = op(&text, start);
    op.number = joined && target.get(1..).is_some_and(is_number);
    items.push((start, Item::Op(op)));
    Some(())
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
    fn raw(&self, ahead: usize) -> Option<&str> {
        match self.items.get(self.at + ahead)? {
            Item::Word(_, raw) => Some(raw),
            Item::Op(op) => Some(&op.raw)
                .filter(|raw| raw.starts_with(['-', '!']))
                .map(|raw| &**raw),
        }
    }

    fn word(&mut self) -> Option<Operand<'a>> {
        let Item::Word(word, _) = self.items.get(self.at)? else {
            return None;
        };
        self.at += 1;
        Some(*word)
    }

    fn start(&self) -> usize {
        match self.items.get(self.at) {
            Some(Item::Word(word, _)) => word.word.pos().offset() as usize,
            Some(Item::Op(op)) => op.span.0,
            None => 0,
        }
    }

    fn operator(&mut self) -> Option<Op> {
        let start = self.start();
        let op = match self.items.get(self.at)? {
            Item::Word(_, raw) => op(raw, start),
            Item::Op(op) => op.clone(),
        };
        self.at += 1;
        Some(op)
    }

    fn joins(&self) -> bool {
        matches!(self.items.get(self.at), Some(Item::Op(op)) if matches!(op.text.as_str(), "&&" | "||" | "-a" | "-o"))
    }

    fn chain(&mut self) -> Option<Cond<'a>> {
        let first = self.term()?;
        let mut rest = Vec::new();
        while matches!(self.raw(0), Some("-a" | "-o")) || self.joins() {
            let op = self.operator()?;
            rest.push((op, self.term()?));
        }
        Some(Chain { first, rest }.build())
    }

    fn term(&mut self) -> Option<Cond<'a>> {
        let raw = self.raw(0)?.to_owned();
        let raw = raw.as_str();
        let more = self.raw(1).is_some();
        let quoted =
            matches!(raw, "\\!" | "'!'" | "\"!\"") && !self.raw(1).is_some_and(is_known_binary);
        if (raw == "!" || quoted) && more {
            let start = self.start();
            self.at += 1;
            return Some(Cond::Not(start, Box::new(self.term()?)));
        }
        if matches!(raw, "\\(" | "\"(\"" | "'('") && more {
            self.at += 1;
            let inner = self.chain()?;
            if !matches!(self.raw(0), Some("\\)" | "\")\"" | "')'")) {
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
        let binary = match self.items.get(self.at) {
            Some(Item::Op(_)) => !self.joins(),
            Some(Item::Word(_, raw)) => is_binary(raw),
            None => false,
        };
        if !binary {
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
        let len = rest
            .find(['!', '@', '{', '}', '[', '*', '?', '+'])
            .unwrap_or(rest.len());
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

pub(super) fn is_glob(word: &Word) -> bool {
    word.parts
        .iter()
        .any(|part| matches!(part, WordPart::Glob(_)))
        || pieces(&skeleton(word))
            .iter()
            .any(|piece| matches!(piece, Piece::Any | Piece::One))
}

pub(super) fn is_brace(word: &Word) -> bool {
    pieces(&skeleton(word)).contains(&Piece::Brace)
}

pub(super) fn constant(word: &Word) -> Option<String> {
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

pub(super) fn split_tests(tree: &Tree<'_>) -> HashSet<Id> {
    split_calls(tree)
        .into_iter()
        .flat_map(|calls| calls.into_iter().skip(1))
        .collect()
}

fn split_calls(tree: &Tree<'_>) -> Vec<Vec<Id>> {
    let mut found = Vec::new();
    let mut open: Vec<Id> = Vec::new();
    let mut last = 0;
    for id in 0..tree.len() {
        if !matches!(tree.node(id), Node::Command(Command::Call(_))) {
            continue;
        }
        let mut words = tree.words(id).map(|(id, _)| source(tree, id));
        let first = words.next();
        let closed = matches!(words.last().or(first), Some("]" | "]]"));
        let (start, stop) = tree.span(id);
        if !open.is_empty() && start < last {
            continue;
        }
        if first.is_some_and(|text| text.starts_with('[')) {
            open.clear();
            if !closed {
                open.push(id);
            }
        } else if !open.is_empty() {
            let between = tree.src.get(last..start).unwrap_or_default();
            let joined = matches!(
                between.trim_matches(|c: char| c.is_whitespace() || c == '('),
                "&&" | "||"
            );
            open.push(id);
            if closed && (joined || first == Some("]") && between.trim().is_empty()) {
                found.push(std::mem::take(&mut open));
            } else if !joined {
                open.clear();
            }
        }
        last = stop;
    }
    found
}
