use std::collections::BTreeMap;
use std::path::PathBuf;

use super::script::live;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    Text(String),
    Bool(bool),
    Null,
    Event,
    Person,
    Branch,
    Gate,
    Secret,
    Unknown,
}

impl Value {
    fn is_never(&self, text: &str) -> bool {
        match self {
            Self::Event => !matches!(text, "push" | "pull_request" | "merge_group"),
            Self::Person => text.ends_with("[bot]"),
            Self::Branch => text.starts_with("refs/pull/"),
            _ => false,
        }
    }

    fn equals(&self, other: &Self) -> Option<bool> {
        if *self == Self::Gate || *other == Self::Gate {
            return None;
        }
        for (one, two) in [(self, other), (other, self)] {
            if let (Self::Bool(flag), Self::Null) = (one, two) {
                return Some(!flag);
            }
            if let (Self::Bool(flag), Self::Text(text)) = (one, two)
                && text.is_empty()
            {
                return Some(!flag);
            }
        }
        match (self.text(), other.text()) {
            (Some(left), Some(right)) => Some(left.eq_ignore_ascii_case(&right)),
            (Some(text), None) if other.is_never(&text) => Some(false),
            (None, Some(text)) if self.is_never(&text) => Some(false),
            _ => None,
        }
    }

    fn truth(&self) -> Option<bool> {
        match self {
            Self::Text(text) => Some(!text.is_empty() && text != "0"),
            Self::Bool(flag) => Some(*flag),
            Self::Null => Some(false),
            Self::Gate => Some(true),
            Self::Event | Self::Person | Self::Branch | Self::Secret | Self::Unknown => None,
        }
    }

    fn text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Bool(flag) => Some(flag.to_string()),
            Self::Null => Some(String::new()),
            Self::Event
            | Self::Person
            | Self::Branch
            | Self::Gate
            | Self::Secret
            | Self::Unknown => None,
        }
    }
}

pub(super) type Values = BTreeMap<String, String>;

#[derive(Debug, Clone, Default)]
pub(super) struct Scope {
    pub(super) matrix: Values,
    pub(super) env: Values,
    pub(super) inputs: Values,
    pub(super) steps: Values,
    pub(super) repository: Option<String>,
    pub(super) event: Option<&'static str>,
    pub(super) root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Text(String),
    Name(String),
    Symbol(&'static str),
}

const SYMBOLS: &[&str] = &[
    "==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "(", ")", ",",
];

fn tokens(text: &str) -> Option<Vec<Token>> {
    let mut found = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if let Some(quoted) = rest.strip_prefix('\'') {
            let mut value = String::new();
            let mut tail = quoted;
            loop {
                let (before, after) = tail.split_once('\'')?;
                value.push_str(before);
                if let Some(more) = after.strip_prefix('\'') {
                    value.push('\'');
                    tail = more;
                } else {
                    rest = after;
                    break;
                }
            }
            found.push(Token::Text(value));
        } else if let Some(symbol) = SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol)) {
            found.push(Token::Symbol(symbol));
            rest = rest.strip_prefix(symbol)?;
        } else {
            let is_part = |c: char| c.is_alphanumeric() || "_-.*[]'\"/".contains(c);
            let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            let (name, after) = rest
                .split_at_checked(end)
                .filter(|(name, _)| !name.is_empty())?;
            found.push(Token::Name(name.to_owned()));
            rest = after;
        }
        rest = rest.trim_start();
    }
    Some(found)
}

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    scope: &'a Scope,
}

