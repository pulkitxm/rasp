use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::config::KeyStyle;
use super::formats::Message;
use super::notation::{CLOSE, Notation, OPEN, decoded, encoded};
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

#[derive(Debug, Clone)]
pub(crate) struct Translator {
    start: u32,
    end: u32,
    namespace: String,
    dynamic: bool,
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
    use oxc_ast::ast::{
        ArrowFunctionExpression, BindingPattern, Function, JSXAttributeItem, JSXAttributeName,
        JSXAttributeValue, JSXChild, JSXElement, JSXExpression, JSXFragment, PropertyKey,
        VariableDeclarator,
    };
    use oxc_ast_visit::{Visit, walk};
    use oxc_parser::Parser;
    use oxc_semantic::ScopeFlags;
    use oxc_span::GetSpan;

    use crate::i18n::ast::{factory_call, namespace_of, why_too_deep};

    use super::{Candidate, Piece, SKIPPED_ELEMENTS, finish_run, translatable};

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

    struct Bindings<'s> {
        function: &'s str,
        scopes: Vec<(u32, u32)>,
        out: Vec<super::Translator>,
    }

    impl<'a> Visit<'a> for Bindings<'_> {
        fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
            self.scopes.push((it.span.start, it.span.end));
            walk::walk_function(self, it, flags);
            _ = self.scopes.pop();
        }

        fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
            self.scopes.push((it.span.start, it.span.end));
            walk::walk_arrow_function_expression(self, it);
            _ = self.scopes.pop();
        }

        fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
            if let Some((call, factory)) = it.init.as_ref().and_then(factory_call) {
                let bound = match &it.id {
                    BindingPattern::BindingIdentifier(id) => id.name == self.function,
                    BindingPattern::ObjectPattern(object) => object.properties.iter().any(|p| {
                        matches!(&p.key, PropertyKey::StaticIdentifier(k) if k.name == "t")
                            && p.value
                                .get_binding_identifier()
                                .is_some_and(|id| id.name == self.function)
                    }),
                    _ => false,
                };
                if let (true, Some(&(start, end))) = (bound, self.scopes.last()) {
                    let (namespace, dynamic) = namespace_of(call, &factory);
                    self.out.push(super::Translator {
                        start,
                        end,
                        namespace,
                        dynamic,
                    });
                }
            }
            walk::walk_variable_declarator(self, it);
        }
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
        let mut bindings = Bindings {
            function,
            scopes: vec![(0, u32::try_from(source.len()).unwrap_or(u32::MAX))],
            out: Vec::new(),
        };
        bindings.visit_program(&parsed.program);
        bindings.out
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

fn template_region(source: &str, syntax: Syntax) -> Vec<(usize, usize)> {
    match syntax {
        Syntax::Vue => {
            let Some(open) = source.find("<template") else {
                return Vec::new();
            };
            let Some(body) = source
                .get(open..)
                .and_then(|rest| rest.find('>'))
                .map(|i| open + i + 1)
            else {
                return Vec::new();
            };
            source
                .rfind("</template>")
                .filter(|end| *end > body)
                .map_or_else(Vec::new, |end| vec![(body, end)])
        }
        Syntax::Svelte => {
            let mut regions = Vec::new();
            let mut cursor = 0;
            let lower = source.to_ascii_lowercase();
            loop {
                let next = ["<script", "<style"]
                    .iter()
                    .filter_map(|t| {
                        lower
                            .get(cursor..)
                            .and_then(|r| r.find(t))
                            .map(|i| (cursor + i, *t))
                    })
                    .min_by_key(|(i, _)| *i);
                let Some((at, tag)) = next else {
                    regions.push((cursor, source.len()));
                    break;
                };
                regions.push((cursor, at));
                let close = format!("</{}>", tag.trim_start_matches('<'));
                cursor = lower
                    .get(at..)
                    .and_then(|r| r.find(&close))
                    .map_or(source.len(), |i| at + i + close.len());
            }
            regions
        }
        Syntax::Jsx => Vec::new(),
    }
}

