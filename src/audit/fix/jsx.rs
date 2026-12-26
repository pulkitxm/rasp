use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Expression, JSXAttributeItem, JSXAttributeName, JSXAttributeValue, JSXChild, JSXElement,
    JSXElementName, JSXExpression, JSXOpeningElement, Program, Statement,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{ParseOptions, Parser};
use oxc_span::{GetSpan as _, SourceType, Span};

use crate::fmt::depth::{Syntax, is_too_deep};

use super::tags::{Attr, Tag, Text, Value, decode, literal};

struct Finder<'s> {
    source: &'s str,
    tags: Vec<Tag>,
    parents: Vec<usize>,
    depth: usize,
    lost: bool,
}

pub(crate) const DEEPEST: usize = 4000;

const fn range(span: Span) -> std::ops::Range<usize> {
    span.start as usize..span.end as usize
}

pub(crate) fn html_name(name: &str) -> String {
    match name {
        "className" => "class".to_owned(),
        "htmlFor" => "for".to_owned(),
        "httpEquiv" => "http-equiv".to_owned(),
        "acceptCharset" => "accept-charset".to_owned(),
        _ => name.to_ascii_lowercase(),
    }
}

pub(crate) fn source_type(path: &str) -> SourceType {
    match path.rsplit('.').next() {
        Some("ts" | "mts") => SourceType::ts(),
        Some("tsx") => SourceType::tsx(),
        _ => SourceType::jsx(),
    }
}

pub(crate) fn scan(path: &str, source: &str) -> Vec<Tag> {
    with_program(path, source, |program| {
        let mut finder = Finder {
            source,
            tags: Vec::new(),
            parents: Vec::new(),
            depth: 0,
            lost: false,
        };
        finder.visit_program(program);
        if finder.lost { Vec::new() } else { finder.tags }
    })
    .unwrap_or_default()
}

pub(crate) fn without_comments(path: &str, source: &str) -> Option<String> {
    if !source.contains("/*") && !source.contains("//") {
        return None;
    }
    let comments = with_program(path, source, |program| {
        program
            .comments
            .iter()
            .map(|comment| range(comment.span))
            .collect::<Vec<_>>()
    })?;
    let mut bare = String::with_capacity(source.len());
    let mut from = 0;
    for comment in comments {
        bare.push_str(source.get(from..comment.start)?);
        from = comment.end;
        let blank = source.get(comment)?.bytes();
        bare.extend(blank.map(|byte| if byte == b'\n' { '\n' } else { ' ' }));
    }
    bare.push_str(source.get(from..)?);
    Some(bare)
}

pub(crate) fn with_program<T: Send>(
    path: &str,
    source: &str,
    read: impl FnOnce(&Program<'_>) -> T + Send,
) -> Option<T> {
    if is_too_deep(
        source,
        Syntax::Script { jsx: true },
        crate::nesting::fmt_levels(),
    ) {
        return None;
    }
    crate::fmt::on_large_stack(|| {
        let allocator = Allocator::default();
        let options = ParseOptions {
            allow_return_outside_function: true,
            ..ParseOptions::default()
        };
        let parsed = Parser::new(&allocator, source, source_type(path))
            .with_options(options)
            .parse();
        parsed.diagnostics.is_empty().then(|| read(&parsed.program))
    })
    .ok()
    .flatten()
}

impl Finder<'_> {
    fn attributes(&self, opening: &JSXOpeningElement<'_>, tag: &mut Tag) {
        for item in &opening.attributes {
            let JSXAttributeItem::Attribute(attribute) = item else {
                tag.open_ended = true;
                continue;
            };
            let name = match &attribute.name {
                JSXAttributeName::Identifier(id) => html_name(id.name.as_str()),
                JSXAttributeName::NamespacedName(name) => {
                    format!("{}:{}", name.namespace.name, name.name.name)
                }
            };
            if name == "dangerouslysetinnerhtml" {
                tag.text.dynamic = true;
                continue;
            }
            if name == "key" || name == "ref" || is_handler(&attribute.name) {
                continue;
            }
            let value = match &attribute.value {
                None => Value::Empty,
                Some(JSXAttributeValue::StringLiteral(text)) => {
                    let span = range(text.span);
                    self.source
                        .get(span.start + 1..span.end.saturating_sub(1))
                        .and_then(decode)
                        .map_or(Value::Dynamic, Value::Static)
                }
                Some(JSXAttributeValue::ExpressionContainer(container)) => {
                    let span = range(container.span);
                    literal(
                        self.source
                            .get(span.start + 1..span.end.saturating_sub(1))
                            .unwrap_or_default(),
                    )
                }
                Some(_) => Value::Dynamic,
            };
            tag.attrs.push(Attr {
                name,
                name_span: range(attribute.name.span()),
                value,
                value_span: attribute.value.as_ref().map(|value| range(value.span())),
                span: range(attribute.span),
            });
        }
    }

    fn text(&self, element: &JSXElement<'_>, text: &mut Text) {
        self.children(&element.children, text);
    }

    fn children(&self, children: &[JSXChild<'_>], text: &mut Text) {
        for child in children {
            match child {
                JSXChild::Text(words) => {
                    match self.source.get(range(words.span)).and_then(decode) {
                        Some(words) => text.push(&words),
                        None => text.dynamic = true,
                    }
                }
                JSXChild::Element(element) => {
                    text.dynamic |=
                        !matches!(element.opening_element.name, JSXElementName::Identifier(_));
                    self.text(element, text);
                }
                JSXChild::Fragment(fragment) => self.children(&fragment.children, text),
                JSXChild::ExpressionContainer(container) => match &container.expression {
                    JSXExpression::EmptyExpression(_) => {}
                    JSXExpression::StringLiteral(words) => {
                        text.push(words.value.as_str().unwrap_or_default());
                    }
                    _ => text.dynamic = true,
                },
                JSXChild::Spread(_) => text.dynamic = true,
            }
        }
    }
}

fn is_handler(name: &JSXAttributeName<'_>) -> bool {
    matches!(name, JSXAttributeName::Identifier(id) if id
        .name
        .strip_prefix("on")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase())))
}

