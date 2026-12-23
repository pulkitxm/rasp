use std::collections::HashSet;

use super::cond::{constant, operator_start, source};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Assign, Command, ParamExp, Word, WordPart};
use crate::lexer::MASK;
use crate::lint::reader::is_sum;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{assign_name, is_name, literal};
use crate::token::Token;
use crate::walk::Node;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    None,
    Loose,
    Strict,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let maps = maps(tree);
    let mut places = vec![Place::None; tree.len()];
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Arithm(expr) => {
                let place = place(tree, &maps, &places, id);
                if let Some(slot) = places.get_mut(id) {
                    *slot = place;
                }
                if place != Place::None {
                    expression(lint, id, expr, place);
                }
            }
            Node::Part(WordPart::Arithm(part)) if part.bracket => {
                lint.at(
                    2007,
                    Severity::Style,
                    id,
                    "`$[ ]` is an old form. Use `$(( ))`.",
                );
            }
            Node::Command(Command::Let(cmd)) if lint.shell != Shell::Ksh => {
                if let Some(ArithmExpr::Word(word)) = cmd.exprs.last()
                    && !matches!(word.parts.as_slice(), [WordPart::Lit(_)])
                {
                    fractions(lint, word);
                }
            }
            Node::Command(Command::Call(call)) => {
                if let [word] = call.args.as_slice()
                    && let [WordPart::Arithm(part)] = word.parts.as_slice()
                    && !part.bracket
                    && let Some((id, _)) = tree.words(id).next()
                {
                    lint.at(
                        2084,
                        Severity::Error,
                        id,
                        "The result runs as a command. Use `(( ))`, or `:` in front.",
                    );
                }
            }
            _ => {}
        }
    }
}

fn maps<'a>(tree: &Tree<'a>) -> HashSet<&'a str> {
    let mut maps = HashSet::new();
    for id in 0..tree.len() {
        let Node::Command(Command::Decl(decl)) = tree.node(id) else {
            continue;
        };
        if !matches!(decl.variant.value.as_str(), "declare" | "local" | "typeset") {
            continue;
        }
        let is_map = decl
            .args
            .iter()
            .filter_map(option)
            .any(|text| text.starts_with('-') && !text.starts_with("--") && text.contains('A'));
        if is_map {
            maps.extend(decl.args.iter().filter_map(declared));
        }
    }
    maps
}

fn option(assign: &Assign) -> Option<String> {
    if assign.name.is_some() {
        return None;
    }
    assign.value.as_ref().and_then(literal).map(String::from)
}

fn declared(assign: &Assign) -> Option<&str> {
    let quoted = assign.value.as_ref().and_then(crate::lint::flow::plain);
    assign_name(assign).or_else(|| quoted.filter(|name| is_name(name)))
}

fn place(tree: &Tree<'_>, maps: &HashSet<&str>, places: &[Place], id: Id) -> Place {
    let Some(parent) = tree.parent(id) else {
        return Place::None;
    };
    match tree.node(parent) {
        Node::Arithm(_) => places.get(parent).copied().unwrap_or(Place::None),
        Node::Part(WordPart::Arithm(part)) if part.bracket => bracket(tree, places, parent),
        Node::Part(WordPart::Arithm(_))
        | Node::Command(Command::Arithm(_))
        | Node::List("expr") => Place::Strict,
        Node::Command(Command::Let(_)) => Place::Loose,
        Node::Part(WordPart::Param(param)) if param.naked_index() => {
            let outer = tree
                .ancestors(parent)
                .find(|id| matches!(tree.node(*id), Node::Arithm(_)))
                .and_then(|id| places.get(id).copied());
            subscript(param_text(param), maps, outer.unwrap_or(Place::None))
        }
        Node::Assign(assign) => {
            if assign.value.is_none() && assign.array.is_none() && assign.naked {
                return Place::None;
            }
            subscript(assign_name(assign), maps, Place::Strict)
        }
        Node::Elem(_) => {
            let name = tree.ancestors(parent).find_map(|id| match tree.node(id) {
                Node::Assign(assign) => Some(assign_name(assign)),
                _ => None,
            });
            subscript(name.flatten(), maps, Place::Strict)
        }
        _ => Place::None,
    }
}

