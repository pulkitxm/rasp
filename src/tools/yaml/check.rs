use std::cell::OnceCell;
use std::ops::Range;

use oxc_allocator::Allocator;
use oxc_formatter_yaml::yaml_parser::ast::{
    Comment, Content, Directive, Document, FlowSequenceEntry, MappingItem, Node, Root, Tag,
};
use oxc_formatter_yaml::yaml_parser::{ErrorKind, Parser, Span};
use rustc_hash::FxHashMap;

use super::config::{Chosen, Truthy};
use super::indent::Indent;
use super::key::{Key, MERGE, NULL, slice};
use super::remarks;
use super::spacing::Spacing;
use super::tokens::tokens;
use crate::diagnostic::{LineIndex, Severity};

const DEEPEST: usize = 500;
const TEMPLATE_STARTS: [&str; 3] = ["{{", "{%", "<%"];
const CONTROL_WORDS: [&str; 9] = [
    "if", "else", "end", "range", "with", "define", "block", "#", "/",
];
const SPACING: [&str; 5] = [
    "yaml/braces",
    "yaml/brackets",
    "yaml/colons",
    "yaml/commas",
    "yaml/hyphens",
];
const CORE_TYPES: &str = "tag:yaml.org,2002:";
const KNOWN_TYPES: [&str; 12] = [
    "binary",
    "bool",
    "float",
    "int",
    "map",
    "null",
    "omap",
    "pairs",
    "seq",
    "set",
    "str",
    "timestamp",
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Problem {
    pub(super) rule: &'static str,
    pub(super) level: Severity,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) message: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Checked {
    Problems(Vec<Problem>),
    Template,
    Unread(String),
}

pub(super) fn check(source: &str, chosen: &Chosen<'_>, is_in_a_chart: bool) -> Checked {
    if is_in_a_chart && source.contains("{{") {
        return Checked::Template;
    }
    let allocator = Allocator::new();
    let parsed = Parser::new(&allocator, source)
        .with_max_depth(DEEPEST)
        .parse();
    let root = match parsed {
        Ok(root) => root,
        Err(error) if error.kind == ErrorKind::TooDeep => {
            return Checked::Unread(format!("nested more than {DEEPEST} levels deep"));
        }
        Err(_) if TEMPLATE_STARTS.iter().any(|mark| source.contains(mark)) => {
            return Checked::Template;
        }
        Err(error)
            if chosen.level("yaml/syntax").is_some() && is_refused_by_another_parser(source) =>
        {
            let mut found = Found::new(chosen);
            found.report("yaml/syntax", error.span, || {
                format!("this is not valid YAML: {}", error.kind)
            });
            return Checked::Problems(found.problems);
        }
        Err(error) => {
            return Checked::Unread(format!("no YAML that rasp can read: {}", error.kind));
        }
    };
    let is_control = |comment: &Comment| is_control_comment(slice(source, comment.span));
    if root.comments.iter().any(is_control) {
        return Checked::Template;
    }
    let mut walk = Walk {
        source,
        chosen,
        found: Found::new(chosen),
        anchors: FxHashMap::default(),
        unused: FxHashMap::default(),
        handles: Vec::new(),
        is_newest: false,
        lines: OnceCell::new(),
        is_template: false,
    };
    walk.stream(&root);
    if walk.is_template {
        return Checked::Template;
    }
    let mut found = walk.found;
    layout(source, &root, chosen, &mut found);
    let mut problems = found.problems;
    problems.sort_by_key(|problem| (problem.start, problem.rule));
    let comments = root.comments.iter().map(|comment| comment.span);
    super::silenced::drop_silenced(source, comments, &mut problems);
    Checked::Problems(problems)
}

fn layout(source: &str, root: &Root<'_>, chosen: &Chosen<'_>, found: &mut Found<'_>) {
    let rules = chosen.rules;
    super::lines::lines(source, rules, found);
    if found.wants("yaml/document-start") || found.wants("yaml/document-end") {
        remarks::markers(source, root, rules, found);
    }
    if found.wants("yaml/indentation") {
        let mut indent = Indent::new(source, &rules.indentation.options);
        for document in &root.children {
            if let Some(node) = &document.body.content {
                indent.document(node, found);
            }
        }
    }
    let has_spacing = SPACING.iter().any(|rule| found.wants(rule));
    let has_comments = found.wants("yaml/comments");
    let has_comments_indentation = found.wants("yaml/comments-indentation");
    if !has_spacing && !has_comments && !has_comments_indentation {
        return;
    }
    let tokens = tokens(source, root);
    if has_spacing {
        let spacing = Spacing {
            source,
            tokens: &tokens,
            rules,
        };
        spacing.check(found);
    }
    if has_comments {
        remarks::comments(source, &tokens, &rules.comments.options, found);
    }
    if has_comments_indentation {
        remarks::comments_indentation(source, &tokens, found);
    }
}

fn is_refused_by_another_parser(source: &str) -> bool {
    source.contains('\0')
        || saphyr_parser::Parser::new_from_str(source).any(|event| event.is_err())
}

fn is_control_comment(comment: &str) -> bool {
    let text = comment.trim_start_matches('#').trim_start();
    if text.starts_with("{%") || text.starts_with("<%") {
        return true;
    }
    text.strip_prefix("{{").is_some_and(|inside| {
        let inside = inside.trim_start_matches(['-', '~', ' ']);
        CONTROL_WORDS.iter().any(|word| {
            inside.strip_prefix(word).is_some_and(|rest| {
                !word.ends_with(char::is_alphabetic)
                    || !rest.starts_with(|next: char| next.is_alphanumeric() || "_.".contains(next))
            })
        })
    })
}

pub(super) struct Found<'a> {
    chosen: &'a Chosen<'a>,
    problems: Vec<Problem>,
}

