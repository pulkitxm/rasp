use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use regex::{Regex, RegexBuilder};

use super::eval::Scope;
use super::expression::free_parts;
use super::value::{Set, Type, Value, convert, unique};
use crate::hcl::{lexer, parser};
use crate::limit;
use crate::text::Span;

const MAX_PATTERN: usize = 1 << 21;
const MAX_SEARCH: usize = 1 << 26;
const MAX_FILE: u64 = 1 << 24;
const MAX_OUTPUT: usize = 1 << 22;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    Whole,
    Argument(usize),
}

type Outcome = Result<Option<Value>, Failure>;

#[derive(Debug, Clone, Copy)]
pub(super) struct Signature {
    parameters: &'static str,
    output: u8,
}

impl Signature {
    fn is_variadic(self) -> bool {
        self.parameters.ends_with('+')
    }

    pub(super) fn parameter(self, at: usize) -> Option<u8> {
        let kinds = self.parameters.trim_end_matches('+').as_bytes();
        let last = kinds.last().filter(|_| self.is_variadic());
        kinds.get(at).or(last).copied()
    }

    pub(super) fn required(self) -> usize {
        let count = self.parameters.trim_end_matches('+').len();
        count - usize::from(self.is_variadic())
    }

    pub(super) fn output(self) -> Type {
        kind(self.output)
    }
}

fn kind(letter: u8) -> Type {
    let list = |inner| Type::List(Box::new(inner));
    match letter {
        b's' => Type::Text,
        b'n' => Type::Number,
        b'b' => Type::Bool,
        b'l' => list(Type::Any),
        b'S' => list(Type::Text),
        b'B' => list(Type::Bool),
        _ => Type::Any,
    }
}

pub(super) fn accept(parameter: u8, value: &Value) -> Option<Value> {
    if *value == Value::Null && parameter != b'?' {
        return None;
    }
    convert(value, &kind(parameter)).ok()
}

