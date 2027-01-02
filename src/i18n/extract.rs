use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::config::KeyStyle;
use super::formats::Message;
use super::notation::{CLOSE, Notation, OPEN, decoded, encoded};
use super::template::{Attribute, Kind, Tag, Token, tokens};
use crate::keep::Change;
use crate::style::plural;
use crate::write::Fix;

pub(crate) const DEFAULT_ATTRIBUTES: &[&str] = &[
    "alt",
    "title",
    "placeholder",
    "aria-label",
    "aria-description",
    "aria-placeholder",
    "aria-roledescription",
    "aria-valuetext",
    "label",
    "summary",
];

const SKIPPED_ELEMENTS: &[&str] = &[
    "script",
    "style",
    "code",
    "pre",
    "kbd",
    "samp",
    "var",
    "Trans",
    "FormattedMessage",
    "FormattedHTMLMessage",
    "T",
    "Plural",
    "Select",
    "SelectOrdinal",
    "i18n-t",
    "Translation",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Syntax {
    Jsx,
    Vue,
    Svelte,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Candidate {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) message: String,
    pub(crate) marked: String,
    pub(crate) args: Vec<(String, String)>,
    pub(crate) attribute: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Bound {
    Namespace(String),
    AtRuntime,
    SomethingElse,
}

#[derive(Debug, Clone)]
struct Translator {
    start: u32,
    end: u32,
    bound: Bound,
}

fn translator_at(translators: &[Translator], at: usize) -> Option<&Translator> {
    let at = u32::try_from(at).unwrap_or(u32::MAX);
    translators
        .iter()
        .filter(|t| t.start <= at && at < t.end)
        .min_by_key(|t| t.end - t.start)
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Finding {
    pub(crate) path: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) text: String,
    pub(crate) key: String,
    pub(crate) attribute: Option<String>,
    pub(crate) replacement: String,
    #[serde(skip)]
    pub(crate) start: usize,
    #[serde(skip)]
    pub(crate) end: usize,
    pub(crate) reused: bool,
}

pub(crate) fn syntax_of(path: &Path) -> Option<Syntax> {
    match path.extension()?.to_str()? {
        "jsx" | "tsx" => Some(Syntax::Jsx),
        "vue" => Some(Syntax::Vue),
        "svelte" => Some(Syntax::Svelte),
        _ => None,
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn translatable(text: &str, ignore: &[regex::Regex]) -> bool {
    let trimmed = text.trim();
    let shown = decoded(trimmed);
    let is_ignored = |re: &regex::Regex| re.is_match(trimmed) || re.is_match(&shown);
    if trimmed.is_empty() || ignore.iter().any(is_ignored) {
        return false;
    }
    let letters = shown.chars().filter(|c| c.is_alphabetic()).count();
    if letters == 0 {
        return false;
    }
    let entity_only = trimmed
        .split_whitespace()
        .all(|w| w.starts_with('&') && w.ends_with(';'));
    let looks_like_code = trimmed.contains("=>")
        || trimmed.starts_with("http")
        || (trimmed.contains('_') && !trimmed.contains(' '))
        || (trimmed.contains('.')
            && !trimmed.contains(' ')
            && trimmed.chars().any(|c| c.is_ascii_lowercase())
            && !trimmed.ends_with('.'));
    !entity_only && !looks_like_code
}

#[derive(Debug)]
enum Piece {
    Text(usize, usize),
    Arg(String, String, usize, usize),
    Literal(String),
}

impl Piece {
    const fn place(&self) -> Option<(usize, usize)> {
        match self {
            Self::Text(start, end) | Self::Arg(_, _, start, end) => Some((*start, *end)),
            Self::Literal(_) => None,
        }
    }
}

const BLANKS: [char; 4] = [' ', '\t', '\r', '\n'];

fn without_outer_literals<'p>(source: &str, pieces: &'p [Piece]) -> &'p [Piece] {
    let is_kept = |piece: &Piece| match piece {
        Piece::Text(start, end) => source
            .get(*start..*end)
            .is_some_and(|text| !text.trim().is_empty()),
        Piece::Arg(..) => true,
        Piece::Literal(_) => false,
    };
    let first = pieces.iter().position(is_kept).unwrap_or_default();
    let last = pieces.iter().rposition(is_kept).unwrap_or_default();
    pieces.get(first..=last).unwrap_or_default()
}

fn arg_name(expression: &str) -> Option<String> {
    let expression = expression.trim();
    let valid = !expression.is_empty()
        && expression.split('.').all(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
                && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        });
    valid.then(|| {
        expression
            .rsplit('.')
            .next()
            .unwrap_or(expression)
            .trim_start_matches('$')
            .to_owned()
    })
}

fn finish_run(
    source: &str,
    run: &mut Vec<Piece>,
    out: &mut Vec<Candidate>,
    ignore: &[regex::Regex],
) {
    let pieces = std::mem::take(run);
    let has_text = pieces.iter().any(|p| matches!(p, Piece::Text(s, e) if source.get(*s..*e).is_some_and(|t| translatable(t, ignore))));
    if !has_text {
        return;
    }
    let mut marked = String::new();
    let mut args: Vec<(String, String)> = Vec::new();
    let pieces = without_outer_literals(source, &pieces);
    let mut is_after_a_literal = false;
    for piece in pieces {
        let follows_a_literal = is_after_a_literal;
        is_after_a_literal = matches!(piece, Piece::Literal(_));
        match piece {
            Piece::Text(s, e) => {
                let text = source.get(*s..*e).unwrap_or("");
                let inner = text.trim_start_matches(BLANKS);
                let breaks = text.strip_suffix(inner).is_some_and(|b| b.contains('\n'));
                let is_cut = follows_a_literal && breaks;
                marked.push_str(if is_cut { inner } else { text });
            }
            Piece::Literal(text) => {
                let inner = marked.trim_end_matches(BLANKS);
                if marked.strip_prefix(inner).is_some_and(|b| b.contains('\n')) {
                    marked.truncate(inner.len());
                }
                marked.push_str(&encoded(text));
            }
            Piece::Arg(name, expression, _, _) => {
                let mut unique = name.clone();
                let mut n = 2;
                while args.iter().any(|(a, e)| *a == unique && e != expression) {
                    unique = format!("{name}{n}");
                    n += 1;
                }
                if !args.iter().any(|(a, _)| *a == unique) {
                    args.push((unique.clone(), expression.clone()));
                }
                marked.push(OPEN);
                marked.push_str(&unique);
                marked.push(CLOSE);
            }
        }
    }
    let marked = decoded(&collapse(&marked)).into_owned();
    let mut start = pieces
        .first()
        .and_then(Piece::place)
        .map_or(0, |(at, _)| at);
    let mut end = pieces.last().and_then(Piece::place).map_or(0, |(_, at)| at);
    while source
        .get(start..end)
        .is_some_and(|t| t.starts_with(char::is_whitespace))
    {
        start += source
            .get(start..)
            .and_then(|t| t.chars().next())
            .map_or(1, char::len_utf8);
    }
    while source
        .get(start..end)
        .is_some_and(|t| t.ends_with(char::is_whitespace))
    {
        end -= source
            .get(..end)
            .and_then(|t| t.chars().next_back())
            .map_or(1, char::len_utf8);
    }
    out.push(Candidate {
        start,
        end,
        message: Notation::Single.spelled(&marked),
        marked,
        args,
        attribute: None,
    });
}

#[cfg(feature = "js")]
mod jsx {
    use oxc_allocator::Allocator;
    use oxc_ast::AstKind;
    use oxc_ast::ast::{
        BindingPattern, Expression, JSXAttributeItem, JSXAttributeName, JSXAttributeValue,
        JSXChild, JSXElement, JSXExpression, JSXFragment, PropertyKey, VariableDeclarator,
    };
    use oxc_ast_visit::{Visit, walk};
    use oxc_parser::Parser;
    use oxc_semantic::{AstNodes, Reference, Semantic, SemanticBuilder, SymbolId};
    use oxc_span::{GetSpan, SourceType};

    use crate::i18n::ast::{factory_call, namespace_of, why_too_deep};

    use super::{Bound, Candidate, Piece, SKIPPED_ELEMENTS, finish_run, translatable};

    fn ends_a_text(c: char) -> bool {
        c.is_alphabetic() || matches!(c, super::OPEN | super::CLOSE)
    }

    struct Collector<'s> {
        source: &'s str,
        attributes: &'s [String],
        ignore: &'s [regex::Regex],
        out: Vec<Candidate>,
    }

    impl Collector<'_> {
        fn slice(&self, span: oxc_span::Span) -> &str {
            self.source
                .get(span.start as usize..span.end as usize)
                .unwrap_or("")
        }

        fn children(&mut self, children: &[JSXChild<'_>]) {
            let mut run = Vec::new();
            for child in children {
                match child {
                    JSXChild::Text(text) => run.push(Piece::Text(
                        text.span.start as usize,
                        text.span.end as usize,
                    )),
                    JSXChild::ExpressionContainer(container) => match &container.expression {
                        JSXExpression::StringLiteral(literal) => match literal.value.as_str() {
                            Some(text) if !text.chars().any(ends_a_text) => {
                                run.push(Piece::Literal(text.to_owned()));
                            }
                            _ => finish_run(self.source, &mut run, &mut self.out, self.ignore),
                        },
                        JSXExpression::EmptyExpression(_) => {}
                        expression => {
                            let span = container.span;
                            let text = self.slice(expression.span()).to_owned();
                            match super::arg_name(&text) {
                                Some(name) => run.push(Piece::Arg(
                                    name,
                                    text,
                                    span.start as usize,
                                    span.end as usize,
                                )),
                                None => {
                                    finish_run(self.source, &mut run, &mut self.out, self.ignore);
                                }
                            }
                        }
                    },
                    JSXChild::Element(_) | JSXChild::Fragment(_) | JSXChild::Spread(_) => {
                        finish_run(self.source, &mut run, &mut self.out, self.ignore);
                    }
                }
            }
            finish_run(self.source, &mut run, &mut self.out, self.ignore);
        }
    }

    impl<'a> Visit<'a> for Collector<'_> {
        fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
            let name = self.slice(it.opening_element.name.span()).to_owned();
            if SKIPPED_ELEMENTS.contains(&name.as_str()) {
                return;
            }
            for item in &it.opening_element.attributes {
                let JSXAttributeItem::Attribute(attribute) = item else {
                    continue;
                };
                let attr_name = match &attribute.name {
                    JSXAttributeName::Identifier(id) => id.name.to_string(),
                    JSXAttributeName::NamespacedName(_) => continue,
                };
                if !self.attributes.contains(&attr_name) {
                    continue;
                }
                if let Some(JSXAttributeValue::StringLiteral(literal)) = &attribute.value
                    && let quoted = self.slice(literal.span)
                    && let Some(value) = quoted.get(1..quoted.len().saturating_sub(1))
                    && translatable(value, self.ignore)
                {
                    let text = super::decoded(&super::collapse(value)).into_owned();
                    self.out.push(Candidate {
                        start: literal.span.start as usize,
                        end: literal.span.end as usize,
                        message: text.clone(),
                        marked: text,
                        args: Vec::new(),
                        attribute: Some(attr_name),
                    });
                }
            }
            self.children(&it.children);
            walk::walk_jsx_element(self, it);
        }

        fn visit_jsx_fragment(&mut self, it: &JSXFragment<'a>) {
            self.children(&it.children);
            walk::walk_jsx_fragment(self, it);
        }
    }

    const METHODS: &[&str] = &["rich", "markup", "raw", "has"];

    const TRANSLATORS: &[&str] = &["t", "$t", "translate"];

    enum Use {
        Translates,
        IsAnotherValue,
        Unknown,
    }

    fn use_of(reference: &Reference, nodes: &AstNodes<'_>) -> Use {
        let id = reference.node_id();
        let span = nodes.kind(id).span();
        match nodes.parent_kind(id) {
            AstKind::CallExpression(call) if call.callee.span() == span => Use::Translates,
            AstKind::StaticMemberExpression(member) if member.object.span() == span => {
                match member.property.name.as_str() {
                    name if METHODS.contains(&name) => Use::Translates,
                    "bind" | "call" | "apply" => Use::Unknown,
                    _ => Use::IsAnotherValue,
                }
            }
            AstKind::ComputedMemberExpression(member) if member.object.span() == span => {
                Use::IsAnotherValue
            }
            _ => Use::Unknown,
        }
    }

    fn property_bound_to<'p>(pattern: &'p BindingPattern<'_>, name: &str) -> Option<&'p str> {
        let BindingPattern::ObjectPattern(object) = pattern else {
            return None;
        };
        let property = object.properties.iter().find(|property| {
            let id = property.value.get_binding_identifier();
            id.is_some_and(|id| id.name == name)
        })?;
        match &property.key {
            PropertyKey::StaticIdentifier(key) => Some(key.name.as_str()),
            _ => None,
        }
    }

    fn may_be_a_function(declarator: &VariableDeclarator<'_>, name: &str) -> bool {
        let Some(init) = &declarator.init else {
            return false;
        };
        let key = property_bound_to(&declarator.id, name);
        let is_named_so = |name: &str| TRANSLATORS.contains(&name);
        match init.get_inner_expression() {
            Expression::CallExpression(_)
            | Expression::AwaitExpression(_)
            | Expression::ArrowFunctionExpression(_)
            | Expression::FunctionExpression(_)
            | Expression::LogicalExpression(_)
            | Expression::ConditionalExpression(_) => true,
            Expression::StaticMemberExpression(_) if key.is_some_and(is_named_so) => true,
            Expression::StaticMemberExpression(member) => {
                is_named_so(member.property.name.as_str())
            }
            Expression::Identifier(_) => match &declarator.id {
                BindingPattern::BindingIdentifier(_) => true,
                _ => key.is_some_and(is_named_so),
            },
            _ => false,
        }
    }

    fn namespace_bound_to(declarator: &VariableDeclarator<'_>, name: &str) -> Option<Bound> {
        let (call, factory) = declarator.init.as_ref().and_then(factory_call)?;
        let is_the_translator = match &declarator.id {
            BindingPattern::BindingIdentifier(_) => true,
            pattern => property_bound_to(pattern, name) == Some("t"),
        };
        is_the_translator.then(|| match namespace_of(call, &factory) {
            (_, true) => Bound::AtRuntime,
            (namespace, false) => Bound::Namespace(namespace),
        })
    }

    fn bound_to(semantic: &Semantic<'_>, source: &str, symbol: SymbolId) -> Option<Bound> {
        let (scoping, nodes) = (semantic.scoping(), semantic.nodes());
        let flags = scoping.symbol_flags(symbol);
        if !flags.is_value() && !flags.is_import() && !flags.is_catch_variable() {
            return None;
        }
        let name = scoping.symbol_name(symbol);
        let declared = nodes.kind(scoping.symbol_declaration(symbol));
        if let AstKind::VariableDeclarator(declarator) = declared
            && let Some(bound) = namespace_bound_to(declarator, name)
        {
            return Some(bound);
        }
        let mut is_another_value = false;
        for reference in scoping.get_resolved_references(symbol) {
            match use_of(reference, nodes) {
                Use::Translates => return Some(Bound::Namespace(String::new())),
                Use::IsAnotherValue => is_another_value = true,
                Use::Unknown => {}
            }
        }
        let may_translate = match declared {
            AstKind::VariableDeclarator(declarator) => may_be_a_function(declarator, name),
            AstKind::FormalParameter(parameter) => {
                let annotated = parameter.type_annotation.as_ref().map(|a| a.span);
                let annotated =
                    annotated.and_then(|span| source.get(span.start as usize..span.end as usize));
                property_bound_to(&parameter.pattern, name)
                    .is_some_and(|key| TRANSLATORS.contains(&key))
                    || matches!(parameter.pattern, BindingPattern::BindingIdentifier(_))
                        && annotated
                            .is_some_and(|a| a.contains("TFunction") || a.contains("ranslat"))
            }
            AstKind::Function(_)
            | AstKind::ImportSpecifier(_)
            | AstKind::ImportDefaultSpecifier(_) => true,
            _ => false,
        };
        Some(if may_translate && !is_another_value {
            Bound::Namespace(String::new())
        } else {
            Bound::SomethingElse
        })
    }

    pub(super) fn translators(
        path: &std::path::Path,
        source: &str,
        function: &str,
    ) -> Vec<super::Translator> {
        crate::deadcode::with_room(source, || translators_of(path, source, function))
    }

    fn translators_of(
        path: &std::path::Path,
        source: &str,
        function: &str,
    ) -> Vec<super::Translator> {
        let allocator = Allocator::default();
        let source_type = oxc_linter::loader::source_type(path).unwrap_or_default();
        if why_too_deep(source, source_type).is_some() {
            return Vec::new();
        }
        let parsed = Parser::new(&allocator, source, source_type).parse();
        let built = SemanticBuilder::new()
            .with_build_nodes(true)
            .build(&parsed.program);
        let semantic = built.semantic;
        let (scoping, nodes) = (semantic.scoping(), semantic.nodes());
        scoping
            .symbol_ids()
            .filter(|symbol| scoping.symbol_name(*symbol) == function)
            .filter_map(|symbol| {
                let bound = bound_to(&semantic, source, symbol)?;
                let scope = scoping.symbol_scope_id(symbol);
                let (start, end) = if scope == scoping.root_scope_id() {
                    (0, u32::MAX)
                } else {
                    let span = nodes.kind(scoping.get_node_id(scope)).span();
                    (span.start, span.end)
                };
                Some(super::Translator { start, end, bound })
            })
            .collect()
    }

    fn errors(source: &str, source_type: SourceType) -> Option<usize> {
        if why_too_deep(source, source_type).is_some() {
            return None;
        }
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, source, source_type).parse();
        (!parsed.fatal_error).then_some(parsed.diagnostics.len())
    }

    pub(super) fn parses(code: &str) -> bool {
        crate::deadcode::with_room(code, || errors(code, SourceType::ts())) == Some(0)
    }

    pub(super) fn is_still_whole(path: &std::path::Path, before: &str, after: &str) -> bool {
        let source_type = oxc_linter::loader::source_type(path).unwrap_or_default();
        let count =
            |source: &str| crate::deadcode::with_room(source, || errors(source, source_type));
        count(after).is_some_and(|after| count(before).is_none_or(|before| after <= before))
    }

    pub(super) fn collect(
        path: &std::path::Path,
        source: &str,
        attributes: &[String],
        ignore: &[regex::Regex],
    ) -> anyhow::Result<Vec<Candidate>> {
        crate::deadcode::with_room(source, || candidates(path, source, attributes, ignore))
    }

    fn candidates(
        path: &std::path::Path,
        source: &str,
        attributes: &[String],
        ignore: &[regex::Regex],
    ) -> anyhow::Result<Vec<Candidate>> {
        let allocator = Allocator::default();
        let source_type = oxc_linter::loader::source_type(path).unwrap_or_default();
        if let Some(reason) = why_too_deep(source, source_type) {
            anyhow::bail!("{} is {reason}", path.display());
        }
        let parsed = Parser::new(&allocator, source, source_type).parse();
        if !parsed.diagnostics.is_empty() && parsed.program.body.is_empty() {
            anyhow::bail!("cannot parse {}", path.display());
        }
        let mut collector = Collector {
            source,
            attributes,
            ignore,
            out: Vec::new(),
        };
        collector.visit_program(&parsed.program);
        Ok(collector.out)
    }
}

