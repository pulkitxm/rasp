use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::super::tree::Id;
use super::super::vars::Vars;
use super::super::words::{literal, param_name, part_literal};
use super::commands::{Cmd, only_param};
use super::feed::blank_end;
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const MAX_STEPS: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Piece {
    Char(char),
    One,
    Any,
}

struct Pattern {
    id: Id,
    pieces: Vec<Piece>,
    known: bool,
}

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id) {
    if let Node::Command(Command::Case(_)) = lint.tree.node(id) {
        covered(lint, id);
    }
}

fn covered(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let mut patterns = Vec::new();
    for item in tree.children(id) {
        if let Node::CaseItem(case) = tree.node(item)
            && !matches!(case.op, Token::SemiAnd | Token::DblSemiAnd)
        {
            patterns.extend(tree.words(item).map(|(id, word)| pattern(id, word)));
        }
    }
    let mut later: HashMap<&[Piece], usize> = HashMap::new();
    let mut steps = 0;
    let mut pairs = Vec::new();
    for (at, first) in patterns.iter().enumerate().rev() {
        let plain = first
            .pieces
            .iter()
            .all(|piece| matches!(piece, Piece::Char(_)));
        let second = if !first.known || steps > MAX_STEPS {
            None
        } else if plain {
            later.get(first.pieces.as_slice()).copied()
        } else {
            (at + 1..patterns.len()).find(|at| {
                patterns.get(*at).is_some_and(|other| {
                    steps += 1 + other.pieces.len();
                    covers(&first.pieces, &other.pieces)
                })
            })
        };
        if let Some(other) = second.and_then(|at| patterns.get(at)) {
            pairs.push((first.id, other.id));
        }
        if plain && first.known {
            _ = later.insert(&first.pieces, at);
        }
    }
    let above: BTreeSet<Id> = pairs.iter().map(|(first, _)| *first).collect();
    let below: BTreeSet<Id> = pairs.iter().map(|(_, second)| *second).collect();
    for id in above {
        lint.at(
            2221,
            Severity::Warning,
            id,
            "Everything that a pattern further down matches ends here already.",
        );
    }
    for id in below {
        lint.at(
            2222,
            Severity::Warning,
            id,
            "This pattern never matches, an earlier one takes its values.",
        );
    }
}

fn pattern(id: Id, word: &Word) -> Pattern {
    let mut pieces = Vec::new();
    let mut known = !(word.parts.len() == 1 && tilde(word));
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => known &= pieces_of(&lit.value, &mut pieces),
            WordPart::Single(single) if single.dollar => {
                known = false;
                pieces.push(Piece::Any);
            }
            WordPart::Double(double) if double.dollar => {
                known = false;
                pieces.push(Piece::Any);
            }
            WordPart::Double(double) => {
                for part in &double.parts {
                    if let Some(text) = part_literal(part, true) {
                        pieces.extend(text.chars().map(Piece::Char));
                    } else {
                        known = false;
                        pieces.push(Piece::Any);
                    }
                }
            }
            part => {
                if let Some(text) = part_literal(part, false) {
                    pieces.extend(text.chars().map(Piece::Char));
                } else {
                    known = false;
                    pieces.push(Piece::Any);
                }
            }
        }
    }
    Pattern {
        id,
        pieces: ordered(&pieces),
        known,
    }
}

fn tilde(word: &Word) -> bool {
    matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('~'))
}

fn pieces_of(text: &str, pieces: &mut Vec<Piece>) -> bool {
    let mut known = true;
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        match c {
            '\\' => match rest.next() {
                Some('\n') | None => {}
                Some(c) => pieces.push(Piece::Char(c)),
            },
            '*' => pieces.push(Piece::Any),
            '?' => pieces.push(Piece::One),
            '[' => {
                if let Some(after) = class_end(rest.as_str()) {
                    known = false;
                    pieces.push(Piece::One);
                    rest = after.chars();
                } else {
                    pieces.push(Piece::Char(c));
                }
            }
            '{' if rest.as_str().contains('}')
                && (rest.as_str().contains(',') || rest.as_str().contains("..")) =>
            {
                known = false;
                pieces.push(Piece::Any);
            }
            c => pieces.push(Piece::Char(c)),
        }
    }
    known
}

fn class_end(text: &str) -> Option<&str> {
    let body = text.strip_prefix(['!', '^']).unwrap_or(text);
    let mut rest = body.strip_prefix(']').unwrap_or(body);
    loop {
        if let Some(inner) = rest.strip_prefix("[:") {
            rest = inner.split_once(":]")?.1;
            continue;
        }
        let mut chars = rest.chars();
        match chars.next()? {
            ']' => return Some(chars.as_str()),
            '\\' => _ = chars.next(),
            _ => {}
        }
        rest = chars.as_str();
    }
}

