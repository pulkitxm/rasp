use std::ops::Range;

use hashbrown::HashMap;
use sqruff_lib_core::dialects::init::DialectKind;

use super::super::lexer::{Kind, Token};
use super::{Cover, Covers, span, tokens};

const QUERY: &str = "select 1";
const BEFORE_A_QUERY: &[&str] = &["as", "from", "join", "union", "all", "exists"];
const TAGS: &[&str] = &["{%", "{#"];
const HOLES: &[&str] = &["{{", "${", "$(", "%s", "%d", "%("];

const JOINS: &[&str] = &["join", "select"];

fn is_among(token: &Token<'_>, names: &[&str]) -> bool {
    names
        .iter()
        .any(|name| token.text.eq_ignore_ascii_case(name))
}

fn is_tag(token: &Token<'_>) -> bool {
    token.kind == Kind::Quoted && TAGS.iter().any(|start| token.text.starts_with(start))
}

fn is_hole(token: &Token<'_>) -> bool {
    match token.kind {
        Kind::Quoted => HOLES.iter().any(|start| token.text.starts_with(start)),
        Kind::Word => {
            let name = token.text.strip_prefix('$');
            name.and_then(|name| name.strip_suffix('$'))
                .is_some_and(|name| !name.is_empty() && !name.contains('$'))
        }
        _ => false,
    }
}

const fn is_of_psql(dialect: DialectKind) -> bool {
    use DialectKind as Kind;
    matches!(
        dialect,
        Kind::Postgres | Kind::Greenplum | Kind::Redshift | Kind::Materialize
    )
}

fn is_variable(token: &Token<'_>, dialect: DialectKind) -> bool {
    let name = token.text.strip_prefix(':').unwrap_or_default();
    is_of_psql(dialect)
        && token.kind == Kind::Quoted
        && name.starts_with(|first: char| first.is_alphabetic() || "_'\"".contains(first))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Name,
    Text,
    Query,
}

fn role_of_a_variable(statement: &[Token<'_>], at: usize) -> Role {
    let creates = |kinds: &[&str]| {
        let mut words = statement.iter().take(4);
        words.next().is_some_and(|word| is_among(word, &["create"]))
            && words.any(|word| is_among(word, kinds))
    };
    let next = statement.get(at + 1);
    let ends = || next.is_none_or(|token| token.text == ";" || is_among(token, &["with"]));
    let Some((token, before)) = statement.get(at).zip(statement.get(at.wrapping_sub(1))) else {
        return Role::Name;
    };
    let is_library = is_among(before, &["as"]) && creates(&["function", "procedure"]);
    if token.text.starts_with(":'") || is_library || is_among(before, &["location"]) {
        Role::Text
    } else if is_among(before, &["as"]) && creates(&["table", "view"]) && ends() {
        Role::Query
    } else {
        Role::Name
    }
}

const fn touch(left: &Token<'_>, right: &Token<'_>) -> bool {
    left.start + left.text.len() == right.start
}

fn tags_that_split<'a>(token: &Token<'a>) -> impl Iterator<Item = Range<usize>> + use<'a> {
    let (text, start) = (token.text, token.start);
    let quote = text.chars().next().filter(|quote| "'\"`".contains(*quote));
    let mut at = 0;
    std::iter::from_fn(move || {
        let quote = quote?;
        loop {
            let open = at + text.get(at..)?.find('{')?;
            let rest = text.get(open..)?;
            let close = match rest.as_bytes().get(1) {
                Some(b'{') => "}}",
                Some(b'%') => "%}",
                Some(b'#') => "#}",
                _ => {
                    at = open + 1;
                    continue;
                }
            };
            at = open + rest.find(close)? + close.len();
            let tag = text.get(open..at)?;
            let escaped = |sign: char| [sign, quote].iter().collect::<String>();
            let tag = tag.replace(&escaped(quote), "").replace(&escaped('\\'), "");
            if tag.contains(quote) {
                return Some(start + open..start + at);
            }
        }
    })
}

pub(in super::super) fn has_a_tag_that_splits(text: &str, dialect: DialectKind) -> bool {
    ["{{", "{%", "{#"].iter().any(|open| text.contains(open))
        && tokens(text, dialect)
            .iter()
            .filter(|token| token.kind == Kind::Quoted)
            .any(|token| tags_that_split(token).next().is_some())
}