const SIGNATURES: &[(&str, &str, u8)] = &[
    ("abs", "n", b'n'),
    ("abspath", "s", b's'),
    ("alltrue", "B", b'b'),
    ("anytrue", "B", b'b'),
    ("base64decode", "s", b's'),
    ("base64encode", "s", b's'),
    ("base64gzip", "s", b's'),
    ("base64sha256", "s", b's'),
    ("base64sha512", "s", b's'),
    ("basename", "s", b's'),
    ("bcrypt", "sn+", b's'),
    ("can", "?", b'b'),
    ("ceil", "n", b'n'),
    ("chomp", "s", b's'),
    ("chunklist", "ln", b'l'),
    ("cidrhost", "sn", b's'),
    ("cidrnetmask", "s", b's'),
    ("cidrsubnet", "snn", b's'),
    ("cidrsubnets", "sn+", b'S'),
    ("coalesce", "?+", b'*'),
    ("coalescelist", "?+", b'*'),
    ("compact", "S", b'S'),
    ("concat", "*+", b'*'),
    ("contains", "*?", b'b'),
    ("convert", "??", b'*'),
    ("csvdecode", "s", b'*'),
    ("dirname", "s", b's'),
    ("distinct", "l", b'l'),
    ("element", "*n", b'*'),
    ("endswith", "ss", b'b'),
    ("ephemeralasnull", "?", b'*'),
    ("file", "s", b's'),
    ("filebase64", "s", b's'),
    ("filebase64sha256", "s", b's'),
    ("filebase64sha512", "s", b's'),
    ("fileexists", "s", b'b'),
    ("filemd5", "s", b's'),
    ("fileset", "ss", b'*'),
    ("filesha1", "s", b's'),
    ("filesha256", "s", b's'),
    ("filesha512", "s", b's'),
    ("flatten", "*", b'*'),
    ("floor", "n", b'n'),
    ("format", "s?+", b's'),
    ("formatdate", "ss", b's'),
    ("formatlist", "s?+", b'*'),
    ("indent", "ns", b's'),
    ("index", "*?", b'n'),
    ("issensitive", "?", b'b'),
    ("join", "sS+", b's'),
    ("jsondecode", "s", b'*'),
    ("jsonencode", "?", b's'),
    ("keys", "*", b'*'),
    ("length", "*", b'n'),
    ("log", "nn", b'n'),
    ("lookup", "*s?+", b'*'),
    ("lower", "s", b's'),
    ("matchkeys", "lll", b'l'),
    ("max", "n+", b'n'),
    ("md5", "s", b's'),
    ("merge", "?+", b'*'),
    ("min", "n+", b'n'),
    ("nonsensitive", "?", b'*'),
    ("one", "*", b'*'),
    ("parseint", "*n", b'n'),
    ("pathexpand", "s", b's'),
    ("plantimestamp", "", b's'),
    ("pow", "nn", b'n'),
    ("range", "n+", b'*'),
    ("regex", "ss", b'*'),
    ("regexall", "ss", b'*'),
    ("replace", "sss", b's'),
    ("reverse", "*", b'*'),
    ("rsadecrypt", "ss", b's'),
    ("sensitive", "?", b'*'),
    ("setintersection", "*+", b'*'),
    ("setproduct", "*+", b'*'),
    ("setsubtract", "**", b'*'),
    ("setunion", "*+", b'*'),
    ("sha1", "s", b's'),
    ("sha256", "s", b's'),
    ("sha512", "s", b's'),
    ("signum", "n", b'n'),
    ("slice", "*nn", b'*'),
    ("sort", "S", b'S'),
    ("split", "ss", b'S'),
    ("startswith", "ss", b'b'),
    ("strcontains", "ss", b'b'),
    ("strrev", "s", b's'),
    ("substr", "snn", b's'),
    ("sum", "*", b'n'),
    ("templatefile", "s*", b'*'),
    ("templatestring", "s*", b's'),
    ("textdecodebase64", "ss", b's'),
    ("textencodebase64", "ss", b's'),
    ("timeadd", "ss", b's'),
    ("timecmp", "ss", b'n'),
    ("timestamp", "", b's'),
    ("title", "s", b's'),
    ("tobool", "?", b'b'),
    ("tolist", "?", b'*'),
    ("tomap", "?", b'*'),
    ("tonumber", "?", b'n'),
    ("toset", "?", b'*'),
    ("tostring", "?", b's'),
    ("transpose", "*", b'*'),
    ("trim", "ss", b's'),
    ("trimprefix", "ss", b's'),
    ("trimspace", "s", b's'),
    ("trimsuffix", "ss", b's'),
    ("try", "?+", b'*'),
    ("upper", "s", b's'),
    ("urldecode", "s", b's'),
    ("urlencode", "s", b's'),
    ("uuid", "", b's'),
    ("uuidv5", "ss", b's'),
    ("values", "*", b'*'),
    ("yamldecode", "s", b'*'),
    ("yamlencode", "?", b's'),
    ("zipmap", "Sl", b'*'),
];

pub(super) fn signature(name: &str) -> Option<Signature> {
    let at = SIGNATURES
        .binary_search_by_key(&name, |(name, _, _)| name)
        .ok()?;
    SIGNATURES.get(at).map(|(_, parameters, output)| Signature {
        parameters,
        output: *output,
    })
}

macro_rules! text {
    ($value:expr) => {
        Ok(Some(Value::Text($value.into())))
    };
}

macro_rules! list {
    ($items:expr $(,)?) => {
        Ok(Some(Value::list($items.collect())))
    };
}

const fn article(kind: &Type) -> &'static str {
    match kind {
        Type::Text => "a string",
        Type::Number => "a number",
        Type::Bool => "`true` or `false`",
        Type::List(_) => "a list",
        _ => "a value that is not `null`",
    }
}

pub(super) fn wrong(name: &str, parameter: u8, value: &Value) -> String {
    if *value == Value::Null {
        return format!("`{name}` cannot use `null` here");
    }
    format!("`{name}` needs {} here", article(&kind(parameter)))
}

fn unopened(scope: &Scope<'_, '_>, name: &str) -> Option<String> {
    let path = path(scope, name)?;
    if !path.exists() {
        return Some(format!("the file `{name}` does not exist"));
    }
    if path.is_dir() {
        return Some(format!("`{name}` is a directory, not a file"));
    }
    content(&path)
        .is_err()
        .then(|| format!("the file `{name}` cannot be read"))
}