impl<'a> Found<'a> {
    const fn new(chosen: &'a Chosen<'a>) -> Self {
        Self {
            chosen,
            problems: Vec::new(),
        }
    }

    pub(super) fn wants(&self, rule: &str) -> bool {
        self.chosen.level(rule).is_some()
    }

    pub(super) fn report(
        &mut self,
        rule: &'static str,
        span: Span,
        message: impl FnOnce() -> String,
    ) {
        self.range(rule, span.start as usize..span.end as usize, message);
    }

    pub(super) fn place(
        &mut self,
        rule: &'static str,
        at: usize,
        message: impl FnOnce() -> String,
    ) {
        self.range(rule, at..at, message);
    }

    pub(super) fn range(
        &mut self,
        rule: &'static str,
        range: Range<usize>,
        message: impl FnOnce() -> String,
    ) {
        if let Some(level) = self.chosen.level(rule) {
            self.problems.push(Problem {
                rule,
                level,
                start: range.start,
                end: range.end,
                message: message(),
            });
        }
    }
}

struct Walk<'a> {
    source: &'a str,
    chosen: &'a Chosen<'a>,
    found: Found<'a>,
    anchors: FxHashMap<&'a str, Option<Key<'a>>>,
    unused: FxHashMap<&'a str, Span>,
    handles: Vec<(&'a str, &'a str)>,
    is_newest: bool,
    lines: OnceCell<LineIndex>,
    is_template: bool,
}

impl<'a> Walk<'a> {
    fn stream(&mut self, root: &Root<'_>) {
        for document in &root.children {
            self.document(document);
        }
        let count = root.children.len();
        let second = root
            .children
            .get(1)
            .map(|document| document.directives_end_marker.unwrap_or(document.head.span));
        match second {
            Some(place) => self.found.report("yaml/one-document", place, || {
                format!("the file holds {count} documents, but only one is allowed")
            }),
            None if count == 0 => {
                self.found.report("yaml/one-document", Span::empty(0), || {
                    "the file holds no document, but exactly one is expected".to_owned()
                });
            }
            None => {}
        }
    }

    fn document(&mut self, document: &Document<'_>) {
        self.anchors.clear();
        self.handles.clear();
        self.is_newest = false;
        for directive in &document.head.directives {
            self.directive(directive);
        }
        if let Some(node) = &document.body.content {
            self.node(node, false);
        }
        let mut unused: Vec<_> = self.unused.drain().collect();
        unused.sort_unstable_by_key(|(_, span)| span.start);
        for (name, span) in unused {
            self.found.report("yaml/unused-anchors", span, || {
                format!("the anchor `&{name}` is never used")
            });
        }
    }