fn markup(
    source: &str,
    syntax: Syntax,
    attributes: &[String],
    ignore: &[regex::Regex],
) -> Vec<Candidate> {
    let mut out = Vec::new();
    for (from, to) in template_region(source, syntax) {
        let mut at = from;
        let mut run: Vec<Piece> = Vec::new();
        let bytes = source.as_bytes();
        while at < to {
            let rest = source.get(at..to).unwrap_or("");
            if rest.starts_with("<!--") {
                finish_run(source, &mut run, &mut out, ignore);
                at = rest.find("-->").map_or(to, |i| at + i + 3);
                continue;
            }
            if rest.starts_with('<')
                && rest.get(1..).is_some_and(|r| {
                    r.starts_with(|c: char| c.is_alphabetic() || c == '/' || c == '!')
                })
            {
                finish_run(source, &mut run, &mut out, ignore);
                let end = tag_end(source, at, to);
                let tag = source.get(at..end).unwrap_or("");
                let name: String = tag
                    .trim_start_matches(['<', '/'])
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == ':' || *c == '.')
                    .collect();
                if !tag.starts_with("</") {
                    attributes_of(
                        source,
                        at,
                        end,
                        &Markup {
                            syntax,
                            attributes,
                            ignore,
                        },
                        &mut out,
                    );
                    if SKIPPED_ELEMENTS.contains(&name.as_str()) && !tag.ends_with("/>") {
                        let close = format!("</{name}");
                        at = source
                            .get(end..to)
                            .and_then(|r| r.find(&close))
                            .map_or(to, |i| end + i);
                        continue;
                    }
                }
                at = end;
                continue;
            }
            let (open, close) = if syntax == Syntax::Vue {
                ("{{", "}}")
            } else {
                ("{", "}")
            };
            if rest.starts_with(open) {
                let end = rest.find(close).map_or(to, |i| at + i + close.len());
                let inner = source
                    .get(at + open.len()..end.saturating_sub(close.len()))
                    .unwrap_or("")
                    .trim();
                let block = syntax == Syntax::Svelte && inner.starts_with(['#', ':', '/', '@']);
                match arg_name(inner).filter(|_| !block) {
                    Some(name) => run.push(Piece::Arg(name, inner.to_owned(), at, end)),
                    None => finish_run(source, &mut run, &mut out, ignore),
                }
                at = end;
                continue;
            }
            let next = rest.find(['<', '{']).map_or(to, |i| at + i.max(1));
            if bytes.get(at).is_some() {
                run.push(Piece::Text(at, next));
            }
            at = next;
        }
        finish_run(source, &mut run, &mut out, ignore);
    }
    out
}

fn tag_end(source: &str, start: usize, limit: usize) -> usize {
    let mut quote: Option<char> = None;
    let mut depth = 0_usize;
    for (offset, c) in source.get(start..limit).unwrap_or("").char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '{') => depth += 1,
            (None, '}') => depth = depth.saturating_sub(1),
            (None, '>') if depth == 0 => return start + offset + 1,
            _ => {}
        }
    }
    limit
}

struct Markup<'a> {
    syntax: Syntax,
    attributes: &'a [String],
    ignore: &'a [regex::Regex],
}

static ATTRIBUTE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    super::message::pattern(r#"(?:^|\s)([:@]?[A-Za-z_][\w:.-]*)\s*=\s*("([^"]*)"|'([^']*)')"#)
});

fn attributes_of(
    source: &str,
    start: usize,
    end: usize,
    markup: &Markup<'_>,
    out: &mut Vec<Candidate>,
) {
    let (syntax, attributes, ignore) = (markup.syntax, markup.attributes, markup.ignore);
    let tag = source.get(start..end).unwrap_or("");
    let re = &*ATTRIBUTE;
    for captures in re.captures_iter(tag) {
        let (Some(name), Some(whole)) = (captures.get(1), captures.get(0)) else {
            continue;
        };
        let value = captures
            .get(3)
            .or_else(|| captures.get(4))
            .map_or("", |m| m.as_str());
        if name.as_str().starts_with([':', '@'])
            || name.as_str().contains(':')
            || !attributes.iter().any(|a| a == name.as_str())
        {
            continue;
        }
        if (syntax == Syntax::Svelte && value.contains('{')) || !translatable(value, ignore) {
            continue;
        }
        let attr_start =
            start + whole.start() + (whole.as_str().len() - whole.as_str().trim_start().len());
        let text = decoded(&collapse(value)).into_owned();
        out.push(Candidate {
            start: attr_start,
            end: start + whole.end(),
            message: text.clone(),
            marked: text,
            args: Vec::new(),
            attribute: Some(name.as_str().to_owned()),
        });
    }
}

