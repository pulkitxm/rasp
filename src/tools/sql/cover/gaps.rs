use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;

use super::super::lexer::{Kind, Token};
use super::{Cover, Covers};

struct Gap {
    dialects: &'static [DialectKind],
    pattern: &'static str,
}

const fn gap(dialects: &'static [DialectKind], pattern: &'static str) -> Gap {
    Gap { dialects, pattern }
}

const ANY: &[DialectKind] = &[];
const TSQL: &[DialectKind] = &[DialectKind::Tsql];
const SQLITE: &[DialectKind] = &[DialectKind::Sqlite];
const DUCKDB: &[DialectKind] = &[DialectKind::Duckdb];
const SPARK: &[DialectKind] = &[DialectKind::Sparksql, DialectKind::Databricks];
const REDSHIFT: &[DialectKind] = &[DialectKind::Redshift];

const GAPS: &[Gap] = &[
    gap(ANY, "drop table|view|index|sequence|schema NAME [ if exists ]"),
    gap(ANY, "[ generated always|by default? as identity GROUP? ]"),
    gap(ANY, "[ on update current_timestamp GROUP? ]"),
    gap(ANY, "create schema [ authorization ] NAME"),
    gap(TSQL, "create unique? [ nonclustered|clustered ] index"),
    gap(TSQL, "create unique? clustered|nonclustered? index NAME on NAME GROUP include? GROUP? [ where CONDITION ]!"),
    gap(TSQL, "create unique? clustered|nonclustered? index NAME on NAME GROUP include? GROUP? [ with GROUP ]"),
    gap(TSQL, "create unique? clustered|nonclustered? index NAME on NAME GROUP include? GROUP? where CONDITION [ with GROUP ]"),
    gap(TSQL, "drop index if? exists? NAME [ on NAME ]"),
    gap(TSQL, "[=modify alter ] column"),
    gap(TSQL, "[=_0~int~constraint constraint ] NAME check GROUP"),
    gap(TSQL, "[ declare NAME cursor OPTION? OPTION? OPTION? OPTION? for ]"),
    gap(TSQL, "[=print~0 open|close|deallocate global? NAME ]"),
    gap(TSQL, "[=print~0 fetch next|prior|first|last? from? NAME into VARIABLES ]"),
    gap(SQLITE, "default [ ( ] NAME GROUP [ ) ] not|null"),
    gap(SQLITE, "primary key [ autoincrement ] not null"),
    gap(SQLITE, "create virtual table if? not? exists? NAME using NAME [ GROUP ]!"),
    gap(SQLITE, "text [ key ] not|null"),
    gap(DUCKDB, "[ using key GROUP ]! as ("),
    gap(DUCKDB, "[ export|import|attach|pragma REST ;? ]!"),
    gap(DUCKDB, "[ set variable NAME = REST ;? ]!"),
    gap(DUCKDB, "copy NAME GROUP? from|to TEXT [ GROUP ]"),
    gap(SPARK, "[ set REST ;? ]"),
    gap(SPARK, "[ declare|refresh REST ;? ]!"),
    gap(REDSHIFT, "[=decimal dec ] GROUP"),
];

const CURSOR_OPTIONS: &str = "local|global|forward_only|scroll|static|keyset|dynamic|fast_forward|read_only|scroll_locks|optimistic|type_warning";
const AFTER_A_CONDITION: &str = "with|on|end|go|create|alter|drop|insert|update|delete|select|exec|execute|print|if|begin|declare|set|grant|while|return";
const COLUMN_TYPES: &str = "integer|int|bigint|smallint|tinyint|text|varchar|char|boolean|bool|blob|real|float|double|numeric|decimal|date|datetime|timestamp";

