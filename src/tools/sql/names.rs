use hashbrown::{HashMap, HashSet};
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;

use super::lexer::{Kind, Lexer, NESTED_TYPES, Syntax, Token};
use super::withheld::folds_names;

const BEFORE_A_NAME: &[&str] = &[
    "and",
    "as",
    "between",
    "by",
    "case",
    "distinct",
    "else",
    "from",
    "having",
    "in",
    "join",
    "like",
    "not",
    "on",
    "or",
    "returning",
    "select",
    "then",
    "when",
    "where",
];

const AFTER_A_NAME: &[&str] = &[
    "and",
    "as",
    "asc",
    "between",
    "cross",
    "desc",
    "else",
    "end",
    "except",
    "from",
    "full",
    "group",
    "having",
    "ilike",
    "in",
    "inner",
    "intersect",
    "into",
    "is",
    "join",
    "left",
    "like",
    "limit",
    "not",
    "on",
    "or",
    "order",
    "qualify",
    "right",
    "set",
    "then",
    "union",
    "using",
    "values",
    "when",
    "where",
];

const NEVER_NAMES: &[&str] = &[
    "all",
    "both",
    "current_date",
    "current_datetime",
    "current_time",
    "current_timestamp",
    "default",
    "distinct",
    "false",
    "leading",
    "localtime",
    "localtimestamp",
    "null",
    "select",
    "session_user",
    "sql_big_result",
    "sql_buffer_result",
    "sql_cache",
    "sql_calc_found_rows",
    "sql_no_cache",
    "sql_small_result",
    "trailing",
    "true",
];

const SWITCHES: &[&str] = &["auto", "none", "off", "on"];

const CASTS: &[&str] = &["cast", "convert", "safe_cast", "try_cast", "try_convert"];

fn among(word: &str, names: &[&str]) -> bool {
    names.iter().any(|name| word.eq_ignore_ascii_case(name))
}

struct Names<'a> {
    counts_case: bool,
    dialect: DialectKind,
    reserved: HashSet<&'static str>,
    bare: HashSet<&'static str>,
    units: HashSet<&'static str>,
    takes_unit: HashSet<&'static str>,
    previous: Option<Token<'a>>,
    earlier: Option<Token<'a>>,
    calls: Vec<&'a str>,
    in_query: bool,
    waiting: Option<Waiting<'a>>,
    arguments: HashMap<usize, usize>,
}

#[derive(Clone, Copy)]
struct Waiting<'a> {
    word: Token<'a>,
    opens: bool,
}

impl<'a> Names<'a> {
    fn new(dialect: &Dialect) -> Self {
        let counts_case = !folds_names(dialect.name());
        let set = |name| {
            if counts_case {
                dialect.sets(name)
            } else {
                HashSet::new()
            }
        };
        let mut units = set("datetime_units");
        units.extend(set("extended_datetime_units"));
        Self {
            counts_case,
            dialect: dialect.name(),
            reserved: set("reserved_keywords"),
            bare: set("bare_functions"),
            units,
            takes_unit: set("date_part_function_name"),
            previous: None,
            earlier: None,
            calls: Vec::new(),
            in_query: false,
            waiting: None,
            arguments: HashMap::new(),
        }
    }