pub(crate) fn collect(
    path: &Path,
    source: &str,
    attributes: &[String],
    ignore: &[regex::Regex],
) -> Result<Vec<Candidate>> {
    let mut found = match syntax_of(path) {
        Some(Syntax::Jsx) => jsx::collect(path, source, attributes, ignore)?,
        Some(syntax) => markup(source, syntax, attributes, ignore),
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
    let quote = if syntax == Syntax::Vue { '\'' } else { '"' };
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
        format!("{function}({quote}{key}{quote})")
    } else if syntax == Syntax::Svelte {
        format!("{function}({quote}{key}{quote}, {{ values: {{ {values} }} }})")
    } else {
        format!("{function}({quote}{key}{quote}, {{ {values} }})")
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

pub(crate) fn plan(
    files: &[(PathBuf, String)],
    existing: &BTreeMap<String, String>,
    options: &Options<'_>,
) -> Result<Plan> {
    let copies = || existing.iter().map(|(k, v)| (k.clone(), v.clone()));
    let mut by_text: HashMap<String, String> = copies().map(|(k, v)| (v, k)).collect();
    let mut taken: HashMap<String, String> = copies().collect();
    let mut findings = Vec::new();
    let mut additions = Vec::new();
    let mut by_file: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
    let mut digests = BTreeMap::new();
    let mut by_hand = Vec::new();
    let mut unread = Vec::new();
    let mut has_left = false;
    for (path, rel) in files {
        let Some(syntax) = syntax_of(path) else {
            continue;
        };
        let source = read(path, rel)?;
        _ = digests.insert(path.clone(), crate::cache::content(source.as_bytes()));
        let candidates = match collect(path, &source, &options.attributes, &options.ignore) {
            Ok(c) => c,
            Err(error) if syntax == Syntax::Jsx => {
                unread.push(format!("{rel}: {error:#}"));
                continue;
            }
            Err(error) => return Err(error),
        };
        if options.writes
            && !candidates.is_empty()
            && crate::keep::leaves_alone(path, &source, Change::Content)
        {
            has_left = true;
            continue;
        }
        let scope = options.style.render(&scope_of(rel));
        let function = options.function.unwrap_or("t");
        let translators = if syntax == Syntax::Jsx {
            jsx::translators(path, &source, function)
        } else {
            Vec::new()
        };
        for candidate in candidates {
            let namespace = match translator_at(&translators, candidate.start) {
                Some(translator) if translator.dynamic => {
                    by_hand.push(format!(
                        "{rel}:{}: {function} is bound to a namespace built at runtime, so extract `{}` by hand",
                        super::formats::line_at(&source, candidate.start),
                        candidate.message
                    ));
                    continue;
                }
                Some(translator) if !translator.namespace.is_empty() => {
                    Some(format!("{}{}", translator.namespace, options.separator))
                }
                _ => None,
            };
            let line = super::formats::line_at(&source, candidate.start);
            let message = options.notation.spelled(&candidate.marked);
            let reusable = reusable_key(namespace.as_deref(), &by_text, &taken, &message);
            let (key, reused) = if let Some(key) = reusable {
                (key, true)
            } else {
                let prefix = namespace
                    .clone()
                    .unwrap_or_else(|| format!("{scope}{}", options.separator));
                let base = prefix + &options.style.render(&words(&candidate.message));
                let key = match free_key(&taken, &base, options.separator, &message) {
                    Ok(key) => key,
                    Err(why) => {
                        by_hand.push(format!("{rel}:{line}: {why}"));
                        continue;
                    }
                };
                drop(taken.insert(key.clone(), message.clone()));
                _ = by_text
                    .entry(message.clone())
                    .or_insert_with(|| key.clone());
                additions.push((key.clone(), Message::Text(message.clone())));
                (key, false)
            };
            let column = column_at(&source, candidate.start);
            let relative = namespace
                .as_ref()
                .and_then(|prefix| key.strip_prefix(prefix.as_str()))
                .unwrap_or(&key);
            let call = call(
                syntax,
                options.function.filter(|_| syntax == Syntax::Jsx),
                relative,
                &candidate.args,
            );
            by_file
                .entry(path.clone())
                .or_default()
                .push(findings.len());
            findings.push(Finding {
                path: rel.clone(),
                line,
                column,
                text: message,
                key,
                attribute: candidate.attribute.clone(),
                replacement: replacement(syntax, &candidate, &call),
                start: candidate.start,
                end: candidate.end,
                reused,
            });
        }
    }
    Ok(Plan {
        findings,
        additions,
        files: by_file,
        digests,
        by_hand,
        unread,
        has_left,
    })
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
        let mut source = read.clone();
        let mut edits: Vec<&Finding> = indexes
            .iter()
            .filter_map(|i| plan.findings.get(*i))
            .collect();
        edits.sort_by_key(|f| std::cmp::Reverse(f.start));
        for finding in edits {
            source.replace_range(finding.start..finding.end, &finding.replacement);
        }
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

    use super::{DEFAULT_ATTRIBUTES, Syntax, call, collect, scope_of, words};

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
}