fn braced(tokens: &[Token<'_>], at: usize) -> Option<Range<usize>> {
    let [open, name, close] = tokens.get(at..at + 3)? else {
        return None;
    };
    let is_marked = open.kind != Kind::Quoted && open.text.ends_with('@') && close.text == "@";
    let is_name = (is_marked || open.text == "{" && close.text == "}")
        && name.kind == Kind::Word
        && touch(open, name)
        && touch(name, close);
    is_name.then(|| span(open).end - 1..close.start + 1)
}

fn tag_word<'a>(token: &Token<'a>) -> &'a str {
    let inside = token.text.trim_start_matches(['{', '%', '-', '+']);
    inside.split_whitespace().next().unwrap_or_default()
}

fn other_branches(tokens: &[Token<'_>]) -> HashMap<usize, usize> {
    let mut ends = HashMap::new();
    let mut open: Vec<Vec<usize>> = vec![Vec::new()];
    for (at, tag) in tokens.iter().enumerate().filter(|(_, tag)| is_tag(tag)) {
        match tag_word(tag) {
            "if" | "for" | "unless" | "case" => open.push(Vec::new()),
            "else" | "elif" | "elsif" => open.last_mut().into_iter().for_each(|all| all.push(at)),
            "endif" | "endfor" | "endunless" | "endcase" => {
                let branches = open.pop().unwrap_or_default();
                ends.extend(branches.into_iter().map(|branch| (branch, at)));
                if open.is_empty() {
                    open.push(Vec::new());
                }
            }
            _ => {}
        }
    }
    ends
}

pub(in super::super) fn is_name_of_a_hole(name: &str) -> bool {
    name.strip_prefix('_')
        .map(|name| name.trim_end_matches('_'))
        .is_some_and(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()))
}

#[derive(Default)]
struct Names<'a> {
    known: HashMap<&'a str, usize>,
}

impl<'a> Names<'a> {
    fn of(&mut self, hole: &'a str, mark: &str) -> String {
        let next = self.known.len();
        let number = *self.known.entry(hole).or_insert(next);
        let width = if hole.contains('\n') {
            0
        } else {
            hole.chars().count()
        };
        if mark.is_empty() {
            let name = format!("_{number}");
            format!("{name:_<width$}")
        } else {
            let width = width.saturating_sub(2);
            format!("{mark}{number:0>width$}{mark}")
        }
    }
}

const fn name_mark(dialect: DialectKind) -> &'static str {
    use DialectKind as Kind;
    match dialect {
        Kind::Athena
        | Kind::Bigquery
        | Kind::Clickhouse
        | Kind::Duckdb
        | Kind::Greenplum
        | Kind::Materialize
        | Kind::Postgres
        | Kind::Redshift
        | Kind::Snowflake
        | Kind::Tsql
        | Kind::Vertica => "",
        Kind::Databricks
        | Kind::Doris
        | Kind::Flink
        | Kind::Hive
        | Kind::Impala
        | Kind::Mariadb
        | Kind::Mysql
        | Kind::Sparksql
        | Kind::Starrocks => "`",
        _ => "\"",
    }
}

fn is_glued(text: &str, hole: &Range<usize>) -> bool {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
    let before = text
        .get(..hole.start)
        .and_then(|head| head.chars().next_back());
    let after = text.get(hole.end..).and_then(|rest| rest.chars().next());
    before.is_some_and(is_part) || after.is_some_and(is_part)
}

fn end_of_a_setting(tokens: &[Token<'_>], at: usize, dialect: DialectKind) -> Option<usize> {
    let is_spark = matches!(dialect, DialectKind::Sparksql | DialectKind::Databricks);
    let rest = tokens.get(at..).filter(|_| is_spark)?;
    if !rest.first().is_some_and(|word| is_among(word, &["set"])) {
        return None;
    }
    let length = rest.iter().position(|token| token.text == ";");
    let setting = rest.get(..length.map_or(rest.len(), |at| at + 1))?;
    let is_filled_in = |token: &Token<'_>| {
        is_hole(token)
            || token.kind == Kind::Raw && HOLES.iter().any(|start| token.text.contains(start))
    };
    setting
        .iter()
        .any(is_filled_in)
        .then_some(at + setting.len())
}