    fn directive(&mut self, directive: &Directive<'_>) {
        let mut words = slice(self.source, directive.span).split_ascii_whitespace();
        let message = match (words.next(), words.next()) {
            (Some("%TAG"), handle) => {
                self.handles.extend(handle.zip(words.next()));
                return;
            }
            (Some("%YAML"), Some(version @ ("1.1" | "1.2"))) => {
                self.is_newest = version == "1.2";
                let Some(extra) = words.next().filter(|word| !word.starts_with('#')) else {
                    return;
                };
                format!("the directive `%YAML` takes no `{extra}`")
            }
            (Some("%YAML"), Some(version)) => format!("YAML {version} is not known"),
            (Some("%YAML"), None) => "the directive `%YAML` needs a version".to_owned(),
            (name, _) => format!("the directive `{}` is not known", name.unwrap_or("%")),
        };
        self.found
            .report("yaml/unknown-directives", directive.span, || message);
    }

    fn node(&mut self, node: &Node<'_>, is_key: bool) {
        if let Some(anchor) = node.props.anchor {
            let written = slice(self.source, anchor.span);
            let key = match &node.content {
                Content::Plain(_) | Content::QuoteSingle(_) | Content::QuoteDouble(_) => {
                    Key::of(self.source, node, &self.anchors)
                }
                _ => None,
            };
            let name = written.trim_start_matches('&');
            if self.anchors.insert(name, key).is_some() {
                self.found
                    .report("yaml/duplicate-anchors", anchor.span, || {
                        format!("the anchor `{written}` is set twice in this document")
                    });
            }
            _ = self.unused.insert(name, anchor.span);
            self.found.report("yaml/no-anchors", anchor.span, || {
                format!("the anchor `{written}` is not allowed")
            });
        }
        if let Some(tag) = node.props.tag {
            self.tag(tag, &node.content);
        }
        match &node.content {
            Content::Mapping(mapping) => {
                self.mapping(&mapping.children);
                let options = &self.chosen.rules.empty_values.options;
                self.empty_values(&mapping.children, options.forbid_in_block_mappings);
            }
            Content::FlowMapping(mapping) => {
                let written = slice(self.source, mapping.span);
                self.is_template |= written.starts_with("{{") || written.starts_with("{%");
                self.mapping(&mapping.children);
                let options = &self.chosen.rules.empty_values.options;
                self.empty_values(&mapping.children, options.forbid_in_flow_mappings);
            }
            Content::Sequence(list) => {
                let options = &self.chosen.rules.empty_values.options;
                for item in &list.children {
                    self.below(item.content.as_deref());
                    self.empty(
                        item.content.is_none(),
                        options.forbid_in_block_sequences,
                        item.span.start + 1,
                    );
                }
            }
            Content::FlowSequence(list) => {
                for entry in &list.children {
                    match entry {
                        FlowSequenceEntry::Item(node) => self.node(node, false),
                        FlowSequenceEntry::Pair(item) => self.item(item),
                    }
                }
            }
            Content::Alias(alias) => self.alias(alias.span),
            Content::Plain(_)
            | Content::QuoteSingle(_)
            | Content::QuoteDouble(_)
            | Content::BlockLiteral(_)
            | Content::BlockFolded(_) => {}
        }
        if matches!(node.content, Content::Plain(_)) && node.props.tag.is_none() {
            let span = node.content.span();
            self.truthy(span, is_key);
            self.number(span);
        }
    }

    fn truthy(&mut self, span: Span, is_key: bool) {
        let options: &Truthy = &self.chosen.rules.truthy.options;
        if (is_key && !options.check_keys) || !self.found.wants("yaml/truthy") {
            return;
        }
        let written = slice(self.source, span);
        let words: &[&str] = if self.is_newest {
            &["true", "false"]
        } else {
            &["true", "false", "yes", "no", "on", "off"]
        };
        let is_truthy = words.iter().any(|word| {
            word.eq_ignore_ascii_case(written)
                && (written.get(1..) == word.get(1..)
                    || !written.contains(|letter: char| letter.is_ascii_lowercase()))
        });
        if is_truthy
            && !options
                .allowed_values
                .iter()
                .any(|allowed| allowed == written)
        {
            self.found.report("yaml/truthy", span, || {
                let allowed = options.allowed_values.join(", ");
                format!("`{written}` may be read as true or false, allowed are: {allowed}")
            });
        }
    }