pub(super) fn cover(tokens: &[Token<'_>], dialect: DialectKind, covers: &mut Covers) {
    let gaps: Vec<_> = GAPS
        .iter()
        .filter(|gap| gap.dialects.is_empty() || gap.dialects.contains(&dialect))
        .map(|gap| gap.pattern.split(' ').collect::<Vec<_>>())
        .collect();
    for at in 0..tokens.len() {
        for gap in &gaps {
            let mut found = Match::default();
            if follow(gap, tokens, at, &mut found) {
                found.covers.into_iter().for_each(|cover| covers.add(cover));
                covers.unread.extend(found.unread);
            }
        }
    }
    match dialect {
        DialectKind::Tsql => parameters(tokens, covers),
        DialectKind::Sqlite => names(tokens, covers),
        DialectKind::Duckdb => lambdas(tokens, covers),
        _ => {}
    }
}

#[derive(Default, Clone)]
struct Match {
    covers: Vec<Cover>,
    unread: Vec<Range<usize>>,
    open: Option<(usize, &'static str)>,
    end: usize,
}

fn is(token: &Token<'_>, word: &str) -> bool {
    matches!(token.kind, Kind::Word | Kind::Symbol) && token.text.eq_ignore_ascii_case(word)
}

fn is_one_of(token: &Token<'_>, words: &str) -> bool {
    words.split('|').any(|word| is(token, word))
}

fn same_case(shown: &str, instead_of: &str) -> String {
    let shown = &shown.replace('~', " ");
    if instead_of.chars().all(|letter| !letter.is_lowercase()) {
        shown.to_ascii_uppercase()
    } else if instead_of.starts_with(char::is_uppercase) {
        let mut words = shown.split(' ').map(|word| {
            let mut letters = word.chars();
            let first = letters.next().map(|first| first.to_ascii_uppercase());
            first.into_iter().chain(letters).collect::<String>()
        });
        let first = words.next().unwrap_or_default();
        words.fold(first, |line, word| line + " " + &word)
    } else {
        shown.to_owned()
    }
}

fn follow(pattern: &[&'static str], tokens: &[Token<'_>], at: usize, found: &mut Match) -> bool {
    let Some((part, rest)) = pattern.split_first() else {
        return true;
    };
    match *part {
        "[" => {
            found.open = tokens.get(at).map(|token| (token.start, ""));
            return follow(rest, tokens, at, found);
        }
        "]" | "]!" => {
            let Some((start, shown)) = found.open.take() else {
                return false;
            };
            let source = start..found.end;
            let first = tokens.iter().find(|token| token.start == start);
            if start < found.end {
                found.covers.push(if shown.is_empty() {
                    Cover::hiding(source.clone())
                } else {
                    Cover::new(source.clone(), same_case(shown, first.map_or("", |token| token.text)))
                });
                if *part == "]!" {
                    found.unread.push(source);
                }
            }
            return follow(rest, tokens, at, found);
        }
        "$" => return tokens.get(at).is_none_or(|token| token.text == ";" || token.kind == Kind::Raw),
        _ => {}
    }
    if let Some(shown) = part.strip_prefix("[=") {
        found.open = tokens.get(at).map(|token| (token.start, shown));
        return follow(rest, tokens, at, found);
    }
    let (part, optional) = part
        .strip_suffix('?')
        .map_or((*part, false), |part| (part, true));
    if let Some(next) = step(part, tokens, at) {
        let mut taken = found.clone();
        if let Some(last) = next.checked_sub(1).and_then(|at| tokens.get(at)) {
            taken.end = last.start + last.text.len();
        }
        if follow(rest, tokens, next, &mut taken) {
            *found = taken;
            return true;
        }
    }
    optional && follow(rest, tokens, at, found)
}

fn step(part: &str, tokens: &[Token<'_>], at: usize) -> Option<usize> {
    let token = tokens.get(at)?;
    match part {
        "NAME" => name_end(tokens, at),
        "GROUP" => group_end(tokens, at),
        "NUMBER" => token
            .text
            .starts_with(|letter: char| letter.is_ascii_digit())
            .then_some(at + 1),
        "OPTION" => is_one_of(token, CURSOR_OPTIONS).then_some(at + 1),
        "TEXT" => (token.kind == Kind::Quoted).then_some(at + 1),
        "VARIABLES" => {
            let mut end = at;
            while tokens.get(end)?.text.starts_with('@') {
                end += 1;
                if tokens.get(end).is_none_or(|token| token.text != ",") {
                    return Some(end);
                }
                end += 1;
            }
            None
        }
        "CONDITION" => {
            let mut end = at;
            while let Some(token) = tokens.get(end)
                && token.text != ";"
                && token.kind != Kind::Raw
                && !is_one_of(token, AFTER_A_CONDITION)
            {
                end = group_end(tokens, end).unwrap_or(end + 1);
            }
            (end > at).then_some(end)
        }
        "REST" => {
            let mut end = at;
            while let Some(token) = tokens.get(end)
                && token.text != ";"
                && token.kind != Kind::Raw
            {
                end = group_end(tokens, end).unwrap_or(end + 1);
            }
            (end > at).then_some(end)
        }
        words => is_one_of(token, words).then_some(at + 1),
    }
}

fn name_end(tokens: &[Token<'_>], mut at: usize) -> Option<usize> {
    loop {
        let token = tokens.get(at)?;
        if !matches!(token.kind, Kind::Word | Kind::Quoted) {
            return None;
        }
        at += 1;
        if tokens.get(at).is_none_or(|token| token.text != ".") {
            return Some(at);
        }
        at += 1;
    }
}

fn group_end(tokens: &[Token<'_>], at: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, token) in tokens.iter().enumerate().skip(at) {
        match token.text {
            "(" => depth += 1,
            ")" => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if depth == 0 {
            return (token.text == ")").then_some(at + 1);
        }
    }
    None
}

fn parameters(tokens: &[Token<'_>], covers: &mut Covers) {
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        at += 1;
        if !is_one_of(token, "procedure|proc|function") {
            continue;
        }
        let Some(mut next) = name_end(tokens, at) else {
            continue;
        };
        if tokens.get(next).is_some_and(|token| token.text == "(") {
            next += 1;
        }
        while let (Some(name), Some(word)) = (tokens.get(next), tokens.get(next + 1)) {
            if !name.text.starts_with('@') {
                break;
            }
            if is(word, "as") {
                covers.add(Cover::hiding(super::span(word)));
            }
            next += 2;
            while let Some(token) = tokens.get(next) {
                if token.text == "," {
                    next += 1;
                    break;
                }
                if is(token, "as") || token.text == ")" {
                    break;
                }
                next = group_end(tokens, next).unwrap_or(next + 1);
            }
        }
        at = next;
    }
}

fn names(tokens: &[Token<'_>], covers: &mut Covers) {
    for (at, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Quoted {
            continue;
        }
        let inner = |open, close| {
            let name = token.text.strip_prefix(open)?.strip_suffix(close)?;
            (!name.is_empty() && !name.contains(['"', '\'', ']', '\n'])).then_some(name)
        };
        let starts_a_column = || {
            let before = at.checked_sub(1).and_then(|at| tokens.get(at));
            before.is_some_and(|before| matches!(before.text, "(" | ","))
                && tokens
                    .get(at + 1)
                    .is_some_and(|next| is_one_of(next, COLUMN_TYPES))
        };
        let name = inner('[', ']').or_else(|| inner('\'', '\'').filter(|_| starts_a_column()));
        if let Some(name) = name {
            covers.add(Cover::new(super::span(token), format!("\"{name}\"")));
        }
    }
}

fn lambdas(tokens: &[Token<'_>], covers: &mut Covers) {
    for (at, token) in tokens.iter().enumerate() {
        let is_argument = at
            .checked_sub(1)
            .and_then(|at| tokens.get(at))
            .is_some_and(|before| matches!(before.text, "(" | ","));
        if !(is_argument && is(token, "lambda")) {
            continue;
        }
        let mut end = at + 1;
        while tokens.get(end).is_some_and(|name| name.kind == Kind::Word)
            && tokens.get(end + 1).is_some_and(|comma| comma.text == ",")
        {
            end += 2;
        }
        if tokens.get(end).is_some_and(|name| name.kind == Kind::Word)
            && let Some(colon) = tokens.get(end + 1).filter(|colon| colon.text == ":")
        {
            covers.add(Cover::new(super::span(token), "("));
            covers.add(Cover::new(super::span(colon), ") ->"));
        }
    }
}
