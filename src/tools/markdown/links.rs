use std::fmt::Write;
use std::ops::{Range, RangeInclusive};
use std::sync::LazyLock;

use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use rustc_hash::FxHashMap;

use super::headings::is_docfx_tab;
use super::html::{attribute, tag};
use super::lines::Area;
use super::options::{
    DefinedReferences, DescriptiveText, LinkFragments, LinkStyle, NeededDefinitions, NoOptions,
};
use super::page::{Page, is_space};
use super::rules::Out;
use super::tokens::{Kind, Token};

type Pattern = LazyLock<Option<Regex>>;

static REVERSED: Pattern =
    LazyLock::new(|| Regex::new(r"(^|[^\\])\(([^()]+)\)\[([^\]^][^\]]*)\]").ok());

static NOT_IN_A_FRAGMENT: Pattern =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc}\- ]").ok());

static NAMED_ANCHOR: Pattern =
    LazyLock::new(|| Regex::new(r"\{(#[a-z0-9]+(?:[-_]+[a-z0-9]+)*)\}").ok());

static LINE_FRAGMENT: Pattern =
    LazyLock::new(|| Regex::new("^(?:L[0-9]+(?:C[0-9]+)?-L[0-9]+(?:C[0-9]+)?|L[0-9]+)$").ok());

static ADDRESS: Pattern = LazyLock::new(|| {
    Regex::new(r"^(?:(?i:https?|wss?|ftp):[/\\]*[^/\\?# <>]|(?i:[a-z][a-z0-9+.-]*):)[^ <>]*$").ok()
});