fn untemplated(scope: &Scope<'_, '_>, name: &str, variables: Option<&Value>) -> Option<String> {
    let content = content(&path(scope, name)?).ok()??;
    let parts = lexer::lex_template(&content, Span::new(0, content.len()))
        .and_then(|tokens| parser::parse_template(&content, &tokens));
    let parts = match parts {
        Ok(parts) => parts,
        Err(error) => {
            return Some(format!(
                "the template `{name}` is not valid: {}",
                error.message
            ));
        }
    };
    let mut found = Vec::new();
    free_parts(&parts, &mut Vec::new(), &mut found);
    let is_given = |name: &str| match variables {
        Some(Value::Object(items)) => items.contains_key(name),
        Some(Value::Unknown(Type::Object(fields))) => fields.contains_key(name),
        _ => true,
    };
    found
        .iter()
        .find(|reference| !is_given(reference.root))
        .map(|reference| {
            format!(
                "the template `{name}` uses `{}`, which is not in the given variables",
                reference.root
            )
        })
}

pub(super) fn reason(scope: &Scope<'_, '_>, name: &str, arguments: &[Value]) -> String {
    let found = match (name, arguments) {
        ("templatefile", [Value::Text(file), variables @ ..]) => {
            unopened(scope, file).or_else(|| untemplated(scope, file, variables.first()))
        }
        (_, [Value::Text(file)]) if name.starts_with("file") => unopened(scope, file),
        ("lookup", [Value::Object(_), key]) => key
            .text()
            .map(|key| format!("the map has no key `{key}`, and `lookup` has no default value")),
        _ => None,
    };
    let known = match name {
        "templatefile" => "the second argument of `templatefile` must be a map of variables",
        "coalesce" => "every argument of `coalesce` is `null` or an empty string",
        "coalescelist" => "every argument of `coalescelist` is an empty list",
        "concat" => "every argument of `concat` must be a list",
        "setintersection" | "setproduct" | "setunion" => {
            "every argument of this function must be a set or a list"
        }
        "contains" => "the first argument of `contains` must be a list",
        "element" => "`element` needs a list that is not empty",
        "flatten" => "`flatten` needs a list",
        "join" => "`join` needs lists of strings",
        "jsondecode" => "the text is not valid JSON",
        "keys" | "values" => "this function needs a map or an object",
        "length" => "`length` needs a list, a map or a string",
        "lookup" => "the first argument of `lookup` must be a map",
        "merge" => "every argument of `merge` must be a map or an object",
        "one" => "`one` needs a list with no more than one item",
        "regex" => "the pattern does not match the text",
        "reverse" => "`reverse` needs a list",
        "slice" => "the end index is larger than the length of the list",
        "sum" => "`sum` needs a list of numbers that is not empty",
        "tobool" | "tolist" | "tomap" | "tonumber" | "toset" | "tostring" => {
            "this value cannot be changed to that type"
        }
        "zipmap" => "the two lists of `zipmap` must have the same length",
        _ => "this function cannot use these arguments",
    };
    found.unwrap_or_else(|| known.to_owned())
}

pub(super) fn call(scope: &Scope<'_, '_>, name: &str, arguments: &[Value]) -> Outcome {
    if let ("templatefile", [Value::Text(name), variables]) = (name, arguments) {
        return template(scope, name, variables);
    }
    if matches!(
        name,
        "concat" | "setproduct" | "setunion" | "setintersection"
    ) {
        for (at, argument) in arguments.iter().enumerate() {
            match argument {
                Value::List(_) => {}
                Value::Unknown(Type::Any) => return Ok(None),
                Value::Unknown(kind) if kind.items().is_some() => {}
                _ => return Err(Failure::Argument(at)),
            }
        }
    }
    let shape = |value: &Value| !matches!(value, Value::Unknown(_));
    if !arguments.iter().all(shape) {
        return Ok(None);
    }
    let shallow = matches!(
        name,
        "length" | "keys" | "values" | "merge" | "concat" | "lookup" | "element" | "one"
    );
    if !shallow && !arguments.iter().all(Value::is_known) {
        return Ok(None);
    }
    match arguments {
        [] => none(name),
        [Value::Text(value)] => string(scope, name, value),
        [value] => single(name, value),
        [Value::Text(first), Value::Text(second)] => strings(name, first, second),
        [first, second] => pair(name, first, second),
        _ => many(name, arguments),
    }
}