#[cfg(not(feature = "js"))]
mod jsx {
    pub(super) const fn translators(
        _: &std::path::Path,
        _: &str,
        _: &str,
    ) -> Vec<super::Translator> {
        Vec::new()
    }

    pub(super) const fn parses(_: &str) -> bool {
        true
    }

    pub(super) const fn is_still_whole(_: &std::path::Path, _: &str, _: &str) -> bool {
        true
    }

    pub(super) fn collect(
        path: &std::path::Path,
        _: &str,
        _: &[String],
        _: &[regex::Regex],
    ) -> anyhow::Result<Vec<super::Candidate>> {
        anyhow::bail!(
            "{} needs the JS parser, which this build of rasp leaves out",
            path.display()
        )
    }
}

struct Markup<'a> {
    source: &'a str,
    syntax: Syntax,
    attributes: &'a [String],
    ignore: &'a [regex::Regex],
}

impl Markup<'_> {
    fn candidates(&self, tokens: &[Token<'_>]) -> Vec<Candidate> {
        let mut out = Vec::new();
        let mut run: Vec<Piece> = Vec::new();
        let mut left_out: Option<usize> = None;
        for token in tokens {
            if left_out.is_some_and(|depth| token.depth > depth) {
                continue;
            }
            left_out = None;
            match &token.kind {
                Kind::Text => run.push(Piece::Text(token.start, token.end)),
                Kind::Expression => match self.argument(token) {
                    Some(argument) => run.push(argument),
                    None => finish_run(self.source, &mut run, &mut out, self.ignore),
                },
                Kind::Open(tag) => {
                    finish_run(self.source, &mut run, &mut out, self.ignore);
                    let is_plain = self.syntax == Syntax::Vue
                        && tag.attributes.iter().any(|a| a.name == "v-pre");
                    if !is_plain {
                        self.attributes_of(tag, &mut out);
                    }
                    if tag.has_content && (is_plain || SKIPPED_ELEMENTS.contains(&tag.name)) {
                        left_out = Some(token.depth);
                    }
                }
                Kind::Close | Kind::Comment | Kind::Raw | Kind::Block => {
                    finish_run(self.source, &mut run, &mut out, self.ignore);
                }
            }
        }
        finish_run(self.source, &mut run, &mut out, self.ignore);
        out
    }

    fn argument(&self, token: &Token<'_>) -> Option<Piece> {
        let braces = if self.syntax == Syntax::Vue { 2 } else { 1 };
        let inner = self
            .source
            .get(token.start + braces..token.end - braces)?
            .trim();
        let name = arg_name(inner)?;
        Some(Piece::Arg(name, inner.to_owned(), token.start, token.end))
    }

    fn attributes_of(&self, tag: &Tag<'_>, out: &mut Vec<Candidate>) {
        for attribute in &tag.attributes {
            let Some(value) = attribute.text else {
                continue;
            };
            let is_bound_too = || {
                let bound = |other: &Attribute<'_>| {
                    other
                        .name
                        .strip_prefix("v-bind:")
                        .or_else(|| other.name.strip_prefix(':'))
                        == Some(attribute.name)
                };
                self.syntax == Syntax::Vue && tag.attributes.iter().any(bound)
            };
            if attribute.name.contains(':')
                || !self.attributes.iter().any(|a| a == attribute.name)
                || !translatable(value, self.ignore)
                || is_bound_too()
            {
                continue;
            }
            let text = decoded(&collapse(value)).into_owned();
            out.push(Candidate {
                start: attribute.start,
                end: attribute.end,
                message: text.clone(),
                marked: text,
                args: Vec::new(),
                attribute: Some(attribute.name.to_owned()),
            });
        }
    }
}