impl<'a> Visit<'a> for Finder<'_> {
    fn visit_expression(&mut self, expression: &Expression<'a>) {
        if self.depth >= DEEPEST {
            self.lost = true;
            return;
        }
        self.depth += 1;
        walk::walk_expression(self, expression);
        self.depth -= 1;
    }

    fn visit_statement(&mut self, statement: &Statement<'a>) {
        if self.depth >= DEEPEST {
            self.lost = true;
            return;
        }
        self.depth += 1;
        walk::walk_statement(self, statement);
        self.depth -= 1;
    }

    fn visit_jsx_element(&mut self, element: &JSXElement<'a>) {
        let opening = &element.opening_element;
        let name = match &opening.name {
            JSXElementName::Identifier(id) => id.name.to_string(),
            JSXElementName::IdentifierReference(id) => id.name.to_string(),
            other => self
                .source
                .get(range(other.span()))
                .unwrap_or_default()
                .to_owned(),
        };
        let name_end = opening
            .type_arguments
            .as_ref()
            .map_or_else(|| opening.name.span().end, |types| types.span.end);
        let mut tag = Tag {
            name,
            span: range(opening.span),
            name_end: name_end as usize,
            attrs: Vec::new(),
            open_ended: false,
            conditional: false,
            text: Text::default(),
            parent: self.parents.last().copied(),
            close: element
                .closing_element
                .as_ref()
                .map(|closing| closing.span.start as usize),
        };
        self.attributes(opening, &mut tag);
        self.text(element, &mut tag.text);
        self.parents.push(self.tags.len());
        self.tags.push(tag);
        walk::walk_jsx_element(self, element);
        _ = self.parents.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, scan};

    #[test]
    fn elements_attributes_and_text() {
        let source = "export const A = <T,>({ x }: { x: T }) => (\n  <a className=\"nav\" target={\"_blank\"} href={x} onClick={() => 1 < 2} {...x}>\n    Read &amp; <b>go</b> {\"now\"}\n  </a>\n);\n";
        let tags = scan("a.tsx", source);
        assert_eq!(tags.len(), 2, "{tags:?}");
        let link = &tags[0];
        assert_eq!(
            link.attr("class").unwrap().value,
            Value::Static("nav".to_owned())
        );
        assert_eq!(
            link.attr("target").unwrap().value,
            Value::Static("_blank".to_owned())
        );
        assert_eq!(link.attr("href").unwrap().value, Value::Dynamic, "dynamic");
        assert_eq!(link.attrs.len(), 3, "handlers are left out");
        assert!(link.open_ended, "spread");
        assert_eq!(link.text.fixed, "Read & go now", "text");
        assert_eq!(tags[1].parent, Some(0), "parent");
    }

    #[test]
    fn broken_files_are_left_alone() {
        assert!(scan("a.jsx", "const a = <img").is_empty(), "scan");
    }
}
