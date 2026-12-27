use std::ops::Range;

crate::regexes! {
    TOKEN = r#"\G(?:\s|\#[^\n]*(?:\n|\z))*(?:(?<name>[[:alpha:]_][[:alnum:]_]*[!=]?)|(?<literal>:?"(?:\\.|[^"\\])*"|:?'(?:\\.|[^'\\])*'|:(?:@{0,2}|\$)[[:alpha:]_][[:alnum:]_]*[?!=]?|:\$[!-~]|:(?:\*\*|<=>|===|==|=~|!=|!~|<<|>>|<=|>=|\[\]=|\[\]|[-+]@|[-+*\/%&|^~`!<>])|[-+]?[0-9][0-9_]*)|(?<quoted>`[^`:\x20][^`]*`)|(?<mark>->|=>|\*\*|::|\[\]|[^\s\#]))"#;
}

const MAX_DEPTH: usize = 200;

const PLAIN_TYPES: [&str; 12] = [
    "__todo__", "bool", "bot", "class", "false", "instance", "nil", "self", "top", "true",
    "untyped", "void",
];

const KEYWORDS: [&str; 22] = [
    "alias",
    "as",
    "attr_accessor",
    "attr_reader",
    "attr_writer",
    "def",
    "end",
    "extend",
    "in",
    "include",
    "interface",
    "module",
    "out",
    "prepend",
    "private",
    "public",
    "singleton",
    "type",
    "unchecked",
    "use",
    "class",
    "void",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Name,
    Literal,
    Quoted,
    Mark,
}

struct Token<'t> {
    kind: TokenKind,
    text: &'t str,
    range: Range<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Void {
    Allowed,
    Forbidden,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Parameters {
    Leading,
    Optional,
    Trailing,
    Keywords,
}

struct Parser<'t> {
    tokens: Vec<Token<'t>>,
    at: usize,
    depth: usize,
}

type Found = Option<Range<usize>>;

fn tokens(text: &str) -> Vec<Token<'_>> {
    let kinds = [
        ("name", TokenKind::Name),
        ("literal", TokenKind::Literal),
        ("quoted", TokenKind::Quoted),
        ("mark", TokenKind::Mark),
    ];
    let mut tokens = Vec::new();
    for found in TOKEN.captures_iter(text) {
        for (name, kind) in kinds {
            if let Some(part) = found.name(name) {
                tokens.push(Token {
                    kind,
                    text: part.as_str(),
                    range: part.range(),
                });
            }
        }
    }
    tokens
}

pub(super) fn return_type(text: &str) -> Found {
    let mut parser = Parser {
        tokens: tokens(text),
        at: 0,
        depth: 0,
    };
    if parser.take("[") {
        parser.type_parameters()?;
    }
    parser.method_head()?;
    let found = parser.optional(Void::Allowed)?;
    let is_complete = parser.at == parser.tokens.len();
    is_complete.then_some(found)
}

fn is_constant(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase()) && !name.ends_with(['!', '='])
}

fn is_interface(name: &str) -> bool {
    name.strip_prefix('_').is_some_and(is_constant)
}

fn is_alias(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase()) && !name.ends_with(['!', '='])
}