fn none(name: &str) -> Outcome {
    match name {
        "plantimestamp" | "timestamp" | "uuid" => Ok(None),
        "merge" => Ok(Some(Value::object(BTreeMap::new()))),
        _ => Err(Failure::Whole),
    }
}

fn path(scope: &Scope<'_, '_>, name: &str) -> Option<PathBuf> {
    (!name.starts_with('~')).then(|| scope.base.join(name))
}

fn content(path: &Path) -> std::io::Result<Option<String>> {
    let name = |error: &std::io::Error| rasp_write::name(path, error);
    let data = std::fs::metadata(path).inspect_err(name)?;
    if (!data.is_file() && !data.is_dir()) || data.len() > MAX_FILE {
        return Ok(None);
    }
    let bytes = rasp_write::read(path).inspect_err(name)?;
    Ok(String::from_utf8(bytes).ok())
}

fn regex(pattern: &str) -> Option<Regex> {
    RegexBuilder::new(pattern)
        .size_limit(MAX_PATTERN)
        .dfa_size_limit(MAX_PATTERN)
        .build()
        .ok()
}

fn regexall(pattern: &str, text: &str) -> Option<Value> {
    let regex = regex(pattern)?;
    let mut searched = 0;
    let mut output = Vec::new();
    for found in regex.captures_iter(text) {
        let start = found.get(0).map_or(0, |whole| whole.start());
        searched += text.len() - start;
        if searched > MAX_SEARCH || limit::look() {
            return None;
        }
        output.push(captured(&regex, &found));
    }
    Some(Value::list(output))
}

fn string(scope: &Scope<'_, '_>, name: &str, value: &str) -> Outcome {
    match name {
        "lower" => text!(value.to_lowercase()),
        "upper" => text!(value.to_uppercase()),
        "trimspace" => text!(value.trim()),
        "chomp" => text!(value.trim_end_matches(['\r', '\n'])),
        "strrev" => text!(value.chars().rev().collect::<String>()),
        "jsondecode" => match serde_json::from_str(value) {
            Ok(value) => Ok(Some(decoded(value))),
            Err(error) if error.to_string().starts_with("recursion limit") => Ok(None),
            Err(_) => Err(Failure::Whole),
        },
        "file" => match path(scope, value).map(|path| content(&path)) {
            None => Ok(None),
            Some(Ok(text)) => Ok(text.map(Value::Text)),
            Some(Err(_)) => Err(Failure::Argument(0)),
        },
        "filebase64" if path(scope, value).is_some_and(|path| !rasp_write::may_exist(&path)) => {
            Err(Failure::Argument(0))
        }
        "filebase64sha256" | "filebase64sha512" | "filemd5" | "filesha1" | "filesha256"
        | "filesha512"
            if path(scope, value).is_some_and(|path| !rasp_write::may_exist(&path)) =>
        {
            Err(Failure::Whole)
        }
        "fileexists" => Ok(path(scope, value).map(|path| Value::Bool(path.is_file()))),
        "pathexpand" if !value.starts_with('~') => text!(value),
        "basename" => text!(value.trim_end_matches('/').rsplit('/').next().unwrap_or("")),
        _ => single(name, &Value::Text(value.to_owned())),
    }
}

fn decoded(value: serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(value) => Value::Bool(value),
        serde_json::Value::Number(value) => value
            .as_f64()
            .map_or(Value::Unknown(Type::Number), Value::Number),
        serde_json::Value::String(value) => Value::Text(value),
        serde_json::Value::Array(items) => Value::list(items.into_iter().map(decoded).collect()),
        serde_json::Value::Object(items) => Value::object(
            items
                .into_iter()
                .map(|(key, value)| (key, decoded(value)))
                .collect(),
        ),
    }
}

fn cast(value: &Value, kind: &Type) -> Outcome {
    convert(value, kind)
        .map(Some)
        .map_err(|_| Failure::Argument(0))
}

