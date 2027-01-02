use std::fmt;

use indexmap::IndexMap;
use rustc_hash::FxBuildHasher;

use crate::util::{inspect, inspect_name, is_unprintable};

pub type Map = IndexMap<String, Value, FxBuildHasher>;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Sym(String),
    Regexp(Regexp),
    Array(Vec<Value>),
    Map(Map),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Regexp {
    pub source: String,
    pub ignore_case: bool,
    pub extended: bool,
    pub multiline: bool,
}

impl Regexp {
    fn flags(&self) -> [(bool, char); 3] {
        [
            (self.multiline, 'm'),
            (self.ignore_case, 'i'),
            (self.extended, 'x'),
        ]
    }
}

impl fmt::Display for Regexp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let on: String = self.flags().iter().filter(|f| f.0).map(|f| f.1).collect();
        let off: String = self.flags().iter().filter(|f| !f.0).map(|f| f.1).collect();
        let dash = if off.is_empty() { "" } else { "-" };
        write!(f, "(?{on}{dash}{off}:{})", escape_slashes(&self.source))
    }
}

impl Value {
    pub fn truthy(&self) -> bool {
        !matches!(self, Self::Nil | Self::Bool(false))
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Self::Int(number) => Some(*number as f64),
            Self::Float(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&Map> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }

    pub fn as_regexp(&self) -> Option<&Regexp> {
        match self {
            Self::Regexp(regexp) => Some(regexp),
            _ => None,
        }
    }

    pub fn strings(&self) -> Vec<String> {
        self.list().iter().map(ToString::to_string).collect()
    }

    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_map()?.get(key)
    }

    pub(super) fn is_true(&self) -> bool {
        *self == Self::Bool(true)
    }

    pub(super) fn is_false(&self) -> bool {
        *self == Self::Bool(false)
    }

    pub(super) fn is_str(&self, text: &str) -> bool {
        self.as_str() == Some(text)
    }

    pub(super) fn list(&self) -> Vec<Self> {
        match self {
            Self::Nil => Vec::new(),
            Self::Array(items) => items.clone(),
            Self::Map(map) => map
                .iter()
                .map(|(key, value)| Self::Array(vec![Self::Str(key.clone()), value.clone()]))
                .collect(),
            other => vec![other.clone()],
        }
    }

    pub(super) fn includes(&self, key: &str) -> bool {
        match self {
            Self::Str(text) => text.contains(key),
            Self::Array(items) => items.iter().any(|item| item.is_str(key)),
            Self::Map(map) => map.contains_key(key),
            _ => false,
        }
    }

    pub fn inspect(&self) -> String {
        match self {
            Self::Nil => "nil".to_owned(),
            Self::Str(text) => inspect(text),
            Self::Sym(name) => inspect_sym(name),
            Self::Regexp(regexp) => {
                let flags: String = regexp.flags().iter().filter(|f| f.0).map(|f| f.1).collect();
                format!("/{}/{flags}", escape_slashes(&regexp.source))
            }
            Self::Array(items) => {
                let items: Vec<String> = items.iter().map(Self::inspect).collect();
                format!("[{}]", items.join(", "))
            }
            Self::Map(map) => {
                let pairs: Vec<String> = map
                    .iter()
                    .map(|(key, value)| format!("{}=>{}", inspect(key), value.inspect()))
                    .collect();
                format!("{{{}}}", pairs.join(", "))
            }
            Self::Bool(_) | Self::Int(_) | Self::Float(_) => self.to_string(),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nil => Ok(()),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Int(number) => write!(f, "{number}"),
            Self::Float(number) => f.write_str(&float_text(*number)),
            Self::Str(text) | Self::Sym(text) => f.write_str(text),
            Self::Regexp(regexp) => write!(f, "{regexp}"),
            Self::Array(_) | Self::Map(_) => f.write_str(&self.inspect()),
        }
    }
}

pub(super) fn float_text(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_owned();
    }
    if number.is_infinite() {
        return if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_owned();
    }
    let magnitude = number.abs();
    if number != 0.0 && !(1e-4..1e15).contains(&magnitude) {
        let text = format!("{number:e}");
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let point = if digits.contains('.') { "" } else { ".0" };
        let (sign, exponent) = exponent
            .strip_prefix('-')
            .map_or(('+', exponent), |exponent| ('-', exponent));
        return format!("{digits}{point}e{sign}{exponent:0>2}");
    }
    format!("{number:?}")
}

const fn is_special_global(c: char) -> bool {
    matches!(
        c,
        '~' | '*'
            | '$'
            | '?'
            | '!'
            | '@'
            | '/'
            | '\\'
            | ';'
            | ','
            | '.'
            | '='
            | ':'
            | '<'
            | '>'
            | '"'
            | '&'
            | '`'
            | '\''
            | '+'
    )
}

pub(crate) fn inspect_sym(name: &str) -> String {
    let is_word = |word: &str| {
        let is_word_char =
            |c: char| c == '_' || c.is_ascii_alphanumeric() || !(c.is_ascii() || is_unprintable(c));
        word.chars().all(is_word_char)
            && word.starts_with(|c: char| is_word_char(c) && !c.is_ascii_digit())
    };
    let plain = if let Some(global) = name.strip_prefix('$') {
        is_word(global)
            || (!global.is_empty() && global.chars().all(|c| c.is_ascii_digit()))
            || global
                .strip_prefix('-')
                .is_some_and(|flag| is_word(flag) && flag.chars().count() == 1)
            || (global.chars().count() == 1 && global.contains(is_special_global))
    } else if let Some(variable) = name.strip_prefix('@') {
        is_word(variable.strip_prefix('@').unwrap_or(variable))
    } else {
        is_word(name.strip_suffix(['?', '!', '=']).unwrap_or(name))
    };
    let operator = matches!(
        name,
        "==" | "!="
            | "=~"
            | "!~"
            | "<"
            | ">"
            | "<="
            | ">="
            | "<=>"
            | "==="
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "**"
            | "!"
            | "[]"
            | "[]="
            | "<<"
            | ">>"
            | "&"
            | "|"
            | "^"
            | "~"
            | "`"
            | "+@"
            | "-@"
    );
    if plain || operator {
        format!(":{name}")
    } else {
        format!(":{}", inspect_name(name))
    }
}

fn escape_slashes(source: &str) -> String {
    let mut out = String::new();
    let mut escaped = false;
    for c in source.chars() {
        if c == '/' && !escaped {
            out.push('\\');
        }
        escaped = c == '\\' && !escaped;
        out.push(c);
    }
    out
}

pub(super) fn union(left: &Value, right: &Value) -> Value {
    let mut items: Vec<Value> = Vec::new();
    let mut seen = rustc_hash::FxHashSet::default();
    for item in left.list().into_iter().chain(right.list()) {
        let fresh = match &item {
            Value::Str(text) => seen.insert(text.clone()),
            other => !items.contains(other),
        };
        if fresh {
            items.push(item);
        }
    }
    Value::Array(items)
}