    fn number(&mut self, span: Span) {
        let written = slice(self.source, span);
        if !written.starts_with(|first: char| first.is_ascii_digit() || "+-.".contains(first)) {
            return;
        }
        let end = Span::empty(span.end);
        let octal = &self.chosen.rules.octal_values.options;
        let is_octal = |digits: &str| {
            !digits.is_empty() && digits.bytes().all(|digit| matches!(digit, b'0'..=b'7'))
        };
        let digits = written.trim_start_matches(['+', '-']);
        let is_implicit = digits.strip_prefix('0').is_some_and(is_octal);
        let is_explicit = digits.strip_prefix("0o").is_some_and(is_octal);
        if (octal.forbid_implicit_octal && is_implicit)
            || (octal.forbid_explicit_octal && is_explicit)
        {
            self.found.report("yaml/octal-values", end, || {
                format!("the octal number `{written}` is not allowed")
            });
        }
        let float = &self.chosen.rules.float_values.options;
        let what = match digits {
            ".nan" | ".NaN" | ".NAN" if float.forbid_nan => "not a number",
            ".inf" | ".Inf" | ".INF" if float.forbid_inf => "an infinite number",
            _ if !is_float(digits) => return,
            _ if float.require_numeral_before_decimal && digits.starts_with('.') => {
                "a number without a digit before the point"
            }
            _ if float.forbid_scientific_notation && digits.contains(['e', 'E']) => {
                "a number with an exponent"
            }
            _ => return,
        };
        self.found.report("yaml/float-values", span, || {
            format!("`{written}` is {what}, which is not allowed")
        });
    }

    fn empty(&mut self, is_empty: bool, is_forbidden: bool, at: u32) {
        if is_empty && is_forbidden {
            self.found.report("yaml/empty-values", Span::empty(at), || {
                "the value is empty, write null or a value".to_owned()
            });
        }
    }