fn count(length: usize) -> Option<Value> {
    u32::try_from(length)
        .ok()
        .map(|length| Value::Number(f64::from(length)))
}

fn flatten(items: &[Value], output: &mut Vec<Value>) {
    for item in items {
        match item {
            Value::List(items) => flatten(items, output),
            item => output.push(item.clone()),
        }
    }
}

fn single(name: &str, value: &Value) -> Outcome {
    let any = || Box::new(Type::Any);
    let number = value.number();
    match (name, value) {
        ("nonsensitive" | "ephemeralasnull", value) => Ok(Some(value.clone())),
        ("tostring", value) => cast(value, &Type::Text),
        ("tonumber", value) => cast(value, &Type::Number),
        ("tobool", value) => cast(value, &Type::Bool),
        ("tolist", value) => cast(value, &Type::List(any())),
        ("toset", value) => cast(value, &Type::Set(any())),
        ("tomap", value) => cast(value, &Type::Map(any())),
        ("keys", Value::Object(items)) => list!(items.keys().cloned().map(Value::Text)),
        ("values", Value::Object(items)) => list!(items.values().cloned()),
        ("flatten", Value::List(items)) => {
            let mut output = Vec::new();
            flatten(items, &mut output);
            Ok(Some(Value::list(output)))
        }
        ("length", Value::List(items)) => Ok(count(items.len())),
        ("length", Value::Object(items)) => Ok(count(items.len())),
        ("length", Value::Text(text)) => Ok(count(text.chars().count())),
        ("values" | "length" | "flatten", _) => Err(Failure::Whole),
        ("abs", _) => Ok(number.map(|value| Value::Number(value.abs()))),
        ("ceil", _) => Ok(number.map(|value| Value::Number(value.ceil()))),
        ("floor", _) => Ok(number.map(|value| Value::Number(value.floor()))),
        ("distinct", Value::List(items)) => Ok(Some(Value::list(unique(items.iter().cloned())))),
        ("reverse", Value::List(items)) => list!(items.iter().rev().cloned()),
        ("compact", Value::List(items)) => list!(
            items
                .iter()
                .filter(|item| item.text().is_some_and(|text| !text.is_empty()))
                .cloned(),
        ),
        ("sort", Value::List(items)) => {
            let mut items: Vec<String> = items.iter().filter_map(Value::text).collect();
            items.sort();
            list!(items.into_iter().map(Value::Text))
        }
        ("one", Value::List(items)) => match &items[..] {
            [] => Ok(Some(Value::Null)),
            [item] => Ok(Some(item.clone())),
            _ => Err(Failure::Argument(0)),
        },
        ("one" | "keys", _) | ("reverse" | "sum", Value::Text(_) | Value::Number(_)) => {
            Err(Failure::Argument(0))
        }
        ("alltrue", Value::List(items)) => Ok(Some(Value::Bool(
            items.iter().all(|item| item.bool() == Some(true)),
        ))),
        ("anytrue", Value::List(items)) => Ok(Some(Value::Bool(
            items.iter().any(|item| item.bool() == Some(true)),
        ))),
        ("sum", Value::List(items)) if items.is_empty() => Err(Failure::Argument(0)),
        ("coalesce" | "coalescelist" | "merge" | "concat" | "max" | "min", value) => {
            many(name, std::slice::from_ref(value))
        }
        _ => Ok(None),
    }
}

fn strings(name: &str, first: &str, second: &str) -> Outcome {
    match name {
        "split" => list!(second.split(first).map(|part| Value::Text(part.to_owned()))),
        "trimprefix" => text!(first.strip_prefix(second).unwrap_or(first)),
        "trimsuffix" => text!(first.strip_suffix(second).unwrap_or(first)),
        "trim" => text!(first.trim_matches(|character| second.contains(character))),
        "startswith" => Ok(Some(Value::Bool(first.starts_with(second)))),
        "endswith" => Ok(Some(Value::Bool(first.ends_with(second)))),
        "strcontains" => Ok(Some(Value::Bool(first.contains(second)))),
        "regex" => {
            let Some(regex) = regex(first) else {
                return Ok(None);
            };
            regex
                .captures(second)
                .map(|found| Some(captured(&regex, &found)))
                .ok_or(Failure::Whole)
        }
        "regexall" => Ok(regexall(first, second)),
        "contains" | "merge" | "concat" => Err(Failure::Whole),
        _ => many(
            name,
            &[
                Value::Text(first.to_owned()),
                Value::Text(second.to_owned()),
            ],
        ),
    }
}

