use std::cell::OnceCell;

use oxc_allocator::Allocator;
use oxc_formatter_yaml::yaml_parser::ast::{
    Comment, Content, Directive, Document, FlowSequenceEntry, MappingItem, Node, Root, Tag,
};
use oxc_formatter_yaml::yaml_parser::{ErrorKind, Parser, Span};
use rustc_hash::FxHashMap;

use super::config::Chosen;
use super::key::{Key, MERGE, slice};
use crate::diagnostic::{LineIndex, Severity};

const DEEPEST: usize = 500;
const TEMPLATE_STARTS: [&str; 3] = ["{{", "{%", "<%"];
const CONTROL_WORDS: [&str; 9] = [
    "if", "else", "end", "range", "with", "define", "block", "#", "/",
];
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
        handles: Vec::new(),
        lines: OnceCell::new(),
        is_template: false,
    };
    walk.stream(&root);
    if walk.is_template {
        return Checked::Template;
    }
    let mut problems = walk.found.problems;
    problems.sort_by_key(|problem| (problem.start, problem.rule));
    Checked::Problems(problems)
}

fn is_refused_by_another_parser(source: &str) -> bool {
    saphyr_parser::Parser::new_from_str(source).any(|event| event.is_err())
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

struct Found<'a> {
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

    fn report(&mut self, rule: &'static str, span: Span, message: impl FnOnce() -> String) {
        if let Some(level) = self.chosen.level(rule) {
            self.problems.push(Problem {
                rule,
                level,
                start: span.start as usize,
                end: span.end as usize,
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
    handles: Vec<&'a str>,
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
        for directive in &document.head.directives {
            self.directive(directive);
        }
        if let Some(node) = &document.body.content {
            self.node(node);
        }
    }

    fn directive(&mut self, directive: &Directive<'_>) {
        let mut words = slice(self.source, directive.span).split_ascii_whitespace();
        let message = match (words.next(), words.next()) {
            (Some("%TAG"), handle) => {
                self.handles.extend(handle);
                return;
            }
            (Some("%YAML"), Some("1.1" | "1.2")) => return,
            (Some("%YAML"), Some(version)) => format!("YAML {version} is not known"),
            (Some("%YAML"), None) => "the directive `%YAML` needs a version".to_owned(),
            (name, _) => format!("the directive `{}` is not known", name.unwrap_or("%")),
        };
        self.found
            .report("yaml/unknown-directives", directive.span, || message);
    }

    fn node(&mut self, node: &Node<'_>) {
        if let Some(anchor) = node.props.anchor {
            let written = slice(self.source, anchor.span);
            let key = match &node.content {
                Content::Plain(_) | Content::QuoteSingle(_) | Content::QuoteDouble(_) => {
                    Key::of(self.source, node, &self.anchors)
                }
                _ => None,
            };
            drop(self.anchors.insert(written.trim_start_matches('&'), key));
            self.found.report("yaml/no-anchors", anchor.span, || {
                format!("the anchor `{written}` is not allowed")
            });
        }
        if let Some(tag) = node.props.tag {
            self.tag(tag);
        }
        match &node.content {
            Content::Mapping(mapping) => self.mapping(&mapping.children),
            Content::FlowMapping(mapping) => {
                let written = slice(self.source, mapping.span);
                self.is_template |= written.starts_with("{{") || written.starts_with("{%");
                self.mapping(&mapping.children);
            }
            Content::Sequence(list) => {
                for item in &list.children {
                    self.below(item.content.as_deref());
                }
            }
            Content::FlowSequence(list) => {
                for entry in &list.children {
                    match entry {
                        FlowSequenceEntry::Item(node) => self.node(node),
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
    }

    fn below(&mut self, node: Option<&Node<'_>>) {
        if let Some(node) = node {
            self.node(node);
        }
    }

    fn item(&mut self, item: &MappingItem<'_>) {
        self.below(item.key_content());
        self.below(item.value_content());
    }

    fn alias(&mut self, span: Span) {
        let written = slice(self.source, span);
        if !self.anchors.contains_key(written.trim_start_matches('*')) {
            self.found.report("yaml/syntax", span, || {
                format!("the alias `{written}` has no anchor before it in this document")
            });
        }
        self.found.report("yaml/no-aliases", span, || {
            format!("the alias `{written}` is not allowed")
        });
    }

    fn tag(&mut self, tag: Tag) {
        let written = slice(self.source, tag.span);
        if let Some(handle) = named_handle(written)
            && !self.handles.contains(&handle)
        {
            self.found.report("yaml/syntax", tag.span, || {
                format!("the tag handle `{handle}` is not declared by a %TAG directive")
            });
            return;
        }
        let is_known = written == "!"
            || written
                .strip_prefix("!!")
                .or_else(|| {
                    written
                        .strip_prefix("!<tag:yaml.org,2002:")?
                        .strip_suffix('>')
                })
                .is_some_and(|name| KNOWN_TYPES.contains(&name));
        let allow = &self.chosen.rules.unknown_tags.options.allow;
        if !is_known && !allow.iter().any(|allowed| allowed == written) {
            self.found.report("yaml/unknown-tags", tag.span, || {
                format!("the tag `{written}` is not known")
            });
        }
    }

    fn mapping(&mut self, items: &[MappingItem<'_>]) {
        let mut first: FxHashMap<Key<'a>, Span> = FxHashMap::default();
        let counts_keys = items.len() > 1 && self.chosen.level("yaml/duplicate-keys").is_some();
        for item in items {
            if let Some(node) = item.key_content() {
                self.node(node);
                let key = counts_keys
                    .then(|| Key::of(self.source, node, &self.anchors))
                    .flatten();
                if let Some(key) = key
                    && (key != MERGE || self.chosen.rules.duplicate_keys.options.merge_keys)
                {
                    self.key(&mut first, key, node.span);
                }
            }
            self.below(item.value_content());
        }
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

fn named_handle(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix('!')?;
    let end = rest.find('!').filter(|end| *end > 0)?;
    (!rest.starts_with('<'))
        .then(|| tag.get(..end + 2))
        .flatten()
}
