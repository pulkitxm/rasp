use crate::hcl::ast::{Attribute, Block, Body, Expr, ExprKind, Item, Label, Name, Part, Template};
use crate::hcl::{lexer, parser};
use crate::text::Span;

const MAX_DEPTH: usize = 128;

type Problem = (Span, String);

#[derive(Debug)]
pub(super) struct Member<'a> {
    name: Name<'a>,
    value: Json<'a>,
}

#[derive(Debug)]
pub(super) enum Json<'a> {
    Null(Span),
    Bool(bool, Span),
    Number(&'a str, Span),
    Text(&'a str, Span),
    Array(Vec<Json<'a>>, Span),
    Object(Vec<Member<'a>>, Span),
}

impl Json<'_> {
    pub(super) const fn span(&self) -> Span {
        match self {
            Self::Null(span)
            | Self::Bool(_, span)
            | Self::Number(_, span)
            | Self::Text(_, span)
            | Self::Array(_, span)
            | Self::Object(_, span) => *span,
        }
    }
}

const fn first(span: Span) -> Span {
    Span::new(span.start, span.start + 1)
}

pub(super) fn shadow(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        let (before, tail) = rest.split_at_checked(open + 1).unwrap_or((rest, ""));
        output.push_str(before);
        let length = string_length(tail);
        let (body, tail) = tail.split_at_checked(length).unwrap_or((tail, ""));
        if body.contains('\\') {
            let decoded = serde_json::from_str::<String>(&format!("\"{body}\""))
                .unwrap_or_else(|_| body.to_owned());
            let padding = body.len().saturating_sub(decoded.len());
            output.push_str(&decoded);
            output.extend(std::iter::repeat_n('\0', padding));
        } else {
            output.push_str(body);
        }
        rest = tail.strip_prefix('"').map_or(tail, |after| {
            output.push('"');
            after
        });
    }
    output.push_str(rest);
    output
}

fn string_length(text: &str) -> usize {
    let mut escaped = false;
    text.bytes()
        .position(|byte| {
            let ends = !escaped && matches!(byte, b'"' | b'\n');
            escaped = !escaped && byte == b'\\';
            ends
        })
        .unwrap_or(text.len())
}

struct Reader<'a> {
    text: &'a str,
    shadow: &'a str,
    at: usize,
    depth: usize,
}