fn captured(regex: &Regex, found: &regex::Captures<'_>) -> Value {
    let part = |at: usize| {
        found
            .get(at)
            .map_or(Value::Null, |part| Value::Text(part.as_str().to_owned()))
    };
    if regex.captures_len() == 1 {
        return part(0);
    }
    let names: Vec<Option<&str>> = regex.capture_names().skip(1).collect();
    if names.iter().any(Option::is_some) {
        return Value::object(
            (1..)
                .zip(names)
                .filter_map(|(at, name)| Some((name?.to_owned(), part(at))))
                .collect(),
        );
    }
    Value::list((1..regex.captures_len()).map(part).collect())
}

fn template(scope: &Scope<'_, '_>, name: &str, variables: &Value) -> Outcome {
    let names: Option<HashSet<&str>> = match variables {
        Value::Object(items) => Some(items.keys().map(String::as_str).collect()),
        Value::Unknown(Type::Object(fields)) => Some(fields.keys().map(String::as_str).collect()),
        Value::Unknown(Type::Any | Type::Map(_)) => None,
        _ => return Err(Failure::Argument(1)),
    };
    let is_name = |name: &&str| {
        !name.is_empty()
            && name
                .chars()
                .all(|character| character.is_alphanumeric() || matches!(character, '_' | '-'))
    };
    if !names.iter().flatten().all(is_name) {
        return Err(Failure::Argument(1));
    }
    let content = match path(scope, name).map(|path| content(&path)) {
        None | Some(Ok(None)) => return Ok(None),
        Some(Err(_)) => return Err(Failure::Argument(0)),
        Some(Ok(Some(content))) => content,
    };
    let parts = lexer::lex_template(&content, Span::new(0, content.len()))
        .and_then(|tokens| parser::parse_template(&content, &tokens))
        .map_err(|_| Failure::Whole)?;
    let mut found = Vec::new();
    free_parts(&parts, &mut Vec::new(), &mut found);
    let missing = |names: HashSet<&str>| {
        found
            .iter()
            .any(|reference| !names.contains(reference.root))
    };
    if names.is_some_and(missing) {
        Err(Failure::Argument(1))
    } else {
        Ok(None)
    }
}

fn pair(name: &str, first: &Value, second: &Value) -> Outcome {
    match (name, first, second) {
        ("contains", Value::List(items), second) => {
            let same = |item: &Value| {
                item == second || item.text().is_some_and(|text| Some(text) == second.text())
            };
            Ok(Some(Value::Bool(items.iter().any(same))))
        }
        ("element", Value::List(items), _) if items.is_empty() => Err(Failure::Whole),
        ("element", Value::List(items), at) => {
            let length = items.len();
            let Some(at) = at.text().and_then(|at| at.parse::<usize>().ok()) else {
                return Ok(None);
            };
            Ok(items.get(at % length).cloned())
        }
        ("zipmap", Value::List(names), Value::List(values)) if names.len() == values.len() => {
            Ok(Some(Value::object(
                names
                    .iter()
                    .filter_map(Value::text)
                    .zip(values.iter().cloned())
                    .collect(),
            )))
        }
        ("zipmap" | "contains" | "element", _, _) => Err(Failure::Whole),
        ("setsubtract", Value::List(items), Value::List(removed)) => {
            let removed: Set = removed.iter().cloned().collect();
            list!(items.iter().filter(|item| !removed.contains(item)).cloned())
        }
        _ => many(name, &[first.clone(), second.clone()]),
    }
}