fn is_match(pattern: &Pattern, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

#[derive(Debug)]
struct Place {
    line: usize,
    columns: Range<usize>,
}

#[derive(Debug)]
struct Definition {
    line: usize,
    destination: String,
}

#[derive(Debug, Default)]
pub(super) struct References {
    pub(super) definition_lines: Vec<RangeInclusive<usize>>,
    definitions: IndexMap<String, Definition>,
    duplicates: Vec<(String, usize)>,
    used: IndexMap<String, Vec<Place>>,
    shortcuts: IndexMap<String, Vec<Place>>,
}

fn normal(label: &str) -> String {
    let label = label.to_lowercase();
    let words: Vec<&str> = label
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ")
}

fn inside(page: &Page<'_>, id: usize) -> String {
    page.tree
        .children(id)
        .filter(|(_, child)| child.kind != Kind::BlockQuotePrefix)
        .map(|(_, child)| page.tree.text(child))
        .collect()
}

fn inside_first(page: &Page<'_>, id: usize, kinds: &[&[Kind]]) -> Option<String> {
    let found = page.tree.path(id, kinds);
    found.first().map(|(id, _)| inside(page, *id))
}

pub(super) fn references<'p>(page: &'p Page<'_>) -> &'p References {
    page.references.get_or_init(|| References::new(page))
}

impl References {
    fn new(page: &Page<'_>) -> Self {
        let mut all = Self::default();
        for (id, token) in page.tree.all().filter(|(_, token)| !token.in_html) {
            match token.kind {
                Kind::Definition | Kind::FootnoteDefinition => {
                    all.definition_lines.push(token.start_line..=token.end_line);
                }
                Kind::DefinitionLabelString => {
                    let label = normal(page.tree.text(token));
                    let path: &[&[Kind]] = &[
                        &[Kind::DefinitionDestination],
                        &[Kind::DefinitionDestinationRaw],
                        &[Kind::DefinitionDestinationString],
                    ];
                    let parent = page.tree.above(id, &[Kind::Definition]);
                    let destination = parent.and_then(|(parent, _)| page.tree.first(parent, path));
                    all.define(label, token.start_line, destination.unwrap_or_default());
                }
                Kind::FootnoteDefinitionLabelString => {
                    let label = normal(&format!("^{}", page.tree.text(token)));
                    all.define(label, token.start_line, "");
                }
                _ => all.refer(page, id, token),
            }
        }
        all
    }

    fn define(&mut self, label: String, line: usize, destination: &str) {
        if self.definitions.contains_key(&label) {
            self.duplicates.push((label, line));
        } else {
            let destination = destination.to_owned();
            drop(
                self.definitions
                    .insert(label, Definition { line, destination }),
            );
        }
    }

    fn refer(&mut self, page: &Page<'_>, id: usize, token: &Token) {
        let (label, is_shortcut) = match token.kind {
            Kind::FootnoteCall => {
                let text = page.tree.text(token);
                let text = text.strip_prefix('[').unwrap_or(text);
                let text = text.strip_suffix(']').unwrap_or(text);
                (text.to_owned(), true)
            }
            Kind::Image | Kind::Link => {
                let parts: Vec<Kind> = page.tree.children(id).map(|(_, part)| part.kind).collect();
                if parts.contains(&Kind::Resource) {
                    return;
                }
                let named = inside_first(page, id, &[&[Kind::Reference], &[Kind::ReferenceString]]);
                let label = named
                    .filter(|label| !label.is_empty())
                    .or_else(|| inside_first(page, id, &[&[Kind::Label], &[Kind::LabelText]]));
                (label.unwrap_or_default(), parts.len() == 1)
            }
            Kind::UndefinedCollapsed | Kind::UndefinedFull | Kind::UndefinedShortcut => {
                let label = page.tree.path(id, &[&[Kind::UndefinedReference]]);
                let label = label.first().map(|(id, _)| {
                    let parts = page.tree.children(*id);
                    parts.map(|(_, part)| page.tree.text(part)).collect()
                });
                (
                    label.unwrap_or_default(),
                    token.kind == Kind::UndefinedShortcut,
                )
            }
            _ => return,
        };
        let uses = if is_shortcut {
            &mut self.shortcuts
        } else {
            &mut self.used
        };
        uses.entry(normal(&label)).or_default().push(Place {
            line: token.start_line,
            columns: page.on_first_line(token),
        });
    }
}

pub(super) fn md011(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let ignored = page.lines_of(&[
        Kind::CodeFenced,
        Kind::CodeIndented,
        Kind::HtmlFlow,
        Kind::MathFlow,
    ]);
    let Some(reversed) = REVERSED.as_ref() else {
        return;
    };
    let lines = page.numbered();
    for (number, line) in lines.filter(|(_, line)| line.contains(")[")) {
        if ignored.has(number) {
            continue;
        }
        for found in reversed.captures_iter(line) {
            let part = |at| found.get(at).map(|part| (part.range(), part.as_str()));
            let (Some((whole, _)), Some((before, _)), Some((_, text)), Some((_, target))) =
                (part(0), part(1), part(2), part(3))
            else {
                continue;
            };
            let rest = line.get(whole.end..).unwrap_or_default();
            if rest.starts_with('(') || text.ends_with('\\') || target.ends_with('\\') {
                continue;
            }
            let length = whole.end.saturating_sub(before.end);
            let area = Area::in_line(number, before.end, length);
            let mut code = page.tree.of(&[Kind::CodeText, Kind::MathText]);
            if !code.any(|(_, code)| Area::of(page, code).meets(area)) {
                out.span(number, before.end..whole.end, "");
            }
        }
    }
}

fn is_in_angles(page: &Page<'_>, id: usize) -> bool {
    let text = |token: Option<(usize, &Token)>| {
        token
            .filter(|(_, token)| token.kind == Kind::Data)
            .map_or("", |(_, token)| page.tree.text(token))
    };
    text(page.tree.before(id)).ends_with('<')
        && text(page.tree.following(id).next()).starts_with('>')
}

fn end_of_element(page: &Page<'_>, id: usize, name: &str) -> Option<usize> {
    let mut depth = 1_usize;
    let tags = page
        .tree
        .following(id)
        .filter_map(|(id, token)| Some((id, tag(page, token)?)));
    for (id, tag) in tags.filter(|(_, tag)| tag.name == name) {
        if tag.is_end {
            depth = depth.saturating_sub(1);
        } else {
            depth = depth.saturating_add(1);
        }
        if depth == 0 {
            return Some(page.tree.after(id));
        }
    }
    None
}

pub(super) fn md034(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    if page.tree.of(&[Kind::LiteralAutolink]).next().is_none() {
        return;
    }
    let mut hidden = 0;
    for (id, token) in page.tree.of(&[Kind::HtmlText, Kind::LiteralAutolink]) {
        if id < hidden {
            continue;
        }
        if token.kind == Kind::HtmlText {
            let open = tag(page, token).filter(|tag| !tag.is_end);
            let end = open.and_then(|tag| end_of_element(page, id, tag.name));
            hidden = end.unwrap_or(hidden);
        } else if !is_in_angles(page, id) {
            out.span(token.start_line, page.on_first_line(token), "");
        }
    }
}

pub(super) fn md039(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, _) in page.tree.of(&[Kind::Link]) {
        for (_, label) in page.tree.path(id, &[&[Kind::Label], &[Kind::LabelText]]) {
            let text = page.tree.text(label);
            let size = |rest: &str| text.len().saturating_sub(rest.len());
            let is_gap = |c| matches!(c, ' ' | '\t' | '\u{c}');
            if text.starts_with(is_space) {
                let length = size(text.trim_start_matches(is_gap));
                if length > 0 {
                    let start = page.column(label);
                    let end = start.saturating_add(length);
                    out.span(label.start_line, start..end, "at the start");
                } else {
                    out.line(label.start_line.saturating_add(1), "at the start");
                }
            }
            if text.ends_with(is_space) {
                let length = size(text.trim_end_matches(is_gap));
                if length > 0 {
                    let end = page.end_column(label);
                    out.span(
                        label.end_line,
                        end.saturating_sub(length)..end,
                        "at the end",
                    );
                } else {
                    out.line(label.end_line.saturating_sub(1), "at the end");
                }
            }
        }
    }
}