pub(super) fn parse<'a>(text: &'a str, shadow: &'a str) -> Result<Json<'a>, Vec<Problem>> {
    let mut reader = Reader {
        text,
        shadow,
        at: 0,
        depth: 0,
    };
    let value = reader.value()?;
    reader.blank();
    if reader.at < text.len() {
        return Err(vec![reader.wrong("expected the end of the file")]);
    }
    if matches!(value, Json::Array(..) | Json::Object(..)) {
        Ok(value)
    } else {
        Err(vec![(
            value.span(),
            "the root must be an object".to_owned(),
        )])
    }
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        self.text.get(self.at..).unwrap_or_default()
    }

    fn blank(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
    }

    fn wrong(&self, message: &str) -> Problem {
        (Span::new(self.at, self.at), message.to_owned())
    }

    fn eat(&mut self, text: &str) -> bool {
        self.blank();
        let found = self.rest().starts_with(text);
        self.at += if found { text.len() } else { 0 };
        found
    }

    fn value(&mut self) -> Result<Json<'a>, Vec<Problem>> {
        self.blank();
        let start = self.at;
        if self.depth >= MAX_DEPTH {
            return Err(vec![self.wrong("the code is nested too deeply")]);
        }
        if self.eat("{") {
            return self.object(start);
        }
        if self.eat("[") {
            return self.array(start);
        }
        if self.rest().starts_with('"') {
            let name = self.string()?;
            return Ok(Json::Text(name.text, name.span));
        }
        let rest = self.rest();
        let length = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '_')))
            .unwrap_or(rest.len());
        let word = rest.get(..length).unwrap_or_default();
        let span = Span::new(start, start + length);
        let value = match word {
            "null" => Json::Null(span),
            "true" => Json::Bool(true, span),
            "false" => Json::Bool(false, span),
            _ if serde_json::from_str::<serde_json::Number>(word).is_ok() => {
                Json::Number(word, span)
            }
            _ => return Err(vec![(span, "expected a JSON value".to_owned())]),
        };
        self.at = span.end;
        Ok(value)
    }

    fn string(&mut self) -> Result<Name<'a>, Vec<Problem>> {
        let start = self.at;
        let body = self.text.get(start + 1..).unwrap_or_default();
        let length = string_length(body);
        let raw = body.get(..length).unwrap_or_default();
        let end = start + 1 + length;
        let span = Span::new(start, end + 1);
        if !body.get(length..).unwrap_or_default().starts_with('"') {
            return Err(vec![(
                first(span),
                "this string has no closing quote".to_owned(),
            )]);
        }
        if let Err(error) = serde_json::from_str::<String>(&format!("\"{raw}\"")) {
            let at = (start + error.column()).saturating_sub(1);
            return Err(vec![(
                Span::new(at, at + 1),
                "this string is not valid".to_owned(),
            )]);
        }
        self.at = span.end;
        let text = self.shadow.get(start + 1..end).unwrap_or_default();
        Ok(Name {
            text: text.trim_end_matches('\0'),
            span,
        })
    }

    fn array(&mut self, start: usize) -> Result<Json<'a>, Vec<Problem>> {
        self.depth += 1;
        let mut items = Vec::new();
        while !self.eat("]") {
            items.push(self.value()?);
            if self.eat(",") {
                continue;
            }
            if self.eat("]") {
                break;
            }
            return Err(vec![self.wrong("expected `,` or `]`")]);
        }
        self.depth -= 1;
        Ok(Json::Array(items, Span::new(start, self.at)))
    }

    fn object(&mut self, start: usize) -> Result<Json<'a>, Vec<Problem>> {
        self.depth += 1;
        let open = (
            Span::new(start, start + 1),
            "this object is not closed".to_owned(),
        );
        let mut members = Vec::new();
        while !self.eat("}") {
            self.blank();
            if !self.rest().starts_with('"') {
                return Err(vec![open, self.wrong("expected a quoted name")]);
            }
            let name = self.string()?;
            if !self.eat(":") {
                return Err(vec![open, self.wrong("expected `:`")]);
            }
            let value = self.value()?;
            members.push(Member { name, value });
            if self.eat(",") {
                self.blank();
                if self.rest().starts_with('}') {
                    return Err(vec![open, self.wrong("a trailing comma is not allowed")]);
                }
                continue;
            }
            if self.eat("}") {
                break;
            }
            return Err(vec![open, self.wrong("expected `,` or `}`")]);
        }
        self.depth -= 1;
        Ok(Json::Object(members, Span::new(start, self.at)))
    }
}

pub(super) fn terraform(path: &[&str]) -> Option<usize> {
    match path {
        ["resource" | "data" | "ephemeral" | "action" | "list"] | ["check", "data"] => Some(2),
        ["variable" | "output" | "module" | "provider" | "check"]
        | ["terraform", "backend" | "provider_meta"] => Some(1),
        ["terraform" | "locals" | "moved" | "import" | "removed"]
        | ["terraform", "required_providers" | "cloud"]
        | ["check", "assert"]
        | ["variable", "validation"] => Some(0),
        _ => None,
    }
}

pub(super) type Schema = fn(&[&str]) -> Option<usize>;

pub(super) struct Converter<'a> {
    shadow: &'a str,
    pub(super) errors: Vec<Problem>,
}

impl<'a> Converter<'a> {
    pub(super) const fn new(shadow: &'a str) -> Self {
        Self {
            shadow,
            errors: Vec::new(),
        }
    }