const DEEPEST: usize = 64;

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn take(&mut self, symbol: &str) -> bool {
        let is_next = matches!(self.peek(), Some(Token::Symbol(next)) if *next == symbol);
        self.at += usize::from(is_next);
        is_next
    }

    fn either(&mut self) -> Option<Value> {
        let mut left = self.both()?;
        while self.take("||") {
            let right = self.both()?;
            left = match (left.truth(), right.truth()) {
                (Some(true), _) => left,
                (Some(false), _) => right,
                (None, _) if left == Value::Secret && right.text().is_some() => right,
                (None, Some(true)) if right == Value::Bool(true) => right,
                (None, _) => Value::Unknown,
            };
        }
        Some(left)
    }

    fn both(&mut self) -> Option<Value> {
        let mut left = self.compared()?;
        while self.take("&&") {
            let right = self.compared()?;
            left = match (left.truth(), right.truth()) {
                (Some(false), _) => left,
                (Some(true), _) => right,
                (None, Some(false)) => Value::Bool(false),
                (None, _) if left == Value::Secret || right == Value::Secret => Value::Secret,
                (None, _) => Value::Unknown,
            };
        }
        Some(left)
    }

    fn compared(&mut self) -> Option<Value> {
        let left = self.single()?;
        for (symbol, wanted) in [
            ("==", Some(true)),
            ("!=", Some(false)),
            ("<=", None),
            (">=", None),
            ("<", None),
            (">", None),
        ] {
            if self.take(symbol) {
                let right = self.single()?;
                if left == Value::Gate || right == Value::Gate {
                    return Some(Value::Gate);
                }
                let equal = left.equals(&right);
                let is_a_branch = left == Value::Branch || right == Value::Branch;
                if is_a_branch && equal.is_none() && wanted == Some(false) {
                    return Some(Value::Bool(true));
                }
                return Some(match (equal, wanted) {
                    (Some(equal), Some(wanted)) => Value::Bool(equal == wanted),
                    _ => Value::Unknown,
                });
            }
        }
        Some(left)
    }

    fn single(&mut self) -> Option<Value> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let value = if self.take("!") {
            match self.single()? {
                Value::Gate => Value::Gate,
                value => value
                    .truth()
                    .map_or(Value::Unknown, |truth| Value::Bool(!truth)),
            }
        } else if self.take("(") {
            let inner = self.either()?;
            if !self.take(")") {
                return None;
            }
            inner
        } else {
            let token = self.peek()?.clone();
            self.at += 1;
            match token {
                Token::Text(text) => Value::Text(text),
                Token::Name(name) if self.take("(") => self.call(&name)?,
                Token::Name(name) => lookup(&name, self.scope),
                Token::Symbol(_) => return None,
            }
        };
        self.depth -= 1;
        Some(value)
    }

    fn call(&mut self, name: &str) -> Option<Value> {
        let mut args = Vec::new();
        while !self.take(")") {
            args.push(self.either()?);
            if !self.take(",") && !matches!(self.peek(), Some(Token::Symbol(")"))) {
                return None;
            }
        }
        let texts: Option<Vec<String>> = args.iter().map(Value::text).collect();
        Some(
            match (name.to_ascii_lowercase().as_str(), texts.as_deref()) {
                ("always" | "success", _) => Value::Bool(true),
                ("failure" | "cancelled", _) => Value::Bool(false),
                ("hashfiles", Some(files)) if !files.iter().any(|file| file.contains('*')) => {
                    let exists = files
                        .iter()
                        .any(|file| self.scope.root.join(file).is_file());
                    Value::Text(if exists { "present" } else { "" }.to_owned())
                }
                ("contains", Some([whole, part])) => {
                    Value::Bool(lower(whole).contains(&lower(part)))
                }
                ("startswith", Some([whole, part])) => {
                    Value::Bool(lower(whole).starts_with(&lower(part)))
                }
                ("endswith", Some([whole, part])) => {
                    Value::Bool(lower(whole).ends_with(&lower(part)))
                }
                ("format", Some([pattern, values @ ..])) => {
                    let mut text = pattern.clone();
                    for (index, value) in values.iter().enumerate() {
                        text = text.replace(&format!("{{{index}}}"), value);
                    }
                    Value::Text(text)
                }
                _ => Value::Unknown,
            },
        )
    }
}

fn lower(text: &str) -> String {
    text.to_ascii_lowercase()
}