fn bracket(tree: &Tree<'_>, places: &[Place], id: Id) -> Place {
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Assign(_) => return Place::Strict,
            Node::Arithm(_) => {
                return places
                    .get(id)
                    .copied()
                    .unwrap_or(Place::None)
                    .max(Place::Loose);
            }
            Node::Stmt(_) | Node::Part(WordPart::Param(_)) => break,
            _ => {}
        }
    }
    Place::Loose
}

fn param_text(param: &ParamExp) -> Option<&str> {
    param.param.as_ref().map(|name| name.value.as_str())
}

fn subscript(name: Option<&str>, maps: &HashSet<&str>, place: Place) -> Place {
    if name.is_some_and(|name| maps.contains(name)) {
        Place::None
    } else {
        place
    }
}

fn expression(lint: &mut Lint<'_, '_>, id: Id, expr: &ArithmExpr, place: Place) {
    match expr {
        ArithmExpr::Word(word) => {
            if place == Place::Strict {
                dollar(lint, id, word);
            }
            octal(lint, id, word);
            if place == Place::Strict {
                decimal(lint, id);
            } else if place == Place::Loose {
                loose_decimal(lint, id, word);
            }
        }
        ArithmExpr::Binary(expr) => {
            let mut children = lint.tree.children(id);
            if let (Some(x), Some(y)) = (children.next(), children.next()) {
                match expr.op {
                    Token::Star => rounding(lint, x, y, &expr.x),
                    Token::OrOr | Token::AndAnd => {
                        logical(lint, expr.op, (x, &expr.x), (y, &expr.y));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn dollar(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let [WordPart::Param(param)] = word.parts.as_slice() else {
        return;
    };
    if param.naked_index() {
        return;
    }
    let text = source(lint.tree, id);
    let inner = text
        .strip_prefix("${")
        .and_then(|text| text.strip_suffix('}'))
        .or_else(|| text.strip_prefix('$'))
        .unwrap_or_default();
    let plain = !inner.is_empty()
        && !inner.starts_with(|c: char| c.is_ascii_digit())
        && !inner.contains([
            '/', '.', ':', '#', '%', '?', '*', '@', '$', '-', '!', '+', '=', '^', ',', '`', '{',
        ]);
    if plain {
        lint.at(
            2004,
            Severity::Style,
            id,
            "A variable in arithmetic does not need `$` or `${}`.",
        );
    }
}

fn octal(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let [WordPart::Lit(lit)] = word.parts.as_slice() else {
        return;
    };
    let digits = crate::lexer::is_number(&lit.value);
    if digits && lit.value.starts_with('0') && lit.value.contains(['8', '9']) {
        lint.at(
            2080,
            Severity::Error,
            id,
            "A leading zero makes this number octal, which has no digits 8 and 9.",
        );
    }
}

fn last_quoted(tree: &Tree<'_>, id: Id) -> bool {
    let list = tree
        .parent(id)
        .filter(|parent| matches!(tree.node(*parent), Node::Command(Command::Let(_))));
    source(tree, id).starts_with(['"', '\''])
        && list.is_some_and(|list| tree.after(list) == tree.after(id))
}

fn loose_decimal(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let masked = word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains(MASK)));
    if masked {
        let start = lint.tree.span(id).0;
        for (from, to) in decimals(source(lint.tree, id)).unwrap_or_default() {
            whole_only(lint, (start + from, start + to));
        }
    } else if !last_quoted(lint.tree, id) {
        decimal(lint, id);
    }
}

fn decimal(lint: &mut Lint<'_, '_>, id: Id) {
    let text = source(lint.tree, id);
    let number = text.trim_start_matches(['"', '\'', '\\']);
    if lint.shell != Shell::Ksh
        && number.starts_with(|c: char| c.is_ascii_digit())
        && text.contains('.')
        && (text.starts_with('\'') || !text.contains(['$', '`']))
    {
        whole_only(lint, lint.tree.span(id));
    }
}

fn whole_only(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2079,
        Severity::Error,
        span,
        "The shell only knows integers. Use a program such as `bc` or `awk` for decimals.",
    );
}

fn operator(tree: &Tree<'_>, left: Id, len: usize) -> (usize, usize) {
    let start = operator_start(tree.src, tree.span(left).1);
    (start, start + len)
}

fn rounding(lint: &mut Lint<'_, '_>, left: Id, right: Id, expr: &ArithmExpr) {
    let tree = lint.tree;
    let ArithmExpr::Binary(expr) = expr else {
        return;
    };
    let mut children = tree.children(left);
    let (Some(x), Some(y)) = (children.next(), children.next()) else {
        return;
    };
    if lint.shell != Shell::Ksh && expr.op == Token::Slash && source(tree, y) != source(tree, right)
    {
        lint.span(
            2017,
            Severity::Info,
            operator(tree, x, 1),
            "The division drops the fraction before the multiplication. Multiply first for a better result.",
        );
    }
}

fn logical(
    lint: &mut Lint<'_, '_>,
    op: Token,
    (left, x): (Id, &ArithmExpr),
    (right, y): (Id, &ArithmExpr),
) {
    let tree = lint.tree;
    let (ArithmExpr::Binary(first), ArithmExpr::Binary(second)) = (x, y) else {
        return;
    };
    let (Some(a), Some(b)) = (tree.children(left).next(), tree.children(right).next()) else {
        return;
    };
    if first.op != second.op || source(tree, a) != source(tree, b) {
        return;
    }
    let number = |expr: &ArithmExpr| match expr {
        ArithmExpr::Word(word) => constant(word).is_some_and(|text| crate::lexer::is_number(&text)),
        _ => false,
    };
    let span = operator(tree, left, 2);
    if op == Token::OrOr && first.op == Token::Nequal {
        lint.span(
            2056,
            Severity::Warning,
            span,
            "A value always differs from one of two numbers, so this is always true. Use `&&` instead.",
        );
    } else if op == Token::AndAnd
        && first.op == Token::Equal
        && number(&first.y)
        && number(&second.y)
    {
        lint.span(
            2334,
            Severity::Warning,
            span,
            "A value cannot equal two numbers, so this is never true. Use `||` instead.",
        );
    }
}

fn fractions(lint: &mut Lint<'_, '_>, word: &Word) {
    let (start, _) = span(word);
    for (from, to) in last_text(lint.tree.src, word)
        .and_then(decimals)
        .unwrap_or_default()
    {
        whole_only(lint, (start + 1 + from, start + 1 + to));
    }
}

fn span(word: &Word) -> (usize, usize) {
    (word.pos().offset() as usize, word.end().offset() as usize)
}

fn last_text<'a>(src: &'a str, word: &Word) -> Option<&'a str> {
    let (start, stop) = span(word);
    let after = src.get(stop..)?.lines().next().unwrap_or_default();
    let commented = after.trim_start_matches([' ', '\t']).starts_with('#');
    let stop = if commented { stop + after.len() } else { stop };
    let text = src.get(start..stop)?;
    ['"', '\'']
        .iter()
        .find_map(|quote| text.strip_prefix(*quote)?.strip_suffix(*quote))
}

pub(in super::super) fn let_stop(src: &str, word: &Word) -> Option<usize> {
    let quoted = matches!(
        word.parts.as_slice(),
        [WordPart::Double(_) | WordPart::Single(_)]
    );
    let read = last_text(src, word)
        .filter(|text| text.trim().is_empty() || is_sum(text))
        .map(|text| span(word).0 + text.len() + 1);
    read.or_else(|| quoted.then(|| span(word).1))
}

fn decimals(text: &str) -> Option<Vec<(usize, usize)>> {
    let mut found = Vec::new();
    let mut at = 0;
    let mut before = ' ';
    let mut operand = false;
    while let Some(rest) = text.get(at..)
        && let Some(c) = rest.chars().next()
    {
        let len = token(rest)?;
        let number = rest.get(..len)?;
        if len > 0 && operand && before.is_whitespace() {
            return None;
        }
        let named = c.is_ascii_alphabetic() || c == '_';
        if named && !matches!(before, '$' | '{' | '}') && number.contains(['"', '\'', '.'])
            || number.matches('`').count() % 2 == 1
        {
            return None;
        }
        if c.is_ascii_digit()
            && !matches!(before, '$' | '}')
            && number.contains('.')
            && !number.contains(['$', '`'])
        {
            found.push((at, at + len));
        }
        if len == 0 {
            let broken = c == '$' && rest.chars().nth(1).is_none_or(char::is_whitespace);
            if broken || matches!(c, '#' if before != '{') || matches!(c, ';' | '\\') {
                return None;
            }
            operand &= c.is_whitespace();
        } else {
            operand = true;
        }
        at += len.max(c.len_utf8());
        before = c;
    }
    Some(found)
}

fn token(text: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match quote {
            Some(open) if open == c => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') => {}
            None => return Some(at),
        }
    }
    quote.is_none().then_some(text.len())
}