pub(super) fn cover<'a>(
    text: &'a str,
    tokens: &[Token<'a>],
    dialect: DialectKind,
    covers: &mut Covers,
) {
    let branches = other_branches(tokens);
    let mut names = Names::default();
    let mut at = 0;
    let mut opens = true;
    let mut first = 0;
    while let Some(token) = tokens.get(at) {
        if let Some(end) = branches.get(&at).copied() {
            let stop = tokens.get(end).map_or(text.len(), |tag| tag.start);
            covers.add(Cover::hiding(token.start..stop, text));
            covers.unread.push(token.start..stop);
            covers.holes.push(token.start..stop);
            at = end;
            continue;
        }
        if opens && let Some(end) = end_of_a_setting(tokens, at, dialect) {
            let last = tokens
                .get(end - 1)
                .map_or(token.start, |token| span(token).end);
            covers.add(Cover::hiding(token.start..last, text));
            covers.unread.push(token.start..last);
            covers.holes.push(token.start..last);
            at = end;
            continue;
        }
        if is_tag(token) {
            covers.add(Cover::hiding(span(token), text));
            covers.holes.push(span(token));
            at += 1;
            continue;
        }
        let (hole, width) = match braced(tokens, at) {
            Some(hole) => (hole, 3),
            None if is_hole(token) || is_variable(token, dialect) => (span(token), 1),
            None => {
                if token.kind == Kind::Quoted {
                    for tag in tags_that_split(token) {
                        let name = names.of(text.get(tag.clone()).unwrap_or_default(), "");
                        covers.holes.push(tag.clone());
                        covers.add(Cover::new(tag, name));
                    }
                }
                opens = token.text == ";" || token.kind == Kind::Raw;
                at += 1;
                if opens {
                    first = at;
                }
                continue;
            }
        };
        let role = if is_variable(token, dialect) {
            role_of_a_variable(tokens.get(first..).unwrap_or_default(), at - first)
        } else {
            Role::Name
        };
        let before = |back: usize| at.checked_sub(back).and_then(|at| tokens.get(at));
        let opened_by = before(2).filter(|word| {
            before(1).is_some_and(|open| open.text == "(")
                && tokens
                    .get(at + width)
                    .is_some_and(|close| close.text == ")")
                && (is_among(word, BEFORE_A_QUERY)
                    || is_among(word, &["using"])
                        && tokens
                            .get(..at)
                            .into_iter()
                            .flatten()
                            .rev()
                            .take_while(|token| token.text != ";" && !is_among(token, JOINS))
                            .any(|token| is_among(token, &["merge"])))
        });
        let line_end = text.get(hole.end..).unwrap_or_default();
        let line_end = line_end.trim_start_matches([' ', '\t', '\r']);
        let is_alone = opens
            && (line_end.is_empty() || line_end.starts_with('\n') || is_variable(token, dialect));
        covers.holes.push(hole.clone());
        covers.add(if let Some(word) = opened_by {
            let is_lower = word.text.chars().any(char::is_lowercase);
            let query = if is_lower {
                QUERY.to_owned()
            } else {
                QUERY.to_ascii_uppercase()
            };
            Cover::new(hole, query)
        } else if is_alone {
            Cover::hiding(hole, text)
        } else if role == Role::Query {
            Cover::new(hole, QUERY.to_owned())
        } else {
            let mark = if role == Role::Text {
                "'"
            } else if is_glued(text, &hole) {
                ""
            } else {
                name_mark(dialect)
            };
            let name = names.of(text.get(hole.clone()).unwrap_or_default(), mark);
            Cover::new(hole, name)
        });
        at += width;
        opens = is_alone;
        if opens {
            first = at;
        }
    }
}

pub(super) fn is_operator(letter: char) -> bool {
    "(),;=<>+-*/|%!".contains(letter)
}

fn places(text: &str, dialect: DialectKind) -> Vec<(&str, bool, bool)> {
    let is_apart = |letter: char| letter.is_whitespace() || is_operator(letter);
    let tokens = tokens(text, dialect);
    (0..tokens.len())
        .filter_map(|at| {
            let token = tokens.get(at)?;
            let is_template = is_tag(token) || is_hole(token) || is_variable(token, dialect);
            let hole = braced(&tokens, at).or_else(|| is_template.then(|| span(token)))?;
            let before = text.get(..hole.start)?.chars().next_back();
            let after = text.get(hole.end..)?.chars().next();
            Some((
                text.get(hole)?,
                before.is_none_or(is_apart),
                after.is_none_or(is_apart),
            ))
        })
        .collect()
}

pub(in super::super) fn moved_hole(
    before: &str,
    after: &str,
    dialect: DialectKind,
) -> Option<String> {
    let mut left = places(after, dialect).into_iter();
    let mut holes = places(before, dialect).into_iter();
    let moved = holes.find(|hole| left.next().as_ref() != Some(hole));
    moved
        .or_else(|| left.next())
        .map(|(hole, ..)| hole.to_owned())
}