fn lookup(name: &str, scope: &Scope) -> Value {
    match name {
        "true" => return Value::Bool(true),
        "false"
        | "github.event.pull_request.draft"
        | "github.event.pull_request.head.repo.fork" => return Value::Bool(false),
        "null" => return Value::Null,
        "github.event.head_commit.message" => return Value::Text(String::new()),
        "github.ref" | "github.ref_name" | "github.head_ref" => return Value::Branch,
        "github.repository" | "github.event.pull_request.head.repo.full_name" => {
            return scope.repository.clone().map_or(Value::Unknown, Value::Text);
        }
        "github.repository_owner" => {
            return scope
                .repository
                .as_ref()
                .and_then(|name| name.split('/').next())
                .map_or(Value::Unknown, |owner| Value::Text(owner.to_owned()));
        }
        "github.event_name" => {
            return scope
                .event
                .map_or(Value::Event, |event| Value::Text(event.to_owned()));
        }
        "github.actor" | "github.event.pull_request.user.login" => return Value::Person,
        "github.workspace" => return Value::Text(live("$RASP_ROOT")),
        "github.sha" => return Value::Text(live("$(git rev-parse HEAD)")),
        "runner.temp" => return Value::Text(live("${TMPDIR:-/tmp}")),
        _ => {}
    }
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        return Value::Text(name.to_owned());
    }
    let known = |values: &Values, key: &str, otherwise: Value| {
        values
            .get(key)
            .map_or(otherwise, |text| match text.as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => Value::Text(text.clone()),
            })
    };
    let normal = name.replace("['", ".").replace("']", "");
    match normal.split_once('.') {
        Some(("secrets", _)) => Value::Secret,
        Some(("matrix", key)) => known(&scope.matrix, key, Value::Null),
        Some(("env", key)) => scope
            .env
            .get(key)
            .map_or(Value::Unknown, |text| Value::Text(text.clone())),
        Some(("github", key)) if key.starts_with("event.inputs.") => Value::Text(String::new()),
        Some(("inputs", key)) => known(&scope.inputs, key, Value::Unknown),
        Some(("steps", key))
            if key.ends_with(".outputs.cache-hit")
                || key.ends_with(".outputs.cache-matched-key") =>
        {
            Value::Null
        }
        Some(("steps", key)) => known(&scope.steps, key, Value::Unknown),
        Some(("needs", key)) if key.ends_with(".result") => Value::Text("success".to_owned()),
        Some(("needs", key)) if key.contains(".outputs.") => Value::Gate,
        _ => Value::Unknown,
    }
}

fn evaluate(text: &str, scope: &Scope) -> Value {
    let Some(tokens) = tokens(text) else {
        return Value::Unknown;
    };
    let mut parser = Parser {
        tokens,
        at: 0,
        depth: 0,
        scope,
    };
    parser
        .either()
        .filter(|_| parser.at == parser.tokens.len())
        .unwrap_or(Value::Unknown)
}

pub(super) fn condition(text: &str, scope: &Scope) -> Option<bool> {
    let text = text.trim();
    let inner = text
        .strip_prefix("${{")
        .and_then(|rest| rest.strip_suffix("}}"))
        .filter(|inner| !inner.contains("${{"))
        .unwrap_or(text);
    if !inner.contains("github.event_name") {
        return evaluate(inner, scope).truth();
    }
    let answers = ["push", "pull_request"].map(|event| {
        let scope = Scope {
            event: Some(event),
            ..scope.clone()
        };
        evaluate(inner, &scope).truth()
    });
    if answers.contains(&Some(true)) {
        Some(true)
    } else if answers.contains(&None) {
        None
    } else {
        Some(false)
    }
}

fn on_every_event(inner: &str, scope: &Scope) -> Option<String> {
    if !inner.contains("github.event_name") {
        return None;
    }
    let [push, request] = ["push", "pull_request"].map(|event| {
        let scope = Scope {
            event: Some(event),
            ..scope.clone()
        };
        evaluate(inner, &scope).text()
    });
    push.filter(|text| request.as_ref() == Some(text))
}

const MOST_TEXT: usize = 100_000;