const DESTINATION: &[&[Kind]] = &[
    &[Kind::Resource],
    &[Kind::ResourceDestination],
    &[
        Kind::ResourceDestinationLiteral,
        Kind::ResourceDestinationRaw,
    ],
    &[Kind::ResourceDestinationString],
];

const NAMED: &[&[Kind]] = &[&[Kind::Reference], &[Kind::ReferenceString]];
const LABEL: &[&[Kind]] = &[&[Kind::Label], &[Kind::LabelText]];

pub(super) fn md042(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let definitions = &references(page).definitions;
    let is_hash = |label: &str| {
        let definition = definitions.get(&normal(label));
        definition.is_some_and(|definition| definition.destination == "#")
    };
    for (id, link) in page.tree.of(&[Kind::Link]) {
        let has = |kind| page.tree.children(id).any(|(_, part)| part.kind == kind);
        let destination = page.tree.first(id, DESTINATION);
        let is_empty = match (page.tree.first(id, NAMED), destination) {
            (Some(name), None) => is_hash(name),
            (Some(_), Some(_)) => false,
            (None, _) if !has(Kind::Resource) => {
                is_hash(page.tree.first(id, LABEL).unwrap_or_default())
            }
            (None, Some(destination)) => destination.trim_matches(is_space) == "#",
            (None, None) => true,
        };
        if is_empty {
            out.span(link.start_line, page.on_first_line(link), "");
        }
    }
}

pub(super) fn md045(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, image) in page.tree.of(&[Kind::Image]) {
        if page.tree.first(id, LABEL).is_some_and(str::is_empty) {
            out.span(image.start_line, page.on_first_line(image), "");
        }
    }
    for (_, html) in page.tree.with_html(&[Kind::HtmlText]) {
        let text = page.tree.text(html);
        let is_image =
            tag(page, html).is_some_and(|tag| !tag.is_end && tag.name.eq_ignore_ascii_case("img"));
        let is_hidden =
            || attribute(text, "aria-hidden").is_some_and(|on| on.eq_ignore_ascii_case("true"));
        if is_image && attribute(text, "alt").is_none() && !is_hidden() {
            out.span(html.start_line, page.on_first_line(html), "");
        }
    }
}