fn ordered(pieces: &[Piece]) -> Vec<Piece> {
    let mut out = Vec::with_capacity(pieces.len());
    let mut any = false;
    for piece in pieces {
        match piece {
            Piece::Any => any = true,
            Piece::One => out.push(Piece::One),
            Piece::Char(_) => {
                if std::mem::take(&mut any) {
                    out.push(Piece::Any);
                }
                out.push(*piece);
            }
        }
    }
    if any {
        out.push(Piece::Any);
    }
    out
}

fn covers(first: &[Piece], second: &[Piece]) -> bool {
    let mut at = 0;
    let mut other = 0;
    let mut back = None;
    while let Some(piece) = second.get(other) {
        match (first.get(at), piece) {
            (Some(Piece::Any), _) => {
                back = Some((at, other));
                at += 1;
                continue;
            }
            (Some(Piece::One), Piece::Char(_) | Piece::One) => {
                at += 1;
                other += 1;
                continue;
            }
            (Some(Piece::Char(a)), Piece::Char(b)) if a == b => {
                at += 1;
                other += 1;
                continue;
            }
            _ => {}
        }
        let Some((star, from)) = back else {
            return false;
        };
        back = Some((star, from + 1));
        at = star + 1;
        other = from + 1;
    }
    first
        .get(at..)
        .unwrap_or_default()
        .iter()
        .all(|piece| *piece == Piece::Any)
}

pub(super) fn options(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let tree = lint.tree;
    let mut placed = None;
    for id in 0..tree.len() {
        if let Node::Command(Command::While(cmd)) = tree.node(id)
            && !cmd.until
            && let Some(found) = getopts(lint, id)
        {
            let placed = placed.get_or_insert_with(|| {
                let assigned = vars.assigned.iter();
                assigned
                    .map(|place| (place.name.as_ref(), place.span.0))
                    .collect::<BTreeSet<_>>()
            });
            let inside = (found.name, found.body)..(found.name, tree.span(id).1);
            if placed.range(inside).next().is_none() {
                handled(lint, found.case, &found.spec);
            }
        }
    }
}

struct Getopts<'a> {
    case: Id,
    name: &'a str,
    spec: String,
    body: usize,
}

fn getopts<'a>(lint: &Lint<'_, 'a>, id: Id) -> Option<Getopts<'a>> {
    let tree = lint.tree;
    let part = |wanted| {
        tree.children(id)
            .find(move |id| matches!(tree.node(*id), Node::List(name) if name == wanted))
    };
    let (cond, body) = (part("cond")?, part("do")?);
    let (case, name) = tree.children(body).find_map(|id| {
        let Node::Stmt(stmt) = tree.node(id) else {
            return None;
        };
        let Some(Command::Case(case)) = &stmt.cmd else {
            return None;
        };
        let command = tree
            .children(id)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))?;
        let plain = !stmt.negated && !stmt.background;
        plain.then_some((command, only_param(&case.word)))
    })?;
    let name = name.filter(|param| param.simple()).and_then(param_name)?;
    let spec = tree.within(cond).find_map(|id| {
        if !matches!(tree.node(id), Node::Command(Command::Call(_))) {
            return None;
        }
        let cmd = Cmd::new(tree, id);
        let [(_, spec), (_, target), ..] = cmd.args() else {
            return None;
        };
        (cmd.runs(&["getopts"]) && literal(target).as_deref() == Some(name))
            .then(|| literal(spec))
            .flatten()
    });
    Some(Getopts {
        case,
        name,
        spec: spec?.into_owned(),
        body: tree.span(tree.children(body).next()?).0,
    })
}

fn handled(lint: &mut Lint<'_, '_>, case: Id, spec: &str) {
    let tree = lint.tree;
    let known: BTreeSet<String> = spec
        .chars()
        .filter(|c| *c != ':')
        .map(String::from)
        .collect();
    let mut open = false;
    let mut seen = BTreeMap::new();
    for item in tree.children(case) {
        for (id, word) in tree.words(item) {
            if !matches!(tree.node(item), Node::CaseItem(_)) {
                continue;
            }
            let Some(text) = literal(word).filter(|_| !super::commands::has_glob(word)) else {
                open = true;
                continue;
            };
            _ = seen.insert(text, id);
        }
    }
    let unknown = seen.iter().filter(|(text, _)| {
        !known.contains(text.as_ref()) && !matches!(text.as_ref(), "?" | "*" | ":")
    });
    for (_, id) in unknown {
        lint.at(
            2214,
            Severity::Warning,
            *id,
            "`getopts` does not list this option.",
        );
    }
    if open {
        return;
    }
    let (start, stop) = tree.span(case);
    let span = (start, blank_end(tree, stop));
    for _ in known
        .iter()
        .filter(|text| !seen.contains_key(text.as_str()))
    {
        lint.span(
            2213,
            Severity::Warning,
            span,
            "`getopts` lists an option that this `case` does not handle.",
        );
    }
    if !seen.contains_key("?") && !seen.contains_key("*") {
        lint.span(
            2220,
            Severity::Warning,
            span,
            "This `case` does not handle an invalid option. Add a `*` pattern.",
        );
    }
}
