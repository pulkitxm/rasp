use std::collections::HashSet;

use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::commands::{Cmd, globs};
use super::pipes::is_pipe;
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
    Unary(&'a str, Span, &'a Word),
    Binary(&'a str, &'a Word, &'a Word),
    Not(Span, Box<Self>),
    Group(Box<Self>),
    Join(bool, Vec<Self>, Vec<Span>),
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
        let mut marks = Vec::new();
        loop {
            items.push(if all { self.one()? } else { self.joined(true)? });
            if self.peek(0) != Some(mark) {
                break;
            }
            marks.push(bounds(self.next()?));
        }
        if marks.is_empty() {
            return items.pop();
        }
        Some(Cond::Join(all, items, marks))
    }

    fn one(&mut self) -> Option<Cond<'a>> {
        let left = self.words.len() - self.at.min(self.words.len());
        if left >= 3
            && let Some(op) = self.peek(1).filter(|op| COMPARE.contains(op))
        {
            let first = self.next()?;
            self.at += 1;
            return Some(Cond::Binary(op, first, self.next()?));
        }
        if left < 2 {
            return self.next().map(Cond::Word);
        }
        match self.peek(0) {
            Some("!") => {
                let mark = bounds(self.next()?);
                if self.peek(0) == Some("!") {
                    return None;
                }
                Some(Cond::Not(mark, Box::new(self.one()?)))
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
                let mark = bounds(self.next()?);
                Some(Cond::Unary(op, mark, self.next()?))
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
                return Cond::Not((start, start + 1), Box::new(convert(tree, &unary.x)));
            }
            let length = if tree
                .src
                .get(start..)
                .is_some_and(|rest| rest.starts_with("-a"))
            {
                "-a"
            } else {
                unary.op.text()
            };
            match &unary.x {
                TestExpr::Word(word) => Cond::Unary(length, (start, start + length.len()), word),
                other => convert(tree, other),
            }
        }
        TestExpr::Binary(binary) => {
            if let (TestExpr::Word(left), TestExpr::Word(right)) = (&binary.x, &binary.y)
                && !matches!(binary.op, Token::AndAnd | Token::OrOr)
            {
                return Cond::Binary(binary.op.text(), left, right);
            }
            let mut items = vec![convert(tree, &binary.x)];
            let mut marks = vec![mark(tree, &binary.x)];
            let mut rest = &binary.y;
            while let TestExpr::Binary(next) = rest
                && next.op == binary.op
            {
                items.push(convert(tree, &next.x));
                marks.push(mark(tree, &next.x));
                rest = &next.y;
            }
            items.push(convert(tree, rest));
            Cond::Join(binary.op == Token::AndAnd, items, marks)
        }
    }
}

fn mark(tree: &Tree<'_>, before: &TestExpr) -> Span {
    let stop = before.end().offset() as usize;
    let rest = tree.src.get(stop..).unwrap_or_default();
    let start = stop + rest.find(['&', '|']).unwrap_or_default();
    (start, start + 2)
}