fn markup(markup: &Markup<'_>) -> Result<Vec<Candidate>, String> {
    let tokens = tokens(markup.source, markup.syntax)?;
    let found = markup.candidates(&tokens);
    if !found.is_empty() && markup.syntax == Syntax::Svelte {
        let unread = code_places(&tokens).find(|(start, end)| {
            let code = markup.source.get(start + 1..end - 1);
            !code.is_some_and(is_svelte_code)
        });
        if let Some((start, _)) = unread {
            return Err(format!(
                "the expression in line {} does not parse, so its template cannot be read",
                super::formats::line_at(markup.source, start)
            ));
        }
    }
    Ok(found)
}

fn code_places<'t>(tokens: &'t [Token<'_>]) -> impl Iterator<Item = (usize, usize)> + 't {
    tokens.iter().flat_map(|token| {
        let own = matches!(token.kind, Kind::Block | Kind::Expression);
        let attributes: &[Attribute<'_>] = match &token.kind {
            Kind::Open(tag) => &tag.attributes,
            _ => &[],
        };
        own.then_some((token.start, token.end))
            .into_iter()
            .chain(attributes.iter().flat_map(|a| a.code.iter().copied()))
    })
}

fn is_svelte_code(code: &str) -> bool {
    let code = code.trim();
    if let Some(declared) = code.strip_prefix('@').filter(|c| c.starts_with("const ")) {
        return jsx::parses(declared);
    }
    if ["const ", "let "].iter().any(|word| code.starts_with(word)) {
        return jsx::parses(code);
    }
    let before = [
        "#if ",
        "#key ",
        ":else if ",
        "@html ",
        "@render ",
        "@attach ",
        "...",
    ];
    let expression = before.iter().find_map(|word| code.strip_prefix(word));
    let is_a_comment = code.starts_with("//") || code.starts_with("/*");
    if expression.is_none() && code.starts_with(['#', ':', '@', '/']) && !is_a_comment {
        return true;
    }
    jsx::parses(&format!("({}\n);", expression.unwrap_or(code)))
}

pub(crate) fn collect(
    path: &Path,
    source: &str,
    attributes: &[String],
    ignore: &[regex::Regex],
) -> Result<Vec<Candidate>> {
    let mut found = match syntax_of(path) {
        Some(Syntax::Jsx) => jsx::collect(path, source, attributes, ignore)?,
        Some(syntax) => markup(&Markup {
            source,
            syntax,
            attributes,
            ignore,
        })
        .map_err(anyhow::Error::msg)?,
        None => Vec::new(),
    };
    found.sort_by_key(|c| c.start);
    Ok(found)
}

fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            c if c.is_alphanumeric() => current.extend(c.to_lowercase()),
            '\'' | '\u{2019}' => {}
            _ => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
        }
        if out.len() >= 5 {
            break;
        }
    }
    if !current.is_empty() && out.len() < 5 {
        out.push(current);
    }
    out.retain(|w| w.chars().all(|c| c.is_ascii_alphanumeric()));
    if out.is_empty() {
        out.push("text".to_owned());
    }
    out
}