    fn empty_values(&mut self, items: &[MappingItem<'_>], is_forbidden: bool) {
        for item in items {
            let at = item.value.as_ref().map(|value| value.span.start + 1);
            self.empty(
                item.value_content().is_none(),
                is_forbidden && at.is_some(),
                at.unwrap_or(item.span.end),
            );
        }
    }

    fn below(&mut self, node: Option<&Node<'_>>) {
        if let Some(node) = node {
            self.node(node, false);
        }
    }

    fn item(&mut self, item: &MappingItem<'_>) {
        if let Some(key) = item.key_content() {
            self.node(key, true);
        }
        self.below(item.value_content());
    }

    fn alias(&mut self, span: Span) {
        let written = slice(self.source, span);
        if !self.anchors.contains_key(written.trim_start_matches('*')) {
            self.found.report("yaml/syntax", span, || {
                format!("the alias `{written}` has no anchor before it in this document")
            });
        }
        _ = self.unused.remove(written.trim_start_matches('*'));
        self.found.report("yaml/no-aliases", span, || {
            format!("the alias `{written}` is not allowed")
        });
    }

    fn tag(&mut self, tag: Tag, content: &Content<'_>) {
        let written = slice(self.source, tag.span);
        let handle = handle_of(written);
        let prefix = self
            .handles
            .iter()
            .find(|(known, _)| Some(*known) == handle)
            .map(|(_, prefix)| *prefix);
        if let Some(handle) = handle
            && handle.len() > 2
            && prefix.is_none()
        {
            self.found.report("yaml/syntax", tag.span, || {
                format!("the tag handle `{handle}` is not declared by a %TAG directive")
            });
            return;
        }
        if written == "!" {
            return;
        }
        let rest = written
            .get(handle.map_or(0, str::len)..)
            .unwrap_or_default();
        let whole = match (prefix, handle) {
            (Some(prefix), _) => format!("{prefix}{rest}"),
            (None, Some("!!")) => format!("{CORE_TYPES}{rest}"),
            _ => written
                .trim_start_matches("!<")
                .trim_end_matches('>')
                .to_owned(),
        };
        let known = whole
            .strip_prefix(CORE_TYPES)
            .filter(|name| KNOWN_TYPES.contains(name));
        let allow = &self.chosen.rules.unknown_tags.options.allow;
        match known {
            Some(name) if !fits(name, content, self.source) => {
                self.found.report("yaml/unknown-tags", tag.span, || {
                    format!("the value does not fit the tag `{written}`")
                });
            }
            None if !allow.iter().any(|allowed| allowed == written) => {
                self.found.report("yaml/unknown-tags", tag.span, || {
                    format!("the tag `{written}` is not known")
                });
            }
            _ => {}
        }
    }

    fn mapping(&mut self, items: &[MappingItem<'_>]) {
        let mut first: FxHashMap<Key<'a>, Span> = FxHashMap::default();
        let counts_keys = items.len() > 1 && self.chosen.level("yaml/duplicate-keys").is_some();
        let mut last = self.found.wants("yaml/key-ordering").then_some("");
        for item in items {
            if let Some(node) = item.key_content() {
                self.node(node, true);
                if let Some(before) = last {
                    last = Some(self.ordered(before, node));
                }
                let key = counts_keys
                    .then(|| Key::of(self.source, node, &self.anchors))
                    .flatten();
                if let Some(key) = key
                    && (key != MERGE || self.chosen.rules.duplicate_keys.options.merge_keys)
                {
                    self.key(&mut first, key, node.span);
                }
            } else if counts_keys {
                self.key(&mut first, NULL, item.span);
            }
            self.below(item.value_content());
        }
    }

    fn ordered(&mut self, before: &'a str, node: &Node<'_>) -> &'a str {
        let span = node.content.span();
        let written = match &node.content {
            Content::Plain(_) => slice(self.source, span),
            Content::QuoteSingle(_) | Content::QuoteDouble(_) => {
                slice(self.source, Span::new(span.start + 1, span.end - 1))
            }
            _ => return before,
        };
        if written >= before {
            return written;
        }
        self.found.report("yaml/key-ordering", span, || {
            format!("the key `{written}` comes after `{before}`, but belongs before it")
        });
        before
    }

    fn key(&mut self, first: &mut FxHashMap<Key<'a>, Span>, key: Key<'a>, span: Span) {
        let source = self.source;
        let before = *first.entry(key).or_insert(span);
        if before.start != span.start {
            let lines = self.lines.get_or_init(|| LineIndex::new(source));
            self.found.report("yaml/duplicate-keys", span, || {
                let line = lines.line_of(before.start as usize) + 1;
                let written = crate::rules::shown_line(slice(source, span));
                format!("duplicate key `{written}`, already set on line {line}")
            });
        }
    }
}

fn is_float(digits: &str) -> bool {
    let (number, exponent) = digits
        .split_once(['e', 'E'])
        .map_or((digits, None), |(number, exponent)| {
            (number, Some(exponent))
        });
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let is_number = |text: &str| text.bytes().all(|digit| digit.is_ascii_digit());
    let has_digits = !(whole.is_empty() && part.is_empty());
    let is_exponent = exponent.is_none_or(|exponent| {
        let digits = exponent.trim_start_matches(['+', '-']);
        !digits.is_empty() && is_number(digits)
    });
    has_digits && is_number(whole) && is_number(part) && is_exponent
}

fn handle_of(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix('!')?;
    if rest.starts_with('<') {
        return None;
    }
    tag.get(..rest.find('!')? + 2)
}

fn fits(name: &str, content: &Content<'_>, source: &str) -> bool {
    let is_mapping = matches!(content, Content::Mapping(_) | Content::FlowMapping(_));
    let is_list = matches!(content, Content::Sequence(_) | Content::FlowSequence(_));
    match name {
        "map" | "set" => is_mapping,
        "seq" | "omap" | "pairs" => is_list,
        _ if is_mapping || is_list => false,
        "bool" | "null" | "int" => match content {
            Content::Plain(plain) => is_a(name, slice(source, plain.span)),
            _ => true,
        },
        _ => true,
    }
}

fn is_a(name: &str, plain: &str) -> bool {
    let lower = plain.to_ascii_lowercase();
    match name {
        "bool" => ["true", "false", "yes", "no", "on", "off"].contains(&lower.as_str()),
        "null" => ["", "~", "null"].contains(&lower.as_str()),
        _ => plain
            .trim_start_matches(['+', '-'])
            .starts_with(|first: char| first.is_ascii_digit()),
    }
}
