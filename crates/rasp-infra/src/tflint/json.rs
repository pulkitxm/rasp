use std::collections::HashSet;

use super::json_reader::{decode, string_length};
use crate::hcl::ast::{Attribute, Block, Body, Expr, ExprKind, Item, Label, Name, Part, Template};
use crate::hcl::{lexer, parser};
use crate::limit;
use crate::text::Span;

pub(super) type Problem = (Span, String);

#[derive(Debug)]
pub(super) struct Member<'a> {
    pub(super) name: Name<'a>,
    pub(super) value: Json<'a>,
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

pub(super) const fn first(span: Span) -> Span {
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
            let decoded = decode(body).unwrap_or_else(|_| body.to_owned());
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

pub(super) fn repeated(root: &Json<'_>, known: &mut Vec<Problem>) {
    let known_places: HashSet<usize> = known.iter().map(|(span, _)| span.start).collect();
    let mut waiting = vec![(root, true)];
    while let Some((value, is_top)) = waiting.pop() {
        if limit::step() {
            return;
        }
        match value {
            Json::Array(items, _) => waiting.extend(items.iter().map(|item| (item, is_top))),
            Json::Object(members, _) => {
                let mut names = HashSet::new();
                for member in members {
                    let Name { text, span } = member.name;
                    if (!is_top || text != "//")
                        && !names.insert(text)
                        && !known_places.contains(&span.start)
                    {
                        known.push((span, format!("the name `{text}` is used more than once")));
                    }
                    waiting.push((&member.value, false));
                }
            }
            _ => {}
        }
    }
}

pub(super) type Schema = fn(&[&str]) -> Option<usize>;

#[derive(Default)]
struct Items<'a> {
    all: Vec<Item<'a>>,
    names: HashSet<&'a str>,
}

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
        let mut items = Items::default();
        self.fill(value, path, schema, &mut items);
        Body {
            items: items.all,
            end: value.span().end,
        }
    }

    fn fill(&mut self, value: &Json<'a>, path: &[&str], schema: Schema, items: &mut Items<'a>) {
        if limit::step() {
            return;
        }
        match value {
            Json::Array(values, _) if path != ["locals"] => {
                for value in values {
                    if path.is_empty() && !matches!(value, Json::Object(..)) {
                        self.errors
                            .push((first(value.span()), "expected an object".to_owned()));
                    } else {
                        self.fill(value, path, schema, items);
                    }
                }
            }
            Json::Object(members, _) => {
                for member in members {
                    self.member(member, path, schema, items);
                }
            }
            Json::Null(_) if path != ["locals"] => {}
            _ if matches!(path.first(), Some(&("output" | "moved" | "import"))) => {}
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
        items: &mut Items<'a>,
    ) {
        if member.name.text == "//" {
            return;
        }
        let mut inner: Vec<&str> = path.to_vec();
        inner.push(member.name.text);
        let Some(labels) = schema(&inner) else {
            let value = if matches!(
                inner[..],
                ["variable", "default"] | ["variable" | "output", "description"]
            ) {
                literal(&member.value)
            } else {
                self.expression(&member.value)
            };
            if !items.names.insert(member.name.text) {
                self.errors.push((
                    member.name.span,
                    format!("the argument `{}` is set more than once", member.name.text),
                ));
            }
            items.all.push(Item::Attribute(Attribute {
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
        (path, schema, items): (&[&str], Schema, &mut Items<'a>),
    ) {
        let open = first(value.span());
        if missing == 0 {
            let bodies = match value {
                Json::Array(values, _) => values.iter().collect(),
                Json::Null(_) => Vec::new(),
                other => vec![other],
            };
            for value in bodies {
                let body = self.body(value, path, schema);
                items.all.push(Item::Block(Block {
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
            Json::Array(values, span) => {
                let mut found = false;
                for value in values {
                    if let Json::Object(members, _) = value {
                        if !members.is_empty() {
                            found = true;
                            self.blocks(
                                name,
                                value,
                                (missing, labels.clone()),
                                (path, schema, items),
                            );
                        }
                    } else {
                        self.unnamed(name, value.span());
                    }
                }
                if !found {
                    self.unnamed(name, *span);
                }
            }
            Json::Object(members, _) if !members.is_empty() => {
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
            _ => self.unnamed(name, value.span()),
        }
    }

    fn unnamed(&mut self, block: Name<'a>, span: Span) {
        if block.text == "output" {
            return;
        }
        self.errors.push((
            first(span),
            "expected an object with one name for each block".to_owned(),
        ));
    }

    fn expression(&self, value: &Json<'a>) -> Expr<'a> {
        build(value, &|text, span| self.template(text, span))
    }

    fn template(&self, text: &'a str, span: Span) -> Expr<'a> {
        let plain = plain(text, span);
        if !text.contains("${") && !text.contains("%{") {
            return plain;
        }
        let inside = Span::new(span.start + 1, span.start + 1 + text.len());
        let parts = lexer::lex_template(self.shadow, inside)
            .and_then(|tokens| parser::parse_template(self.shadow, &tokens));
        parts.map_or(plain, |parts| whole(parts, span))
    }
}

fn build<'a>(value: &Json<'a>, text: &dyn Fn(&'a str, Span) -> Expr<'a>) -> Expr<'a> {
    let kind = match value {
        Json::Null(_) => ExprKind::Null,
        Json::Bool(value, _) => ExprKind::Bool(*value),
        Json::Number(digits, _) => ExprKind::Number(digits),
        Json::Text(content, span) => return text(content, *span),
        Json::Array(items, _) => {
            ExprKind::Tuple(items.iter().map(|item| build(item, text)).collect())
        }
        Json::Object(members, _) => ExprKind::Object(
            members
                .iter()
                .map(|member| {
                    (
                        text(member.name.text, member.name.span),
                        build(&member.value, text),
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

fn literal<'a>(value: &Json<'a>) -> Expr<'a> {
    build(value, &plain)
}

fn plain(text: &str, span: Span) -> Expr<'_> {
    let inside = Span::new(span.start + 1, span.start + 1 + text.len());
    whole(vec![Part::Literal(Name { text, span: inside })], span)
}

const fn whole(parts: Vec<Part<'_>>, span: Span) -> Expr<'_> {
    Expr {
        span,
        kind: ExprKind::Template(Template {
            heredoc: true,
            parts,
        }),
    }
}