impl<'t> Parser<'t> {
    fn peek(&self) -> Option<&Token<'t>> {
        self.tokens.get(self.at)
    }

    fn is_mark(&self, text: &str) -> bool {
        self.is_mark_at(self.at, text)
    }

    fn is_mark_at(&self, at: usize, text: &str) -> bool {
        let token = self.tokens.get(at);
        token.is_some_and(|token| token.kind == TokenKind::Mark && token.text == text)
    }

    fn is_joined(&self, at: usize) -> bool {
        let next = self.tokens.get(at + 1);
        next.is_some_and(|next| next.range.start == self.tokens[at].range.end)
    }

    fn take(&mut self, text: &str) -> bool {
        let is_found = self.is_mark(text);
        self.at += usize::from(is_found);
        is_found
    }

    fn expect(&mut self, text: &str) -> Option<()> {
        self.take(text).then_some(())
    }

    fn start(&self) -> Option<usize> {
        Some(self.peek()?.range.start)
    }

    fn since(&self, start: usize) -> Range<usize> {
        start..self.tokens[self.at - 1].range.end
    }

    fn name(&mut self) -> Option<&'t str> {
        let token = self.peek().filter(|token| token.kind == TokenKind::Name)?;
        let text = token.text;
        self.at += 1;
        Some(text)
    }

    fn constant(&mut self) -> Option<&'t str> {
        self.name().filter(|name| is_constant(name))
    }

    fn type_parameters(&mut self) -> Option<()> {
        loop {
            self.constant()?;
            while self.take("<") || self.take(">") {
                self.union(Void::Forbidden)?;
            }
            if !self.take(",") {
                return self.expect("]");
            }
        }
    }

    fn method_head(&mut self) -> Option<()> {
        self.parameters()?;
        self.block()?;
        self.expect("->")
    }

    fn function(&mut self) -> Option<()> {
        self.parameters()?;
        self.bound_self()?;
        self.block()?;
        self.result()
    }

    fn result(&mut self) -> Option<()> {
        self.expect("->")?;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        self.optional(Void::Allowed)?;
        self.depth -= 1;
        Some(())
    }

    fn block(&mut self) -> Option<()> {
        if self.is_mark("?") && self.is_mark_at(self.at + 1, "{") {
            self.at += 1;
        }
        if self.take("{") {
            self.parameters()?;
            self.bound_self()?;
            self.result()?;
            self.expect("}")?;
        }
        Some(())
    }

    fn bound_self(&mut self) -> Option<()> {
        if self.take("[") {
            (self.name()? == "self").then_some(())?;
            self.expect(":")?;
            self.union(Void::Forbidden)?;
            self.expect("]")?;
        }
        Some(())
    }

    fn parameters(&mut self) -> Option<()> {
        if !self.take("(") || self.take(")") {
            return Some(());
        }
        if self.is_mark("?") && self.is_mark_at(self.at + 1, ")") {
            self.at += 2;
            return Some(());
        }
        let mut position = Parameters::Leading;
        let mut keywords = Vec::new();
        loop {
            position = self.parameter(position, &mut keywords)?;
            if !self.take(",") {
                return self.expect(")");
            }
            if self.take(")") {
                return Some(());
            }
        }
    }

    fn parameter(
        &mut self,
        position: Parameters,
        keywords: &mut Vec<String>,
    ) -> Option<Parameters> {
        let next = if self.take("**") {
            Parameters::Keywords
        } else if self.take("*") {
            matches!(position, Parameters::Leading | Parameters::Optional).then_some(())?;
            Parameters::Trailing
        } else {
            let is_optional = self.take("?");
            if let Some(key) = self.key() {
                if keywords.contains(&key) {
                    return None;
                }
                keywords.push(key);
                Parameters::Keywords
            } else {
                match (position, is_optional) {
                    (Parameters::Leading, false) => Parameters::Leading,
                    (Parameters::Leading | Parameters::Optional, true) => Parameters::Optional,
                    (Parameters::Optional | Parameters::Trailing, false) => Parameters::Trailing,
                    _ => return None,
                }
            }
        };
        self.union(Void::Forbidden)?;
        self.parameter_name()?;
        Some(next)
    }

    fn parameter_name(&mut self) -> Option<()> {
        let is_name = |token: &Token<'_>| match token.kind {
            TokenKind::Name => !token.text.ends_with('='),
            kind => kind == TokenKind::Quoted,
        };
        if !self.is_mark(",") && !self.is_mark(")") {
            self.peek().filter(|token| is_name(token))?;
            self.at += 1;
        }
        Some(())
    }

    fn key(&mut self) -> Option<String> {
        let token = self.peek()?;
        let is_name = token.kind == TokenKind::Name && !token.text.ends_with('=');
        if !is_name && token.kind != TokenKind::Quoted {
            return None;
        }
        let mut last = self.at;
        if self.is_joined(last) && self.is_mark_at(last + 1, "?") {
            last += 1;
        }
        if !self.is_joined(last) || !self.is_mark_at(last + 1, ":") {
            return None;
        }
        let parts = &self.tokens[self.at..=last];
        let key = parts.iter().map(|part| part.text).collect();
        self.at = last + 2;
        Some(key)
    }

    fn union(&mut self, void: Void) -> Found {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let start = self.at;
        let mut found = self.optional(void)?;
        while self.is_mark("|") || self.is_mark("&") {
            if self.is_void(start) {
                return None;
            }
            self.at += 1;
            self.optional(Void::Forbidden)?;
            found = self.since(self.tokens[start].range.start);
        }
        self.depth -= 1;
        Some(found)
    }

    fn is_void(&self, at: usize) -> bool {
        let token = &self.tokens[at];
        token.kind == TokenKind::Name && token.text == "void"
    }

    fn optional(&mut self, void: Void) -> Found {
        let start = self.start()?;
        let first = self.at;
        let found = self.simple(void)?;
        if !self.is_mark("?") || self.is_mark_at(self.at + 1, "{") {
            return Some(found);
        }
        let inner = (first..self.at).find(|at| !self.is_mark_at(*at, "("))?;
        if self.is_void(inner) {
            return None;
        }
        self.at += 1;
        Some(self.since(start))
    }

    fn simple(&mut self, void: Void) -> Found {
        let start = self.start()?;
        let kind = self.peek()?.kind;
        if kind == TokenKind::Literal {
            self.at += 1;
        } else if kind == TokenKind::Name || self.is_mark("::") {
            self.named(void)?;
        } else if self.take("(") {
            let found = self.union(void)?;
            self.expect(")")?;
            return Some(found);
        } else if self.take("[") {
            self.items("]", |parser| parser.union(Void::Forbidden).map(|_| ()))?;
        } else if self.take("{") {
            self.record()?;
        } else if self.take("^") {
            self.function()?;
        } else {
            self.expect("[]")?;
        }
        Some(self.since(start))
    }

    fn items(&mut self, end: &str, item: impl Fn(&mut Self) -> Option<()>) -> Option<()> {
        while !self.take(end) {
            item(self)?;
            if !self.take(",") {
                return self.expect(end);
            }
        }
        Some(())
    }

    fn record(&mut self) -> Option<()> {
        let mut keys = Vec::new();
        while !self.take("}") {
            self.take("?");
            let key = self.key().or_else(|| self.literal_key())?;
            if keys.contains(&key) {
                return None;
            }
            keys.push(key);
            self.union(Void::Forbidden)?;
            if !self.take(",") {
                return self.expect("}");
            }
        }
        Some(())
    }

    fn literal_key(&mut self) -> Option<String> {
        let key = self.peek()?;
        let is_literal = key.kind == TokenKind::Literal || ["true", "false"].contains(&key.text);
        let text = key.text.to_string();
        self.at += 1;
        (is_literal && self.take("=>")).then_some(text)
    }

    fn named(&mut self, void: Void) -> Option<()> {
        let is_global = self.is_mark("::");
        if is_global {
            self.is_joined(self.at).then_some(())?;
            self.at += 1;
        }
        let name = self.name()?;
        if !is_global && PLAIN_TYPES.contains(&name) {
            return (name != "void" || void == Void::Allowed).then_some(());
        }
        if !is_global && name == "singleton" {
            self.singleton()?;
        } else {
            self.type_name(name)?;
        }
        if !self.take("[") {
            return Some(());
        }
        (!self.is_mark("]")).then_some(())?;
        self.items("]", |parser| parser.union(Void::Allowed).map(|_| ()))
    }

    fn type_name(&mut self, first: &str) -> Option<()> {
        let mut last = first;
        while is_constant(last) && self.is_next_part() {
            self.at += 1;
            last = self.name()?;
        }
        let is_type = is_constant(last) || is_interface(last) || is_alias(last);
        (is_type && !KEYWORDS.contains(&last)).then_some(())
    }

    fn is_next_part(&self) -> bool {
        self.is_mark("::") && self.is_joined(self.at - 1) && self.is_joined(self.at)
    }

    fn singleton(&mut self) -> Option<()> {
        self.expect("(")?;
        self.take("::");
        self.constant()?;
        while self.is_next_part() {
            self.at += 1;
            self.constant()?;
        }
        self.expect(")")
    }
}

#[cfg(test)]
mod tests {
    use super::return_type;

    #[test]
    fn finds_the_return_type_as_the_reference_parser_does() {
        let mut differences = Vec::new();
        for case in include_str!("rbs_syntax.txt").lines() {
            let (text, expected) = case.split_once(" ==> ").expect("a case has two parts");
            let found = return_type(text).map_or("none", |range| &text[range]);
            if found != expected {
                differences.push(format!("{text}: {found} instead of {expected}"));
            }
        }
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}