pub(crate) fn scope_of(rel: &str) -> Vec<String> {
    let path = Path::new(rel);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("app");
    let stem = stem.split('.').next().unwrap_or(stem);
    let generic = [
        "index", "page", "layout", "+page", "+layout", "App", "default", "route", "template",
    ];
    let name = if generic.contains(&stem) {
        path.parent()
            .and_then(|p| {
                p.components()
                    .rev()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .find(|c| {
                        !c.starts_with('(')
                            && !c.starts_with('[')
                            && c != "app"
                            && c != "src"
                            && c != "pages"
                            && c != "routes"
                    })
            })
            .unwrap_or_else(|| "app".to_owned())
    } else {
        stem.trim_start_matches('+').to_owned()
    };
    let mut parts = Vec::new();
    let mut current = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        if c.is_alphanumeric() {
            current.extend(c.to_lowercase());
        } else if !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    if parts.is_empty() {
        parts.push("app".to_owned());
    }
    parts
}

fn literal(syntax: Syntax, key: &str) -> String {
    let is_vue = syntax == Syntax::Vue;
    let quote = if is_vue { '\'' } else { '"' };
    let mut out = String::from(quote);
    let mut chars = key.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied().unwrap_or(' ');
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => out.extend(['\\', c]),
            '"' if is_vue => out.push_str("\\u0022"),
            '&' if is_vue && (next.is_ascii_alphanumeric() || next == '#') => {
                out.push_str("\\u0026");
            }
            '}' if is_vue && next == '}' => out.push_str("\\u007d"),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

pub(crate) fn call(
    syntax: Syntax,
    function: Option<&str>,
    key: &str,
    args: &[(String, String)],
) -> String {
    let function = function.unwrap_or(match syntax {
        Syntax::Jsx => "t",
        Syntax::Vue => "$t",
        Syntax::Svelte => "$_",
    });
    let key = literal(syntax, key);
    let values = args
        .iter()
        .map(|(name, expression)| {
            if name == expression {
                name.clone()
            } else {
                format!("{name}: {expression}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    if args.is_empty() {
        format!("{function}({key})")
    } else if syntax == Syntax::Svelte {
        format!("{function}({key}, {{ values: {{ {values} }} }})")
    } else {
        format!("{function}({key}, {{ {values} }})")
    }
}

fn replacement(syntax: Syntax, candidate: &Candidate, call: &str) -> String {
    match (&candidate.attribute, syntax) {
        (None, Syntax::Vue) => format!("{{{{ {call} }}}}"),
        (None, _) | (Some(_), Syntax::Jsx) => format!("{{{call}}}"),
        (Some(name), Syntax::Vue) => format!(":{name}=\"{call}\""),
        (Some(name), Syntax::Svelte) => format!("{name}={{{call}}}"),
    }
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub(crate) findings: Vec<Finding>,
    pub(crate) additions: Vec<(String, Message)>,
    pub(crate) files: BTreeMap<PathBuf, Vec<usize>>,
    pub(crate) digests: BTreeMap<PathBuf, u128>,
    pub(crate) by_hand: Vec<String>,
    pub(crate) unread: Vec<String>,
    pub(crate) has_left: bool,
}

pub(crate) struct Options<'a> {
    pub(crate) attributes: Vec<String>,
    pub(crate) ignore: Vec<regex::Regex>,
    pub(crate) style: KeyStyle,
    pub(crate) separator: &'a str,
    pub(crate) function: Option<&'a str>,
    pub(crate) writes: bool,
    pub(crate) notation: Notation,
}

fn read(path: &Path, rel: &str) -> Result<String> {
    rasp_write::read_to_string(path).with_context(|| format!("cannot read {rel}"))
}

struct Planner<'a> {
    options: &'a Options<'a>,
    by_text: HashMap<String, String>,
    taken: HashMap<String, String>,
    plan: Plan,
}

struct Source<'a> {
    rel: &'a str,
    text: &'a str,
    syntax: Syntax,
    scope: String,
    translators: Vec<Translator>,
}

pub(crate) fn plan(
    files: &[(PathBuf, String)],
    existing: &BTreeMap<String, String>,
    options: &Options<'_>,
) -> Result<Plan> {
    let copies = || existing.iter().map(|(k, v)| (k.clone(), v.clone()));
    let mut planner = Planner {
        options,
        by_text: copies().map(|(k, v)| (v, k)).collect(),
        taken: copies().collect(),
        plan: Plan {
            findings: Vec::new(),
            additions: Vec::new(),
            files: BTreeMap::new(),
            digests: BTreeMap::new(),
            by_hand: Vec::new(),
            unread: Vec::new(),
            has_left: false,
        },
    };
    for (path, rel) in files {
        if let Some(syntax) = syntax_of(path) {
            planner.file(path, rel, syntax)?;
        }
    }
    Ok(planner.plan)
}

impl Planner<'_> {
    fn file(&mut self, path: &Path, rel: &str, syntax: Syntax) -> Result<()> {
        let options = self.options;
        let text = read(path, rel)?;
        let digest = crate::cache::content(text.as_bytes());
        _ = self.plan.digests.insert(path.to_path_buf(), digest);
        let candidates = match collect(path, &text, &options.attributes, &options.ignore) {
            Ok(found) => found,
            Err(error) => {
                self.plan.unread.push(format!("{rel}: {error:#}"));
                return Ok(());
            }
        };
        if candidates.is_empty() {
            return Ok(());
        }
        if options.writes && crate::keep::leaves_alone(path, &text, Change::Content) {
            self.plan.has_left = true;
            return Ok(());
        }
        let translators = if syntax == Syntax::Jsx {
            jsx::translators(path, &text, self.function())
        } else {
            Vec::new()
        };
        let source = Source {
            rel,
            text: &text,
            syntax,
            scope: options.style.render(&scope_of(rel)),
            translators,
        };
        let (findings, additions) = (self.plan.findings.len(), self.plan.additions.len());
        for candidate in &candidates {
            self.candidate(&source, candidate);
        }
        let edits = self.plan.findings.get(findings..).unwrap_or_default();
        if edits.is_empty() {
            return Ok(());
        }
        let count = edits.len();
        if is_still_whole(path, syntax, &text, edits) {
            let places = (findings..findings + count).collect();
            drop(self.plan.files.insert(path.to_path_buf(), places));
            return Ok(());
        }
        self.plan.findings.truncate(findings);
        self.forget(additions);
        self.plan.by_hand.push(format!(
            "{rel}: the file would no longer parse, so extract its {} by hand",
            plural(count, "string")
        ));
        Ok(())
    }

    fn function(&self) -> &str {
        self.options.function.unwrap_or("t")
    }

    fn forget(&mut self, from: usize) {
        for (key, message) in self.plan.additions.drain(from..) {
            drop(self.taken.remove(&key));
            if let Message::Text(text) = message
                && self.by_text.get(&text) == Some(&key)
            {
                drop(self.by_text.remove(&text));
            }
        }
    }

    fn candidate(&mut self, source: &Source<'_>, candidate: &Candidate) {
        let options = self.options;
        let (rel, function) = (source.rel, self.function());
        let line = super::formats::line_at(source.text, candidate.start);
        let why = match translator_at(&source.translators, candidate.start).map(|t| &t.bound) {
            Some(Bound::AtRuntime) => "is bound to a namespace built at runtime",
            Some(Bound::SomethingElse) => "is not the translation function here",
            _ => "",
        };
        if !why.is_empty() {
            let message = &candidate.message;
            let note = format!("{rel}:{line}: {function} {why}, so extract `{message}` by hand");
            self.plan.by_hand.push(note);
            return;
        }
        let namespace = match translator_at(&source.translators, candidate.start) {
            Some(Translator {
                bound: Bound::Namespace(namespace),
                ..
            }) if !namespace.is_empty() => Some(format!("{namespace}{}", options.separator)),
            _ => None,
        };
        let message = options.notation.spelled(&candidate.marked);
        let (key, reused) = match self.key_for(source, candidate, namespace.as_deref(), &message) {
            Ok(found) => found,
            Err(why) => {
                self.plan.by_hand.push(format!("{rel}:{line}: {why}"));
                return;
            }
        };
        let relative = namespace
            .as_ref()
            .and_then(|prefix| key.strip_prefix(prefix.as_str()))
            .unwrap_or(&key);
        let call = call(
            source.syntax,
            options.function.filter(|_| source.syntax == Syntax::Jsx),
            relative,
            &candidate.args,
        );
        self.plan.findings.push(Finding {
            path: rel.to_owned(),
            line,
            column: column_at(source.text, candidate.start),
            text: message,
            key,
            attribute: candidate.attribute.clone(),
            replacement: replacement(source.syntax, candidate, &call),
            start: candidate.start,
            end: candidate.end,
            reused,
        });
    }

    fn key_for(
        &mut self,
        source: &Source<'_>,
        candidate: &Candidate,
        namespace: Option<&str>,
        message: &str,
    ) -> Result<(String, bool), String> {
        if let Some(key) = reusable_key(namespace, &self.by_text, &self.taken, message) {
            return Ok((key, true));
        }
        let (style, separator) = (self.options.style, self.options.separator);
        let prefix =
            namespace.map_or_else(|| format!("{}{separator}", source.scope), str::to_owned);
        let base = prefix + &style.render(&words(&candidate.message));
        let key = free_key(&self.taken, &base, separator, message)?;
        drop(self.taken.insert(key.clone(), message.to_owned()));
        _ = self
            .by_text
            .entry(message.to_owned())
            .or_insert_with(|| key.clone());
        let added = (key.clone(), Message::Text(message.to_owned()));
        self.plan.additions.push(added);
        Ok((key, false))
    }
}