    fn follow(&mut self, token: Option<Token<'a>>) -> Option<Token<'a>> {
        if !self.counts_case {
            return None;
        }
        let name = self
            .waiting
            .take()
            .filter(|waiting| ends_a_name(token) && !self.is_unit(waiting, token))
            .map(|waiting| waiting.word);
        let Some(token) = token else {
            return name;
        };
        if token.kind == Kind::Word && self.may_start_a_name(&token) {
            self.waiting = Some(Waiting {
                word: token,
                opens: self.previous.is_some_and(|before| before.text == "("),
            });
        }
        match (token.kind, token.text) {
            (Kind::Symbol, "(") => {
                let counted = self.earlier.is_some_and(|before| {
                    before
                        .text
                        .starts_with(|first: char| first.is_ascii_digit())
                });
                let call = self.previous.filter(|word| {
                    word.kind == Kind::Word
                        && (!counted || self.takes_unit.contains(word.text.to_uppercase().as_str()))
                });
                self.calls.push(call.map_or("", |word| word.text));
            }
            (Kind::Symbol, ")") => _ = self.calls.pop(),
            (Kind::Symbol, ";") => {
                self.calls.clear();
                self.in_query = false;
            }
            (Kind::Word, word) => self.in_query |= among(word, &["select", "where"]),
            _ => {}
        }
        self.earlier = self.previous.replace(token);
        name
    }

    fn may_start_a_name(&self, word: &Token<'_>) -> bool {
        let Some(previous) = self.previous else {
            return false;
        };
        let in_call = self.calls.last().is_some_and(|call| !call.is_empty());
        let upper = word.text.to_uppercase();
        if !(in_call || self.in_query)
            || word.text.starts_with(|first: char| first.is_ascii_digit())
            || self.reserved.contains(upper.as_str())
            || (self.bare.contains(upper.as_str()) && upper != "NOW")
            || among(word.text, NEVER_NAMES)
        {
            return false;
        }
        let earlier = self.earlier.map_or("", |word| word.text);
        match previous.kind {
            Kind::Symbol => match previous.text {
                "<" => !among(earlier, NESTED_TYPES),
                ")" | "]" | "}" | ";" | "::" | "." => false,
                "=" => !among(word.text, SWITCHES),
                _ => true,
            },
            Kind::Word => {
                let casts = self.calls.last().is_some_and(|call| among(call, CASTS));
                let is_a_type =
                    previous.text.eq_ignore_ascii_case("as") && (casts || earlier.starts_with('@'));
                !previous.member && among(previous.text, BEFORE_A_NAME) && !is_a_type
            }
            _ => false,
        }
    }

    fn is_unit(&self, waiting: &Waiting<'_>, next: Option<Token<'_>>) -> bool {
        let Some(call) = self.calls.last() else {
            return false;
        };
        let Waiting { word, opens } = *waiting;
        let closes = next.is_some_and(|next| next.text == ")");
        let from = next.is_some_and(|next| next.text.eq_ignore_ascii_case("from"));
        let extracts = call.eq_ignore_ascii_case("extract") && from;
        let is_in_place = if self.dialect == DialectKind::Bigquery {
            closes && !opens
        } else {
            let arguments = next.and_then(|next| self.arguments.get(&next.start));
            opens && arguments.is_some_and(|count| *count >= arguments_with_a_unit(call))
        };
        extracts
            || (self.units.contains(word.text.to_uppercase().as_str())
                && self.takes_unit.contains(call.to_uppercase().as_str())
                && is_in_place)
    }
}

fn ends_a_name(next: Option<Token<'_>>) -> bool {
    next.is_none_or(|next| match next.kind {
        Kind::Symbol => !matches!(next.text, "(" | "[" | "{"),
        Kind::Word => among(next.text, AFTER_A_NAME),
        _ => false,
    })
}

fn arguments_with_a_unit(call: &str) -> usize {
    let call = call.to_uppercase();
    if call.ends_with("ADD") || call.ends_with("DIFF") {
        3
    } else {
        2
    }
}

#[derive(Default)]
struct Open {
    is_type: bool,
    commas: usize,
    first: usize,
}

impl Open {
    const fn add(&mut self, commas: usize, first: usize) {
        if self.commas == 0 {
            self.first = first;
        }
        self.commas += commas;
    }
}

fn arguments_from_first_comma(tokens: &[Token<'_>]) -> HashMap<usize, usize> {
    let mut open: Vec<Open> = Vec::new();
    let mut found = HashMap::new();
    let mut previous = "";
    for token in tokens {
        if token.kind == Kind::Symbol {
            match token.text {
                "(" | "[" | "{" => open.push(Open::default()),
                "<" if among(previous, NESTED_TYPES) => open.push(Open {
                    is_type: true,
                    ..Open::default()
                }),
                ">" if open.last().is_some_and(|last| last.is_type) => _ = open.pop(),
                ")" | "]" | "}" => {
                    while let Some(comparison) = open.pop_if(|last| last.is_type) {
                        if let Some(outer) = open.last_mut().filter(|_| comparison.commas > 0) {
                            outer.add(comparison.commas, comparison.first);
                        }
                    }
                    if let Some(call) = open.pop().filter(|call| call.commas > 0) {
                        _ = found.insert(call.first, call.commas + 1);
                    }
                }
                "," => {
                    if let Some(last) = open.last_mut() {
                        last.add(1, token.start);
                    }
                }
                _ => {}
            }
        }
        previous = token.text;
    }
    found
}

pub(super) fn of(text: &str, dialect: &Dialect, syntax: Syntax) -> HashSet<usize> {
    let tokens: Vec<_> = Lexer::new(text, syntax)
        .filter(|token| token.kind != Kind::Comment)
        .collect();
    let mut names = Names::new(dialect);
    if names.counts_case && dialect.name() != DialectKind::Bigquery {
        names.arguments = arguments_from_first_comma(&tokens);
    }
    let tokens = tokens.into_iter().map(Some).chain([None]);
    tokens
        .filter_map(|token| names.follow(token))
        .map(|name| name.start)
        .collect()
}