pub(super) fn fill(text: &str, scope: &Scope) -> Result<String, String> {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${{") {
        let (inner, tail) = after
            .split_once("}}")
            .ok_or_else(|| "${{ without }}".to_owned())?;
        filled.push_str(before);
        let of_the_machine = match inner.trim() {
            "runner.os" => Some("$RUNNER_OS"),
            "runner.arch" => Some("$RUNNER_ARCH"),
            _ => None,
        };
        if let Some(name) = of_the_machine {
            filled.push_str(&live(name));
            rest = tail;
            continue;
        }
        let value = evaluate(inner, scope)
            .text()
            .or_else(|| on_every_event(inner, scope))
            .ok_or_else(|| format!("${{{{ {} }}}}", inner.trim()))?;
        filled.push_str(&value);
        if filled.len() > MOST_TEXT {
            return Err(format!("${{{{ {} }}}}", inner.trim()));
        }
        rest = tail;
    }
    filled.push_str(rest);
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::{Scope, condition, fill};

    fn scope() -> Scope {
        let mut scope = Scope {
            repository: Some("acme/shop".to_owned()),
            ..Scope::default()
        };
        for (key, value) in [("node", "20"), ("os", "ubuntu-latest"), ("full", "true")] {
            drop(scope.matrix.insert(key.to_owned(), value.to_owned()));
        }
        scope
    }

    #[test]
    fn conditions_are_true_false_or_unknown() {
        for (text, wanted) in [
            ("matrix.node == 20", Some(true)),
            ("${{ matrix.node != '20' }}", Some(false)),
            ("always() && matrix.full", Some(true)),
            ("failure()", Some(false)),
            ("!cancelled()", Some(true)),
            ("github.ref == 'refs/heads/main'", None),
            (
                "github.ref == 'refs/heads/main' && matrix.node == '18'",
                Some(false),
            ),
            (
                "github.repository == 'acme/shop' && !matrix.missing",
                Some(true),
            ),
            ("startsWith(matrix.os, 'ubuntu')", Some(true)),
            (
                "contains(matrix.os, 'win') || github.event_name == 'push'",
                Some(true),
            ),
            ("matrix['node'] == '20'", Some(true)),
            ("(matrix.node == '20'", None),
            ("steps.changes.outputs.web == 'true'", None),
            ("github.event_name != 'schedule'", Some(true)),
            ("github.event_name == 'pull_request'", Some(true)),
            ("github.event_name != 'pull_request'", Some(true)),
            ("github.event_name == 'merge_group'", Some(false)),
            (
                "github.event_name == 'push' && github.ref == 'refs/heads/main'",
                None,
            ),
            ("needs.changes.outputs.web == 'true'", Some(true)),
            ("!needs.changes.outputs.docs_only", Some(true)),
            ("needs.changes.outputs.docs_only == 'false'", Some(true)),
            ("needs.lint.result == 'success'", Some(true)),
            ("steps.cache.outputs.cache-hit != 'true'", Some(true)),
            ("hashFiles('no-such-file') == ''", Some(true)),
            ("github.actor != 'dependabot[bot]'", Some(true)),
            ("matrix.none == false", Some(true)),
            ("matrix.none != false", Some(false)),
            ("github.event.inputs.skip == false", Some(true)),
            ("github.event.inputs.skip == true", Some(false)),
            ("github.ref != 'refs/heads/main'", Some(true)),
            (
                "github.event.pull_request.head.repo.full_name == github.repository",
                Some(true),
            ),
            (
                "!contains(github.event.head_commit.message, 'skip ci')",
                Some(true),
            ),
            ("", None),
        ] {
            assert_eq!(condition(text, &scope()), wanted, "{text}");
        }
    }

    #[test]
    fn fills_known_values_and_names_the_first_unknown_one() {
        assert_eq!(
            fill("node ${{ matrix.node }} on ${{matrix.os}}", &scope()),
            Ok("node 20 on ubuntu-latest".to_owned()),
            "known"
        );
        assert_eq!(
            fill("x ${{ secrets.TOKEN }}", &scope()),
            Err("${{ secrets.TOKEN }}".to_owned()),
            "unknown"
        );
    }
}