type Place = (usize, usize);

fn replaced(source: &str, edits: &[&Finding]) -> Option<(String, Vec<Place>)> {
    let mut text = String::with_capacity(source.len() + edits.len() * 32);
    let mut places = Vec::with_capacity(edits.len());
    let mut from = 0;
    for edit in edits {
        text.push_str(source.get(from..edit.start)?);
        let start = text.len();
        text.push_str(&edit.replacement);
        places.push((start, text.len()));
        from = edit.end;
    }
    text.push_str(source.get(from..)?);
    Some((text, places))
}

fn is_still_whole(path: &Path, syntax: Syntax, before: &str, edits: &[Finding]) -> bool {
    let edits: Vec<&Finding> = edits.iter().collect();
    let Some((after, places)) = replaced(before, &edits) else {
        return false;
    };
    if syntax == Syntax::Jsx {
        return jsx::is_still_whole(path, before, &after);
    }
    let replaced: Vec<Place> = edits.iter().map(|edit| (edit.start, edit.end)).collect();
    let (Ok(old), Ok(new)) = (tokens(before, syntax), tokens(&after, syntax)) else {
        return false;
    };
    let calls: Vec<Place> = new
        .iter()
        .flat_map(|token| calls_in(token, syntax))
        .filter(|(place, _)| places.binary_search(place).is_ok())
        .map(|(_, code)| code)
        .collect();
    let is_a_call = |(start, end): &Place| {
        let code = after.get(*start..*end).unwrap_or_default();
        jsx::parses(&format!("({code}\n);"))
    };
    calls.len() == places.len()
        && calls.iter().all(is_a_call)
        && shape(before, &old, &replaced) == shape(&after, &new, &places)
}