    pub(super) fn members(&self, root: &Json<'a>) -> Vec<Expr<'a>> {
        match root {
            Json::Array(items, _) => items.iter().flat_map(|item| self.members(item)).collect(),
            Json::Object(members, _) => members
                .iter()
                .filter(|member| member.name.text != "//")
                .map(|member| self.expression(&member.value))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn note(&self, root: &Json<'a>) -> Option<Expr<'a>> {
        let Json::Object(members, _) = root else {
            return None;
        };
        members
            .iter()
            .find(|member| member.name.text == "//")
            .map(|member| self.expression(&member.value))
    }

    pub(super) fn body(&mut self, value: &Json<'a>, path: &[&str], schema: Schema) -> Body<'a> {
        let mut body = Body {
            items: Vec::new(),
            end: value.span().end,
        };
        self.fill(value, path, schema, &mut body.items);
        body
    }

    fn fill(&mut self, value: &Json<'a>, path: &[&str], schema: Schema, items: &mut Vec<Item<'a>>) {
        match value {
            Json::Array(values, _) => {
                for value in values {
                    self.fill(value, path, schema, items);
                }
            }
            Json::Object(members, _) => {
                for member in members {
                    self.member(member, path, schema, items);
                }
            }
            Json::Null(_) => {}
            _ => self.errors.push((
                value.span(),
                "expected an object or a list of objects".to_owned(),
            )),
        }
    }

    fn member(
        &mut self,
        member: &Member<'a>,
        path: &[&str],
        schema: Schema,
        items: &mut Vec<Item<'a>>,
    ) {
        if member.name.text == "//" {
            return;
        }
        let mut inner: Vec<&str> = path.to_vec();
        inner.push(member.name.text);
        let Some(labels) = schema(&inner) else {
            let value = self.expression(&member.value);
            items.push(Item::Attribute(Attribute {
                name: member.name,
                value,
            }));
            return;
        };
        self.blocks(
            member.name,
            &member.value,
            (labels, Vec::new()),
            (&inner, schema, items),
        );
    }

    fn blocks(
        &mut self,
        name: Name<'a>,
        value: &Json<'a>,
        (missing, labels): (usize, Vec<Label<'a>>),
        (path, schema, items): (&[&str], Schema, &mut Vec<Item<'a>>),
    ) {
        let open = first(value.span());
        if missing == 0 {
            let bodies = match value {
                Json::Array(values, _) => values.iter().collect(),
                other => vec![other],
            };
            for value in bodies {
                if matches!(value, Json::Null(_)) {
                    continue;
                }
                let body = self.body(value, path, schema);
                items.push(Item::Block(Block {
                    name,
                    labels: labels.clone(),
                    open,
                    close: open,
                    body,
                }));
            }
            return;
        }
        match value {
            Json::Array(values, _) => {
                for value in values {
                    self.blocks(
                        name,
                        value,
                        (missing, labels.clone()),
                        (path, schema, items),
                    );
                }
            }
            Json::Object(members, _) => {
                for member in members {
                    let mut labels = labels.clone();
                    labels.push(Label {
                        text: member.name.text,
                        span: member.name.span,
                        quoted: true,
                    });
                    self.blocks(
                        name,
                        &member.value,
                        (missing - 1, labels),
                        (path, schema, items),
                    );
                }
            }
            Json::Null(_) => {}
            _ => self.errors.push((
                value.span(),
                "expected an object with one name for each block".to_owned(),
            )),
        }
    }

    pub(super) fn expression(&self, value: &Json<'a>) -> Expr<'a> {
        let kind = match value {
            Json::Null(_) => ExprKind::Null,
            Json::Bool(value, _) => ExprKind::Bool(*value),
            Json::Number(text, _) => ExprKind::Number(text),
            Json::Text(text, span) => return self.template(text, *span),
            Json::Array(items, _) => {
                ExprKind::Tuple(items.iter().map(|item| self.expression(item)).collect())
            }
            Json::Object(members, _) => ExprKind::Object(
                members
                    .iter()
                    .map(|member| {
                        (
                            self.template(member.name.text, member.name.span),
                            self.expression(&member.value),
                        )
                    })
                    .collect(),
            ),
        };
        Expr {
            span: value.span(),
            kind,
        }
    }

    fn template(&self, text: &'a str, span: Span) -> Expr<'a> {
        let inside = Span::new(span.start + 1, span.start + 1 + text.len());
        let plain = vec![Part::Literal(Name { text, span: inside })];
        let parts = if text.contains("${") || text.contains("%{") {
            lexer::lex_template(self.shadow, inside)
                .and_then(|tokens| parser::parse_template(self.shadow, &tokens))
                .unwrap_or(plain)
        } else {
            plain
        };
        Expr {
            span,
            kind: ExprKind::Template(Template {
                heredoc: true,
                parts,
            }),
        }
    }
}