pub(super) fn is_test(tree: &Tree<'_>, stmt: Id) -> bool {
    tree.children(stmt).any(|id| match tree.node(id) {
        Node::Command(Command::Test(_)) => true,
        Node::Command(Command::Call(call)) if call.assigns.is_empty() => {
            let cmd = Cmd::new(tree, id);
            call.args.first().and_then(bare) == Some("[")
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
                    if bare(first) == Some("[") && bare(last) == Some("]") =>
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
    let single = match tree.node(id) {
        Node::Command(Command::Test(_)) => false,
        Node::Command(Command::Call(call)) => {
            if call.args.first().and_then(bare) != Some("[") {
                return;
            }
            true
        }
        _ => return,
    };
    let Some(cond) = of(tree, id).filter(|_| !redirected(tree, id)) else {
        return;
    };
    if let Cond::Join(true, items, marks) = &cond
        && let (
            [
                first @ Cond::Binary(_, left, _),
                second @ Cond::Binary(_, right, _),
                ..,
            ],
            [mark, ..],
        ) = (items.as_slice(), marks.as_slice())
        && literal(left).is_none()
        && literal(right).is_none()
        && opposed(tree, first, second)
    {
        report_opposed(lint, *mark);
    }
    inspect(lint, &cond, single);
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

fn inspect(lint: &mut Lint<'_, '_>, cond: &Cond<'_>, single: bool) {
    match cond {
        Cond::Word(word) => alone(lint, word),
        Cond::Unary(op, span, word) => {
            if matches!(*op, "-n" | "-z")
                && let Some(span) = constant(&word.parts)
            {
                report_constant(lint, span);
            }
            if *op == "-a" {
                lint.span(
                    2331,
                    Severity::Style,
                    *span,
                    "Use `-e` to test that a file exists. `-a` also means `and`.",
                );
            }
        }
        Cond::Binary(..) => {}
        Cond::Not(span, inner) => {
            if single && matches!(**inner, Cond::Unary("-a" | "-o", ..)) {
                lint.span(
                    2332,
                    Severity::Error,
                    *span,
                    "`!` before `-a` or `-o` is read as text to compare. Use `[[ ]]`.",
                );
            }
            inspect(lint, inner, single);
        }
        Cond::Group(inner) => inspect(lint, inner, single),
        Cond::Join(_, items, _) => {
            for item in items {
                inspect(lint, item, single);
            }
        }
    }
}

fn alone(lint: &mut Lint<'_, '_>, word: &Word) {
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
    if (text.is_some() && !dollar && !glob) || equals(word) {
        return;
    }
    if let Some(span) = constant(&word.parts) {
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
    word.parts.len() > 1
        && word.parts.iter().any(|part| {
            super::super::words::part_literal(part, false).is_some_and(|text| text.contains('='))
        })
}

fn constant(parts: &[WordPart]) -> Option<Span> {
    parts.iter().find_map(|part| {
        let whole = (part.pos().offset() as usize, part.end().offset() as usize);
        match part {
            WordPart::Lit(lit) => {
                let (start, stop) = unquoted(&lit.value)?;
                Some((whole.0 + start, whole.0 + stop))
            }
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

fn fixed(word: &Word) -> Option<String> {
    let simple = word.parts.iter().all(|part| match part {
        WordPart::Lit(lit) => {
            !globs(&lit.value)
                && !lit.value.starts_with('~')
                && !super::super::flow::has_braces(&lit.value)
        }
        WordPart::Single(single) => !single.dollar,
        WordPart::Double(double) => !double.dollar,
        _ => false,
    });
    literal(word).filter(|_| simple)
}

fn opposed(tree: &Tree<'_>, first: &Cond<'_>, second: &Cond<'_>) -> bool {
    let (Some(first), Some(second)) = (equality(tree, first), equality(tree, second)) else {
        return false;
    };
    first.0 == second.0 && first.1 == second.1 && first.2 != second.2
}

fn equality<'t>(tree: &Tree<'t>, cond: &Cond<'t>) -> Option<(&'t str, &'t str, String)> {
    let Cond::Binary(op @ ("=" | "==" | "-eq"), left, right) = *cond else {
        return None;
    };
    let (word, value) = match (fixed(left), fixed(right)) {
        (None, Some(value)) if literal(left).is_none() => (left, value),
        (Some(value), None) if literal(right).is_none() => (right, value),
        _ => return None,
    };
    if op == "-eq" && (value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let (start, stop) = bounds(word);
    Some((op, tree.src.get(start..stop)?, value))
}

fn report_opposed(lint: &mut Lint<'_, '_>, span: Span) {
    lint.span(
        2333,
        Severity::Warning,
        span,
        "One value cannot equal both texts. Use `||`.",
    );
}

fn plain_test<'a>(tree: &Tree<'a>, stmt: Id) -> Option<Cond<'a>> {
    if !matches!(tree.node(stmt), Node::Stmt(stmt) if !stmt.negated && !stmt.background) {
        return None;
    }
    let id = tree
        .children(stmt)
        .find(|id| matches!(tree.node(*id), Node::Command(_)))?;
    if matches!(tree.node(id), Node::Command(Command::Call(call))
        if call.args.first().and_then(bare) != Some("["))
    {
        return None;
    }
    of(tree, id).filter(|cond| matches!(cond, Cond::Binary(..)))
}

const fn is_list(cmd: &Command) -> bool {
    matches!(cmd, Command::Binary(binary) if matches!(binary.op, Token::AndAnd | Token::OrOr))
}

struct Chain {
    leaves: Vec<Id>,
    marks: Vec<(Token, usize)>,
}

fn chain(tree: &Tree<'_>, id: Id) -> Option<Chain> {
    let Node::Command(cmd) = tree.node(id) else {
        return None;
    };
    let inside = tree
        .parent(id)
        .and_then(|stmt| Some((stmt, tree.parent(stmt)?)))
        .is_some_and(|(stmt, id)| {
            stmt == id + 1 && matches!(tree.node(id), Node::Command(cmd) if is_list(cmd))
        });
    if inside || !is_list(cmd) {
        return None;
    }
    let mut leaves = Vec::new();
    let mut marks = Vec::new();
    let mut id = id;
    while let Node::Command(Command::Binary(binary)) = tree.node(id) {
        marks.push((binary.op, binary.op_pos.offset() as usize));
        leaves.push(tree.after(id + 1));
        match tree
            .children(id + 1)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))
        {
            Some(inner) if matches!(tree.node(inner), Node::Command(cmd) if is_list(cmd)) => {
                id = inner;
            }
            _ => {
                leaves.push(id + 1);
                break;
            }
        }
    }
    leaves.reverse();
    marks.reverse();
    Some(Chain { leaves, marks })
}

pub(super) fn chained(lint: &mut Lint<'_, '_>, id: Id, inner: &mut HashSet<usize>) {
    let tree = lint.tree;
    let Some(chain) = chain(tree, id) else {
        return;
    };
    let alls = chain
        .marks
        .iter()
        .take_while(|(op, _)| *op == Token::AndAnd)
        .count();
    if alls > 0
        && let Some(first) = chain.leaves.first().and_then(|id| plain_test(tree, *id))
    {
        for (leaf, (_, start)) in chain.leaves.iter().skip(1).zip(&chain.marks).take(alls) {
            if plain_test(tree, *leaf).is_some_and(|cond| opposed(tree, &first, &cond)) {
                report_opposed(lint, (*start, start + 2));
            }
        }
    }
    split(lint, &chain, inner);
}

struct Piece<'a> {
    assigns: usize,
    words: Vec<&'a Word>,
}

fn piece<'a>(tree: &Tree<'a>, stmt: Id, first: bool) -> Option<Piece<'a>> {
    let mut stmt = stmt;
    loop {
        let id = tree
            .children(stmt)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))?;
        match tree.node(id) {
            Node::Command(Command::Call(call)) => {
                return Some(Piece {
                    assigns: call.assigns.len(),
                    words: call.args.iter().collect(),
                });
            }
            Node::Command(cmd) if is_pipe(cmd) => {
                stmt = if first { id + 1 } else { tree.after(id + 1) };
            }
            _ => return None,
        }
    }
}

