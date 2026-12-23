use super::super::super::tree::{Id, Tree};
use super::super::super::words::{assign_name, unescape};
use crate::ast::{Assign, Word, WordPart};
use crate::walk::Node;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
    Char(char),
    Escaped(char),
    Part(usize),
    Brace,
}

pub(super) fn flat(word: &Word) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut separators = 0;
    let mut dots = 0;
    for (at, part) in word.parts.iter().enumerate() {
        let WordPart::Lit(lit) = part else {
            units.push(Unit::Part(at));
            dots = 0;
            continue;
        };
        let mut chars = lit.value.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                units.extend(chars.next().map(Unit::Escaped));
                dots = 0;
                continue;
            }
            dots = if c == '.' { dots + 1 } else { 0 };
            match c {
                '{' => open.push((units.len(), separators)),
                ',' => separators += 1,
                '.' if dots == 2 => separators += 1,
                '}' => {
                    if let Some((from, before)) = open.pop()
                        && separators > before
                    {
                        units.truncate(from);
                        units.push(Unit::Brace);
                        continue;
                    }
                }
                _ => {}
            }
            units.push(Unit::Char(c));
        }
    }
    units
}

pub(in crate::lint::checks) fn may_match_files(word: &Word) -> bool {
    let mut open = false;
    flat(word).into_iter().any(|unit| match unit {
        Unit::Char('*' | '?') => true,
        Unit::Char('[') => {
            open = true;
            false
        }
        Unit::Char(']') => open,
        Unit::Part(at) => matches!(word.parts.get(at), Some(WordPart::Glob(_))),
        _ => false,
    })
}

enum Class {
    Closed(usize),
    Broken(usize),
}

fn class(units: &[Unit], start: usize) -> Class {
    let mut units = units.iter().enumerate().skip(start).peekable();
    _ = units.next_if(|(_, unit)| matches!(unit, Unit::Char('!' | '^')));
    let mut first = true;
    while let Some((at, unit)) = units.next() {
        let next = units.peek().map(|(_, unit)| **unit);
        match unit {
            Unit::Char('[') if next == Some(Unit::Char(':')) => {
                _ = units.next();
                while units
                    .next_if(|(_, unit)| matches!(unit, Unit::Char(c) if in_class_name(*c)))
                    .is_some()
                {}
                let ends = units
                    .next()
                    .is_some_and(|(_, unit)| *unit == Unit::Char(':'))
                    && units
                        .next()
                        .is_some_and(|(_, unit)| *unit == Unit::Char(']'));
                if !ends {
                    return Class::Broken(at);
                }
            }
            Unit::Char(']') if !first => return Class::Closed(at),
            Unit::Part(_) | Unit::Brace | Unit::Char('{' | '}' | '$' | '“' | '”' | '‘' | '’') =>
            {
                return Class::Broken(at);
            }
            _ => {}
        }
        first = false;
    }
    Class::Broken(usize::MAX)
}

pub(super) const fn in_class_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

pub(super) fn expands_to_files(word: &Word) -> bool {
    let units = flat(word);
    units.iter().any(|unit| match unit {
        Unit::Char('*' | '?') | Unit::Brace => true,
        Unit::Part(at) => matches!(word.parts.get(*at), Some(WordPart::Glob(_))),
        _ => false,
    }) || closed(&units, |_| true)
}

pub(super) fn ends_in_class(units: &[Unit]) -> bool {
    closed(units, |stop| stop + 1 == units.len())
}

fn closed(units: &[Unit], fits: impl Fn(usize) -> bool) -> bool {
    let mut at = 0;
    let mut barrier = 0;
    while let Some(unit) = units.get(at) {
        let named = units.get(at + 1) == Some(&Unit::Char(':'));
        let starts = *unit == Unit::Char('[') && (named || at >= barrier);
        at = match starts.then(|| class(units, at + 1)) {
            Some(Class::Closed(stop)) if fits(stop) => return true,
            Some(Class::Closed(stop)) => stop,
            Some(Class::Broken(stop)) => {
                barrier = barrier.max(stop);
                at + 1
            }
            None => at + 1,
        };
    }
    false
}

pub(in super::super) fn glob_spans(text: &str) -> Vec<(usize, usize)> {
    let mut units = Vec::new();
    let mut places = Vec::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        places.push(at);
        units.push(if c == '\\' {
            Unit::Escaped(chars.next().map_or(c, |(_, c)| c))
        } else {
            Unit::Char(c)
        });
    }
    places.push(text.len());
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(unit) = units.get(at) {
        let stop = match unit {
            Unit::Char('*' | '?') => Some(at),
            Unit::Char('[') => match class(&units, at + 1) {
                Class::Closed(stop) => Some(stop),
                Class::Broken(_) => None,
            },
            _ => None,
        };
        if let Some(stop) = stop
            && let (Some(from), Some(to)) = (places.get(at), places.get(stop + 1))
        {
            found.push((*from, *to));
            at = stop;
        }
        at += 1;
    }
    found
}

pub(super) fn searched_text(word: &Word) -> String {
    let mut text = String::new();
    for unit in flat(word) {
        match unit {
            Unit::Char(c) | Unit::Escaped(c) => text.push(c),
            Unit::Brace => {}
            Unit::Part(at) => match word.parts.get(at) {
                Some(WordPart::Single(single)) => text.push_str(&single.value),
                Some(WordPart::Double(double)) if !double.dollar => {
                    for part in &double.parts {
                        match part {
                            WordPart::Lit(lit) => text.push_str(&unescape(&lit.value, true)),
                            _ => text.push('\0'),
                        }
                    }
                }
                Some(WordPart::Proc(_) | WordPart::Glob(_)) => {}
                _ => text.push('\0'),
            },
        }
    }
    text
}

pub(super) fn assigned_text(tree: &Tree<'_>, assign: &Assign, id: Id) -> bool {
    let value = tree.words(id).last().map(|(value, _)| value);
    assign_name(assign).is_some()
        && value.is_none_or(|value| {
            let text = tree.text(tree.span(value));
            !text.starts_with('#') && !text.starts_with("==")
        })
}

pub(super) fn named_argument(tree: &Tree<'_>, id: Id) -> bool {
    matches!(tree.node(id), Node::Assign(assign) if assign.name.is_some() && assign_name(assign).is_none())
}

pub(super) struct Piece {
    pub(super) span: (usize, usize),
    pub(super) text: String,
}

pub(super) fn continued(tree: &Tree<'_>, mut stop: usize) -> usize {
    while tree.text((stop, stop + 2)) == "\\\n" {
        stop += 2;
    }
    stop
}

pub(super) fn piece(tree: &Tree<'_>, start: usize, lit: Id) -> Piece {
    let stop = tree.span(lit).1;
    let mut text = String::new();
    let mut chars = tree.text((start, stop)).char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '[' | '{' | '}' | '*' | '?' | '@' | '+' | '!' | '$' => {
                return Piece {
                    span: (start, start + at),
                    text,
                };
            }
            '\\' => text.extend(chars.next().map(|(_, c)| c).filter(|c| *c != '\n')),
            _ => text.push(c),
        }
    }
    Piece {
        span: (start, continued(tree, stop)),
        text,
    }
}