fn many(name: &str, arguments: &[Value]) -> Outcome {
    match name {
        "concat" => {
            let mut output = Vec::new();
            for (at, argument) in arguments.iter().enumerate() {
                let Value::List(items) = argument else {
                    return Err(Failure::Argument(at));
                };
                output.extend(items.iter().cloned());
            }
            Ok(Some(Value::list(output)))
        }
        "setunion" => {
            let mut output = Vec::new();
            for argument in arguments {
                let Value::List(items) = argument else {
                    return Ok(None);
                };
                output.extend(items.iter().cloned());
            }
            Ok(Some(Value::list(unique(output))))
        }
        "merge" => {
            let mut output = BTreeMap::new();
            for argument in arguments {
                match argument {
                    Value::Object(items) => output.extend(Rc::unwrap_or_clone(Rc::clone(items))),
                    Value::Null => {}
                    _ => return Err(Failure::Whole),
                }
            }
            Ok(Some(Value::object(output)))
        }
        "coalesce" => arguments
            .iter()
            .find(|value| !matches!(value, Value::Null) && value.text().as_deref() != Some(""))
            .cloned()
            .map(Some)
            .ok_or(Failure::Whole),
        "coalescelist" => arguments
            .iter()
            .find(|value| matches!(value, Value::List(items) if !items.is_empty()))
            .cloned()
            .map(Some)
            .ok_or(Failure::Whole),
        "lookup" => lookup(arguments),
        "join" => {
            let (separator, lists) = arguments.split_first().ok_or(Failure::Whole)?;
            let mut parts = Vec::new();
            for (at, items) in (1..).zip(lists) {
                let Value::List(items) = items else {
                    return Ok(None);
                };
                for item in &**items {
                    parts.push(item.text().ok_or(Failure::Argument(at))?);
                }
            }
            let separator = separator.text().unwrap_or_default();
            let length: usize = parts.iter().map(|part| part.len() + separator.len()).sum();
            if length > MAX_OUTPUT {
                return Ok(None);
            }
            text!(parts.join(&separator))
        }
        "replace" => {
            let texts: Vec<String> = arguments.iter().filter_map(Value::text).collect();
            let [value, from, to] = &texts[..] else {
                return Ok(None);
            };
            if from.len() > 1 && from.starts_with('/') && from.ends_with('/') {
                return Ok(None);
            }
            let count = value.matches(from.as_str()).count();
            if value.len() + count * to.len() > MAX_OUTPUT {
                return Ok(None);
            }
            text!(value.replace(from.as_str(), to))
        }
        "slice" => slice(arguments),
        "format" => Ok(format(arguments)),
        "min" | "max" => {
            let numbers = arguments.iter().filter_map(Value::number);
            let pick = if name == "min" { f64::min } else { f64::max };
            Ok(numbers.reduce(pick).map(Value::Number))
        }
        _ => Ok(None),
    }
}

fn lookup(arguments: &[Value]) -> Outcome {
    let [items, key, defaults @ ..] = arguments else {
        return Ok(None);
    };
    if defaults.len() > 1 {
        return Err(Failure::Whole);
    }
    let Value::Object(items) = items else {
        return Err(Failure::Argument(0));
    };
    let key = key.text().unwrap_or_default();
    items
        .get(&key)
        .or_else(|| defaults.first())
        .cloned()
        .map(Some)
        .ok_or(Failure::Argument(0))
}

fn slice(arguments: &[Value]) -> Outcome {
    let [Value::List(items), from, to] = arguments else {
        return Ok(None);
    };
    let number = |value: &Value| value.text().and_then(|text| text.parse::<usize>().ok());
    let Some((from, to)) = number(from).zip(number(to)) else {
        return Ok(None);
    };
    if to > items.len() {
        return Err(Failure::Argument(2));
    }
    Ok(items.get(from..to).map(|items| Value::list(items.to_vec())))
}

fn format(arguments: &[Value]) -> Option<Value> {
    let (pattern, mut values) = arguments.split_first()?;
    let pattern = pattern.text()?;
    let mut parts = pattern.split('%');
    let mut output = parts.next()?.to_owned();
    while let Some(part) = parts.next() {
        if part.is_empty() {
            output.push('%');
            output.push_str(parts.next().unwrap_or_default());
            continue;
        }
        let rest = part.strip_prefix(['s', 'v'])?;
        let (value, tail) = values.split_first()?;
        output.push_str(&value.text()?);
        output.push_str(rest);
        values = tail;
    }
    values.is_empty().then_some(Value::Text(output))
}