fn side<'a>(assigns: usize, words: &[&'a Word]) -> Option<Vec<Cond<'a>>> {
    match (assigns, words) {
        (1, []) => Some(Vec::new()),
        (0, [word]) if bare(word).is_some_and(|text| text.len() == 2 && text.starts_with('-')) => {
            None
        }
        (0, words) => parse(words).map(|cond| vec![cond]),
        _ => None,
    }
}

fn split(lint: &mut Lint<'_, '_>, chain: &Chain, inner: &mut HashSet<usize>) {
    let tree = lint.tree;
    let mut open: Option<(usize, Vec<Cond<'_>>)> = None;
    for (at, leaf) in chain.leaves.iter().enumerate() {
        if let Some((start, mut conds)) = open.take()
            && let Some(piece) = piece(tree, *leaf, true)
        {
            let closed = match piece.words.as_slice() {
                [words @ .., last] if bare(last) == Some("]") => Some(words),
                _ => None,
            };
            let words = closed.unwrap_or(&piece.words);
            if let Some(cond) = side(piece.assigns, words) {
                conds.extend(cond);
                if closed.is_none() {
                    open = Some((start, conds));
                    continue;
                }
                let marks = chain.marks.get(start..at).unwrap_or_default();
                inner.extend(marks.iter().map(|(_, start)| *start));
                report_split(lint, marks);
                for cond in &conds {
                    inspect(lint, cond, true);
                }
            }
            continue;
        }
        if let Some(piece) = piece(tree, *leaf, false)
            && let [first, words @ ..] = piece.words.as_slice()
            && bare(first) == Some("[")
            && words.last().and_then(|word| bare(word)) != Some("]")
        {
            open = side(piece.assigns, words).map(|conds| (at, conds));
        }
    }
}

fn report_split(lint: &mut Lint<'_, '_>, marks: &[(Token, usize)]) {
    for (op, start) in marks {
        let (code, message) = if *op == Token::AndAnd {
            (2107, "`&&` ends the command `[`. Use `[ a ] && [ b ]`.")
        } else {
            (2109, "`||` ends the command `[`. Use `[ a ] || [ b ]`.")
        };
        lint.span(code, Severity::Error, (*start, start + 2), message);
    }
}