fn calls_in(token: &Token<'_>, syntax: Syntax) -> Vec<(Place, Place)> {
    let braces = if syntax == Syntax::Vue { 2 } else { 1 };
    match &token.kind {
        Kind::Expression => vec![(
            (token.start, token.end),
            (token.start + braces, token.end - braces),
        )],
        Kind::Open(tag) => tag
            .attributes
            .iter()
            .filter_map(|attribute| {
                let code = match (attribute.text, attribute.code.as_slice()) {
                    (None, [(start, end)]) => (start + 1, end - 1),
                    (Some(text), []) => (attribute.end - 1 - text.len(), attribute.end - 1),
                    _ => return None,
                };
                Some(((attribute.start, attribute.end), code))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn shape<'s>(source: &'s str, tokens: &[Token<'s>], places: &[Place]) -> Vec<&'s str> {
    const TRANSLATED: &str = "\0";
    let mut parts = Vec::new();
    let mut last = None;
    let mut add = |(start, end): Place, may_change: bool| {
        let at = places.partition_point(|place| place.1 <= start);
        if may_change && places.get(at).is_some_and(|place| place.0 < end) {
            if last != Some(at) {
                parts.push(TRANSLATED);
            }
            last = Some(at);
            return;
        }
        let part = source.get(start..end).unwrap_or_default().trim();
        if !part.is_empty() {
            parts.push(part);
        }
    };
    for token in tokens {
        if let Kind::Open(tag) = &token.kind {
            add((token.start, token.start + 1 + tag.name.len()), false);
            for attribute in &tag.attributes {
                add((attribute.start, attribute.end), true);
            }
        } else {
            let may_change = matches!(token.kind, Kind::Text | Kind::Expression);
            add((token.start, token.end), may_change);
        }
    }
    parts
}

fn column_at(source: &str, at: usize) -> usize {
    let before = source.get(..at).unwrap_or("");
    let line = before.rsplit('\n').next().unwrap_or("");
    line.chars().count() + 1
}

fn reusable_key(
    namespace: Option<&str>,
    by_text: &HashMap<String, String>,
    taken: &HashMap<String, String>,
    message: &str,
) -> Option<String> {
    namespace.map_or_else(
        || by_text.get(message).cloned(),
        |prefix| {
            taken
                .iter()
                .filter(|(key, text)| key.starts_with(prefix) && *text == message)
                .map(|(key, _)| key.clone())
                .min()
        },
    )
}

fn existing_parent(taken: &HashMap<String, String>, key: &str, separator: &str) -> bool {
    taken
        .keys()
        .any(|k| k.starts_with(&format!("{key}{separator}")))
}

fn free_key(
    taken: &HashMap<String, String>,
    base: &str,
    separator: &str,
    message: &str,
) -> Result<String, String> {
    let mut above = base
        .match_indices(separator)
        .filter_map(|(at, _)| base.get(..at));
    if let Some(above) = above.find(|above| taken.contains_key(*above)) {
        return Err(format!(
            "the key `{base}` does not fit below the message `{above}`, so extract `{message}` by hand"
        ));
    }
    let is_free = |key: &String| {
        taken.get(key).is_none_or(|text| text == message) && !existing_parent(taken, key, separator)
    };
    let numbered = (2_u64..).map(|n| format!("{base}{n}"));
    let mut keys = std::iter::once(base.to_owned()).chain(numbered);
    Ok(keys.find(is_free).unwrap_or_else(|| base.to_owned()))
}

pub(crate) fn rewrite(plan: &Plan, files: &[(PathBuf, String)]) -> Result<usize> {
    let mut updates = Vec::new();
    for (path, indexes) in &plan.files {
        let read = rasp_write::read_to_string(path)?;
        if plan.digests.get(path) != Some(&crate::cache::content(read.as_bytes())) {
            bail!(
                "{} changed while rasp was running, so it was left alone; run rasp again",
                path.display()
            );
        }
        let edits: Vec<&Finding> = indexes
            .iter()
            .filter_map(|i| plan.findings.get(*i))
            .collect();
        let (source, _) = replaced(&read, &edits)
            .with_context(|| format!("cannot rewrite {}", path.display()))?;
        updates.push(Fix::new(path, read, source));
    }
    let checked = files
        .iter()
        .map(|(path, _)| path.as_path())
        .filter(|path| syntax_of(path).is_some());
    let wanted = updates.len();
    let unsaved: Vec<_> = crate::engine::overwrite_all(updates, checked, Change::Content)
        .into_iter()
        .filter_map(|(path, written)| {
            let error = written.err()?;
            Some(format!("cannot write {}: {error}", path.display()))
        })
        .collect();
    if !unsaved.is_empty() {
        let saved = plural(wanted - unsaved.len(), "other file");
        bail!("{}\n{saved} rewritten", unsaved.join("\n"));
    }
    Ok(wanted)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        DEFAULT_ATTRIBUTES, Finding, Syntax, call, collect, is_still_whole, scope_of, words,
    };

    fn attrs() -> Vec<String> {
        DEFAULT_ATTRIBUTES.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn vue_and_svelte_templates() {
        let vue = "<template>\n  <div>\n    <h1>Welcome back, {{ user.name }}!</h1>\n    <input placeholder=\"Search docs\" :title=\"x\">\n    <code>npm i</code>\n    {{ count }}\n  </div>\n</template>\n<script>export default {}</script>";
        let found = collect(Path::new("A.vue"), vue, &attrs(), &[]).unwrap();
        let messages: Vec<_> = found.iter().map(|c| c.message.as_str()).collect();
        assert_eq!(
            messages,
            ["Welcome back, {name}!", "Search docs"],
            "{found:?}"
        );
        let svelte = "<script>let n = 1;</script>\n<p>You have {n} items</p>\n{#if n}<img alt=\"Logo\">{/if}";
        let found = collect(Path::new("a.svelte"), svelte, &attrs(), &[]).unwrap();
        let messages: Vec<_> = found.iter().map(|c| c.message.as_str()).collect();
        assert_eq!(messages, ["You have {n} items", "Logo"], "{found:?}");
    }

    #[cfg(feature = "js")]
    #[test]
    fn jsx_text_runs_and_attributes() {
        let src = "export function Login({ user }) {\n  return <form>\n    <h1>Hello {user.name}, welcome</h1>\n    <input placeholder=\"Email address\" type=\"email\" />\n    <code>x</code>\n    <p>{count}</p>\n  </form>;\n}\n";
        let found = collect(Path::new("Login.tsx"), src, &attrs(), &[]).unwrap();
        let messages: Vec<_> = found.iter().map(|c| c.message.as_str()).collect();
        assert_eq!(
            messages,
            ["Hello {name}, welcome", "Email address"],
            "{found:?}"
        );
        let run = found.iter().find(|c| c.attribute.is_none()).unwrap();
        assert_eq!(
            src.get(run.start..run.end),
            Some("Hello {user.name}, welcome"),
            "{run:?}"
        );
    }

    #[test]
    fn keys_and_calls() {
        assert_eq!(
            words("Sign in to {app} now, it's free!"),
            ["sign", "in", "to", "now", "its"],
            "words"
        );
        assert_eq!(scope_of("src/app/(auth)/login/page.tsx"), ["login"], "page");
        assert_eq!(
            scope_of("src/components/UserCard.tsx"),
            ["user", "card"],
            "component"
        );
        assert_eq!(
            call(
                Syntax::Jsx,
                None,
                "a.b",
                &[("name".into(), "user.name".into())]
            ),
            "t(\"a.b\", { name: user.name })",
            "jsx"
        );
        assert_eq!(call(Syntax::Vue, None, "a.b", &[]), "$t('a.b')", "vue");
    }

    #[cfg(feature = "js")]
    #[test]
    fn a_rewrite_that_breaks_a_file_is_refused() {
        let edit = |text: &str, part: &str, replacement: &str| {
            let start = text.find(part).unwrap();
            Finding {
                path: String::new(),
                line: 1,
                column: 1,
                text: String::new(),
                key: String::new(),
                attribute: None,
                replacement: replacement.to_owned(),
                start,
                end: start + part.len(),
                reused: false,
            }
        };
        let svelte = "{#each a as { b }, i (b)}<p title=\"Hi\">Go</p>{/each}";
        let vue = "<script>let a = 'Go'</script><template><p title=\"Hi\">Go</p></template>";
        let jsx = "const A = () => <p title=\"Hi\">Go</p>;";
        for (name, syntax, text, part, replacement, expected) in [
            (
                "a.svelte",
                Syntax::Svelte,
                svelte,
                "Go",
                "{$_(\"a\")}",
                true,
            ),
            ("a.svelte", Syntax::Svelte, svelte, "Go", "{$_(\"a}", false),
            (
                "a.svelte",
                Syntax::Svelte,
                svelte,
                "Go",
                "{$_(\"a\" b)}",
                false,
            ),
            (
                "a.svelte",
                Syntax::Svelte,
                svelte,
                "Go</p>",
                "{$_(\"a\")}",
                false,
            ),
            (
                "a.svelte",
                Syntax::Svelte,
                svelte,
                ", i (b)}",
                "{$_(\"a\")}",
                false,
            ),
            (
                "a.svelte",
                Syntax::Svelte,
                svelte,
                "title=\"Hi\"",
                "title={$_(\"a\")}",
                true,
            ),
            (
                "a.vue",
                Syntax::Vue,
                vue,
                "Go</p>",
                "{{ $t('a') }}</p>",
                false,
            ),
            (
                "a.vue",
                Syntax::Vue,
                vue,
                "title=\"Hi\"",
                ":title=\"$t('a')\"",
                true,
            ),
            (
                "a.vue",
                Syntax::Vue,
                vue,
                "title=\"Hi\"",
                ":title=\"$t(\"a\")\"",
                false,
            ),
            ("a.vue", Syntax::Vue, vue, "Go", "{{ $t('a') }}", false),
            ("a.jsx", Syntax::Jsx, jsx, "Go", "{t(\"a\")}", true),
            ("a.jsx", Syntax::Jsx, jsx, "Go", "{t(\"a)}", false),
        ] {
            let edits = [edit(text, part, replacement)];
            let is_whole = is_still_whole(Path::new(name), syntax, text, &edits);
            assert_eq!(is_whole, expected, "{name}: {part} -> {replacement}");
        }
    }
}