fn encoded(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn heading_fragment(page: &Page<'_>, heading: usize) -> String {
    let mut text = String::new();
    let mut hidden = 0;
    for (id, token) in page.tree.below(heading) {
        if id < hidden {
            continue;
        }
        match token.kind {
            Kind::Image | Kind::Reference | Kind::Resource => hidden = page.tree.after(id),
            Kind::CharacterEscapeValue | Kind::CodeTextData | Kind::Data | Kind::MathTextData => {
                text.push_str(page.tree.text(token));
            }
            _ => {}
        }
    }
    let text = text.to_lowercase();
    let kept = NOT_IN_A_FRAGMENT
        .as_ref()
        .map_or_else(|| text.clone().into(), |other| other.replace_all(&text, ""));
    encoded(&kept.replace(' ', "-"))
}

fn fragments(page: &Page<'_>) -> IndexSet<String> {
    let mut all = IndexSet::from(["top".to_owned()]);
    let mut counts: FxHashMap<String, usize> = FxHashMap::default();
    for (id, heading) in page.tree.of(&[Kind::HeadingText]) {
        let fragment = heading_fragment(page, id);
        if fragment.is_empty() {
            continue;
        }
        let count = counts.entry(fragment.clone()).or_default();
        if *count > 0 {
            _ = all.insert(format!("{fragment}-{count}"));
        }
        *count = count.saturating_add(1);
        _ = all.insert(fragment);
        let anchors = NAMED_ANCHOR.as_ref().into_iter();
        for anchor in anchors.flat_map(|anchor| anchor.captures_iter(page.tree.text(heading))) {
            if let Some(name) = anchor.get(1).and_then(|name| name.as_str().get(1..)) {
                _ = all.insert(name.to_owned());
            }
        }
    }
    for (_, html) in page.tree.with_html(&[Kind::HtmlText]) {
        let Some(tag) = tag(page, html).filter(|tag| !tag.is_end) else {
            continue;
        };
        let text = page.tree.text(html);
        let name = || {
            let is_anchor = tag.name.eq_ignore_ascii_case("a");
            is_anchor.then(|| attribute(text, "name")).flatten()
        };
        if let Some(name) = attribute(text, "id").or_else(name) {
            _ = all.insert(name.to_owned());
        }
    }
    all
}

fn unescaped(page: &Page<'_>, id: usize) -> String {
    page.tree
        .below(id)
        .filter(|(_, part)| matches!(part.kind, Kind::CharacterEscapeValue | Kind::Data))
        .map(|(_, part)| page.tree.text(part))
        .collect()
}

pub(super) fn md051(page: &Page<'_>, options: &LinkFragments, out: &mut Out<'_>) {
    let ignored = Some(&*options.ignored_pattern)
        .filter(|pattern| !pattern.is_empty())
        .and_then(|pattern| Regex::new(pattern).ok());
    let mut known = None;
    for (id, link) in page.tree.of(&[Kind::Link, Kind::Definition]) {
        let wanted = if link.kind == Kind::Link {
            Kind::ResourceDestinationString
        } else {
            Kind::DefinitionDestinationString
        };
        let parts = page.tree.below(id).filter(|(_, part)| part.kind == wanted);
        for (part, _) in parts {
            let text = unescaped(page, part);
            let Some(fragment) = text.strip_prefix('#').filter(|rest| !rest.is_empty()) else {
                continue;
            };
            let known = known.get_or_insert_with(|| fragments(page));
            let is_ignored = || {
                let heading = page.tree.above(id, &[Kind::AtxHeading]);
                is_match(&LINE_FRAGMENT, fragment)
                    || ignored
                        .as_ref()
                        .is_some_and(|ignored| ignored.is_match(fragment))
                    || heading.is_some_and(|(heading, _)| is_docfx_tab(page, heading))
            };
            if known.contains(&encoded(fragment)) || is_ignored() {
                continue;
            }
            let lower = fragment.to_lowercase();
            let other_case = known.iter().find(|known| known.to_lowercase() == lower);
            let detail = match other_case {
                Some(other) if options.ignore_case || other == fragment => continue,
                Some(other) => format!("expected `#{other}`, found `#{fragment}`"),
                None => format!("`#{fragment}`"),
            };
            out.span(link.start_line, page.on_first_line(link), detail);
        }
    }
}

pub(super) fn md052(page: &Page<'_>, options: &DefinedReferences, out: &mut Out<'_>) {
    let references = references(page);
    let shortcuts = options.shortcut_syntax.then_some(&references.shortcuts);
    for (label, places) in references
        .used
        .iter()
        .chain(shortcuts.into_iter().flatten())
    {
        if !references.definitions.contains_key(label) && !options.ignored_labels.contains(label) {
            for place in places {
                out.span(place.line, place.columns.clone(), format!("`{label}`"));
            }
        }
    }
}

pub(super) fn md053(page: &Page<'_>, options: &NeededDefinitions, out: &mut Out<'_>) {
    let references = references(page);
    let is_ignored = |label: &String| options.ignored_definitions.contains(label);
    for (label, definition) in &references.definitions {
        let is_used =
            references.used.contains_key(label) || references.shortcuts.contains_key(label);
        if !is_used && !is_ignored(label) {
            out.line(definition.line, format!("`{label}` is not used"));
        }
    }
    for (label, line) in &references.duplicates {
        if !is_ignored(label) {
            out.line(*line, format!("`{label}` is defined twice"));
        }
    }
}

pub(super) fn md054(page: &Page<'_>, options: &LinkStyle, out: &mut Out<'_>) {
    let LinkStyle {
        autolink,
        inline,
        full,
        collapsed,
        shortcut,
        url_inline,
    } = *options;
    if autolink && inline && full && collapsed && shortcut && url_inline {
        return;
    }
    let definitions = &references(page).definitions;
    for (id, link) in page.tree.of(&[Kind::Autolink, Kind::Image, Kind::Link]) {
        let destination = page
            .tree
            .first(id, DESTINATION)
            .filter(|text| !text.is_empty());
        let label = page.tree.first(id, LABEL).unwrap_or_default();
        let (is_allowed, style) = if link.kind == Kind::Autolink {
            (autolink, "autolink")
        } else if let Some(destination) = destination {
            let title = [
                &[Kind::Resource][..],
                &[Kind::ResourceTitle],
                &[Kind::ResourceTitleString],
            ];
            let could_be_shorter = autolink
                && link.kind == Kind::Link
                && page.tree.first(id, &title).is_none_or(str::is_empty)
                && label == destination
                && is_match(&ADDRESS, destination);
            if inline && !url_inline && could_be_shorter {
                (false, "url_inline")
            } else {
                (inline, "inline")
            }
        } else {
            let name = page.tree.first(id, NAMED);
            let used = name.filter(|name| !name.is_empty()).unwrap_or(label);
            let definition = definitions.get(&normal(used));
            if definition.is_none_or(|definition| definition.destination.is_empty()) {
                continue;
            }
            let mut parts = page.tree.children(id);
            if !parts.any(|(_, part)| part.kind == Kind::Reference) {
                (shortcut, "shortcut")
            } else if name.is_none() {
                (collapsed, "collapsed")
            } else {
                (full, "full")
            }
        };
        if !is_allowed {
            out.span(
                link.start_line,
                page.on_first_line(link),
                format!("`{style}` is not allowed"),
            );
        }
    }
}

fn plain(text: &str) -> String {
    let words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<String> = words
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ")
}

pub(super) fn md059(page: &Page<'_>, options: &DescriptiveText, out: &mut Out<'_>) {
    let prohibited: Vec<String> = options
        .prohibited_texts
        .iter()
        .map(|text| plain(text))
        .collect();
    for (id, _) in page.tree.of(&[Kind::Link]) {
        for (label, token) in page.tree.path(id, LABEL) {
            let mut parts = page.tree.children(label);
            let has_more =
                parts.any(|(_, part)| matches!(part.kind, Kind::CodeText | Kind::HtmlText));
            let text = page.tree.text(token);
            if !has_more && prohibited.contains(&plain(text)) {
                out.span(
                    token.start_line,
                    page.on_first_line(token),
                    format!("`{text}`"),
                );
            }
        }
    }
}
