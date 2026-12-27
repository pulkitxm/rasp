mod queries;

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;

use quick_xml::events::Event;
use quick_xml::reader::Reader;

use super::super::tree::{Kind, Ref};
use super::Severity;
use super::options::Options;
use super::pattern::Pattern;
use super::source::Source;
use super::xml::attribute;
use super::xpath::Query;
use crate::lint::{File, Finding};
use crate::token::SyntaxError;
pub(super) use queries::quotes_name;
use queries::{Cached, Queried};

pub type Files<'c> = &'c dyn Fn(&str) -> io::Result<String>;

pub fn no_files(_: &str) -> io::Result<String> {
    Err(io::ErrorKind::NotFound.into())
}

type Place = (u32, u32);
type Aliases = Vec<(String, String)>;

const LAST: Place = (u32::MAX, u32::MAX);

pub(super) struct Subject<'r> {
    pub class: &'r str,
    pub id: Option<&'r str>,
    pub severity: Severity,
    pub is_tree: bool,
}

pub(super) enum Filter {
    Nothing,
    Excluded(Pattern),
    Severity {
        severity: Option<Severity>,
        accepts: bool,
    },
    Holder(Aliases),
    Annotations,
    Entries {
        entries: Vec<Entry>,
        only_tree: bool,
    },
    Marks(Marks),
}

pub(super) struct Entry {
    files: Option<(Pattern, Option<Pattern>)>,
    checks: Option<Pattern>,
    id: Option<String>,
    lines: Option<Vec<(i64, i64)>>,
    columns: Option<Vec<(i64, i64)>>,
    query: Option<Query>,
    quoted: Option<Pattern>,
}

pub(super) struct Marks {
    within: Within,
    off: Pattern,
    until: Until,
    checks: Format,
    id: Option<Format>,
}

enum Within {
    Comments { block: bool, line: bool },
    Lines,
}

enum Until {
    On(Pattern),
    Lines(String),
}

enum Format {
    Fixed(Pattern),
    Filled(String),
}

pub(super) fn is_allowed(name: &str, is_tree: bool) -> Option<bool> {
    match name {
        "SuppressWarningsHolder"
        | "SuppressionCommentFilter"
        | "SuppressWithNearbyCommentFilter"
        | "SuppressionXpathFilter"
        | "SuppressionXpathSingleFilter" => Some(is_tree),
        "SuppressWarningsFilter"
        | "SuppressWithPlainTextCommentFilter"
        | "SuppressWithNearbyTextFilter"
        | "SeverityMatchFilter"
        | "BeforeExecutionExclusionFileFilter"
        | "SuppressionFilter"
        | "SuppressionSingleFilter" => Some(!is_tree),
        _ => None,
    }
}

pub(super) fn build(
    name: &str,
    options: &mut Options<'_>,
    outer: Option<&str>,
    files: Files<'_>,
) -> Filter {
    match name {
        "SuppressWarningsHolder" => Filter::Holder(aliases(options)),
        "SuppressWarningsFilter" => Filter::Annotations,
        "SuppressionCommentFilter" => Filter::Marks(switch(options, "", true)),
        "SuppressWithPlainTextCommentFilter" => Filter::Marks(switch(options, "// ", false)),
        "SuppressWithNearbyCommentFilter" => Filter::Marks(nearby_comment(options)),
        "SuppressWithNearbyTextFilter" => Filter::Marks(nearby_text(options)),
        "SeverityMatchFilter" => severity(options, outer),
        "BeforeExecutionExclusionFileFilter" => options
            .optional_pattern("fileNamePattern")
            .map_or(Filter::Nothing, Filter::Excluded),
        "SuppressionFilter" => entries(options, files, false),
        "SuppressionXpathFilter" => entries(options, files, true),
        "SuppressionSingleFilter" => single(options, false),
        _ => single(options, true),
    }
}

fn aliases(options: &mut Options<'_>) -> Aliases {
    let mut aliases = Aliases::new();
    for word in options.words("aliasList", "") {
        match word.split_once('=') {
            Some((class, alias)) => aliases.push((class.to_owned(), alias.to_owned())),
            None => options.refuse("aliasList"),
        }
    }
    aliases
}

fn severity(options: &mut Options<'_>, outer: Option<&str>) -> Filter {
    let severity = options.given("severity").or(outer).unwrap_or("error");
    let severity = match severity.trim().to_ascii_lowercase().as_str() {
        "ignore" => None,
        "info" => Some(Severity::Info),
        "warning" => Some(Severity::Warning),
        "error" => Some(Severity::Error),
        _ => {
            options.refuse("severity");
            None
        }
    };
    Filter::Severity {
        severity,
        accepts: options.flag("acceptOnMatch", true),
    }
}

fn comments(options: &mut Options<'_>) -> Within {
    Within::Comments {
        block: options.flag("checkC", true),
        line: options.flag("checkCPP", true),
    }
}

fn switch(options: &mut Options<'_>, prefix: &'static str, in_comments: bool) -> Marks {
    let (off, on) = if prefix.is_empty() {
        ("CHECKSTYLE:OFF", "CHECKSTYLE:ON")
    } else {
        ("// CHECKSTYLE:OFF", "// CHECKSTYLE:ON")
    };
    refuse_message(options, "messageFormat");
    Marks {
        within: if in_comments {
            comments(options)
        } else {
            Within::Lines
        },
        off: options.pattern("offCommentFormat", off),
        until: Until::On(options.pattern("onCommentFormat", on)),
        checks: format(options, "checkFormat").unwrap_or_default(),
        id: format(options, "idFormat"),
    }
}

const NEARBY: &str = "SUPPRESS CHECKSTYLE (\\w+)";

fn nearby_comment(options: &mut Options<'_>) -> Marks {
    refuse_message(options, "messageFormat");
    Marks {
        within: comments(options),
        off: options.pattern("commentFormat", NEARBY),
        until: reach(options, "influenceFormat"),
        checks: format(options, "checkFormat").unwrap_or_default(),
        id: format(options, "idFormat"),
    }
}

fn nearby_text(options: &mut Options<'_>) -> Marks {
    refuse_message(options, "messagePattern");
    Marks {
        within: Within::Lines,
        off: options.pattern("nearbyTextPattern", NEARBY),
        until: reach(options, "lineRange"),
        checks: format(options, "checkPattern").unwrap_or_default(),
        id: format(options, "idPattern"),
    }
}

fn refuse_message(options: &mut Options<'_>, name: &'static str) {
    if options.given(name).is_some() {
        options.refuse(name);
    }
}

fn reach(options: &mut Options<'_>, name: &'static str) -> Until {
    let lines = options.text(name, "0");
    if !is_filled(lines) && lines.parse::<i32>().is_err() {
        options.refuse(name);
    }
    Until::Lines(lines.to_owned())
}

impl Default for Format {
    fn default() -> Self {
        Self::Filled(String::new())
    }
}

fn is_filled(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes
        .windows(2)
        .any(|pair| pair[0] == b'$' && pair[1].is_ascii_digit())
}

fn format(options: &mut Options<'_>, name: &'static str) -> Option<Format> {
    let text = options.given(name)?;
    Some(if is_filled(text) {
        Format::Filled(text.to_owned())
    } else {
        Format::Fixed(options.compile(name, text))
    })
}

fn single(options: &mut Options<'_>, only_tree: bool) -> Filter {
    let mut attributes = vec!["files", "checks", "id"];
    if only_tree {
        attributes.extend(["message", "query"]);
    } else {
        refuse_message(options, "message");
        attributes.extend(["lines", "columns"]);
    }
    let values: HashMap<&str, String> = attributes
        .into_iter()
        .filter_map(|name| Some((name, options.given(name)?.to_owned())))
        .collect();
    let entries = if values.is_empty() {
        Vec::new()
    } else {
        vec![entry(options, &values, None)]
    };
    Filter::Entries { entries, only_tree }
}

fn entry(
    options: &mut Options<'_>,
    values: &HashMap<&str, String>,
    file: Option<&'static str>,
) -> Entry {
    let mut pattern = |name: &'static str| {
        let text = values.get(name)?;
        Some(options.compile(file.unwrap_or(name), text))
    };
    let checks = pattern("checks");
    let files = pattern("files").map(|files| {
        let windows = values.get("files").filter(|text| text.contains('/'));
        let windows = windows.and_then(|text| Pattern::new(&text.replace('/', "\\\\")));
        (files, windows)
    });
    let mut numbers = |name: &'static str| {
        let numbers = numbers(values.get(name)?);
        if numbers.is_none() {
            options.refuse(file.unwrap_or(name));
        }
        numbers
    };
    let columns = numbers("columns");
    let lines = numbers("lines");
    let query = values.get("query").and_then(|text| {
        let query = Query::parse(text);
        if query.is_none() {
            options.refuse(file.unwrap_or("query"));
        }
        query
    });
    let message = values.get("message");
    let quoted = message.and_then(|text| {
        let quoted = queries::quoted(text).filter(|_| query.is_some());
        if quoted.is_none() {
            options.refuse("message");
        }
        quoted
    });
    Entry {
        files,
        checks,
        id: values.get("id").cloned(),
        lines,
        columns,
        query,
        quoted,
    }
}

fn numbers(text: &str) -> Option<Vec<(i64, i64)>> {
    let words = text.split(',').map(str::trim);
    let mut numbers = Vec::new();
    for word in words.filter(|word| !word.is_empty()) {
        let (first, last) = word.split_once('-').unwrap_or((word, word));
        let parse = |text: &str| text.parse::<i32>().ok().map(i64::from);
        numbers.push((parse(first)?, parse(last)?));
    }
    Some(numbers)
}

fn entries(options: &mut Options<'_>, files: Files<'_>, only_tree: bool) -> Filter {
    let is_optional = options.flag("optional", false);
    let Some(name) = options.given("file") else {
        return Filter::Nothing;
    };
    let is_missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    let text = match files(name) {
        Ok(text) if !name.is_empty() => text,
        Err(error) if !name.is_empty() && is_optional && is_missing(&error) => {
            return Filter::Nothing;
        }
        _ => {
            options.refuse("file");
            return Filter::Nothing;
        }
    };
    let entries = read_entries(options, &text, only_tree).unwrap_or_else(|| {
        options.refuse("file");
        Vec::new()
    });
    Filter::Entries { entries, only_tree }
}

fn read_entries(options: &mut Options<'_>, xml: &str, only_tree: bool) -> Option<Vec<Entry>> {
    let mut reader = Reader::from_str(xml);
    let mut entries = Vec::new();
    let mut is_open = false;
    let mut layout = None;
    loop {
        let tag = match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) => tag,
            Event::DocType(text) => {
                layout = Some(Layout::parse(&text)?);
                continue;
            }
            Event::Eof => return is_open.then_some(entries),
            Event::GeneralRef(_) => return None,
            _ => continue,
        };
        let is_xpath = match tag.local_name().as_ref() {
            "suppressions" if !is_open => {
                is_open = true;
                continue;
            }
            "suppress" if is_open => false,
            "suppress-xpath" if is_open => true,
            _ => return None,
        };
        let names: &[&'static str] = if is_xpath {
            &["files", "checks", "id", "message", "query"]
        } else {
            &["files", "checks", "id", "lines", "columns", "message"]
        };
        let mut values = HashMap::new();
        for name in names {
            if let Some(value) = attribute(&tag, name) {
                _ = values.insert(*name, value);
            }
        }
        let is_strange = values.len() != tag.attributes().count();
        if is_strange || !layout.as_ref()?.allows(is_xpath, &values) {
            return None;
        }
        if !["checks", "id", "message"]
            .iter()
            .any(|name| values.contains_key(name))
        {
            return None;
        }
        let query = values.get("query");
        if query.is_some_and(|query| Query::parse(query).is_none()) {
            options.refuse("file");
        }
        if is_xpath != only_tree {
            continue;
        }
        entries.push(entry(options, &values, Some("file")));
    }
}

struct Layout {
    minor: u8,
    has_xpath: bool,
}

impl Layout {
    fn parse(text: &str) -> Option<Self> {
        let id = text.split_once("PUBLIC")?.1.trim_start();
        let id = id.strip_prefix('"')?.split_once('"')?.0;
        let id = id.strip_suffix("//EN")?;
        let has_xpath = matches!(
            id,
            "-//Checkstyle//DTD SuppressionXpathFilter Configuration 1.2"
                | "-//Checkstyle//DTD SuppressionXpathFilter Experimental Configuration 1.2"
        );
        let version = id
            .strip_prefix("-//Checkstyle//DTD SuppressionFilter Configuration ")
            .or_else(|| id.strip_prefix("-//Puppy Crawl//DTD Suppressions "));
        let minor = match version {
            Some("1.0") => 0,
            Some("1.1") => 1,
            Some("1.2") => 2,
            _ if has_xpath => 2,
            _ => return None,
        };
        Some(Self { minor, has_xpath })
    }

    fn allows(&self, is_xpath: bool, values: &HashMap<&str, String>) -> bool {
        let has = |name: &str| values.contains_key(name);
        let is_allowed = match self.minor {
            0 => has("files") && has("checks") && !has("id") && !has("message"),
            1 => has("files") && !has("message"),
            _ => true,
        };
        is_allowed && (self.has_xpath || !is_xpath)
    }
}

impl Filter {
    pub(super) fn excludes(&self, path: &str) -> bool {
        matches!(self, Self::Excluded(pattern) if finds_path(pattern, path))
    }

    pub(super) const fn opens_the_file(&self) -> bool {
        matches!(self, Self::Marks(marks) if matches!(marks.within, Within::Lines))
    }

    pub(super) const fn is_for_tree(&self) -> bool {
        matches!(
            self,
            Self::Entries {
                only_tree: true,
                ..
            } | Self::Marks(Marks {
                within: Within::Comments { .. },
                ..
            })
        )
    }

    pub(super) fn reads_only_names(&self) -> bool {
        let Self::Entries { entries, .. } = self else {
            return true;
        };
        let mut entries = entries.iter();
        entries.all(|entry| entry.id.is_none() && entry.quoted.is_none())
    }

    pub(super) fn is_clear_for(&self, subject: &Subject<'_>, format: Option<&str>) -> bool {
        let Self::Entries { entries, .. } = self else {
            return true;
        };
        entries.iter().all(|entry| {
            let quoted = entry.quoted.as_ref();
            let quoted = quoted.filter(|_| subject.is_tree && entry.names(subject));
            quoted.is_none_or(|quoted| format.is_some_and(|format| !quoted.is_match(format)))
        })
    }
}

fn finds_path(pattern: &Pattern, path: &str) -> bool {
    pattern.finds(path) || cfg!(windows) && pattern.finds(&path.replace('/', "\\"))
}

impl Entry {
    fn covers(&self, path: &str, subject: &Subject<'_>) -> bool {
        self.files.as_ref().is_none_or(|(files, windows)| {
            finds_path(files, path)
                || path.contains('\\') && windows.as_ref().is_some_and(|files| files.finds(path))
        }) && self.names(subject)
    }

    fn names(&self, subject: &Subject<'_>) -> bool {
        self.checks
            .as_ref()
            .is_none_or(|checks| checks.finds(subject.class))
            && self
                .id
                .as_ref()
                .is_none_or(|id| subject.id == Some(id.as_str()))
    }

    fn has(&self, (line, column): Place) -> bool {
        let is_in = |numbers: &Option<Vec<(i64, i64)>>, number: u32| {
            let mut numbers = numbers.iter().flatten();
            numbers.any(|(first, last)| (*first..=*last).contains(&i64::from(number)))
        };
        is_in(&self.lines, line) || is_in(&self.columns, column)
    }
}

#[derive(Clone, Copy)]
enum End {
    Next,
    Here,
    At(Place),
}

struct Mark {
    names: usize,
    start: Place,
    end: End,
}

#[derive(Default)]
struct Marked {
    only_tree: bool,
    names: Vec<(Pattern, Option<Pattern>)>,
    known: HashMap<(String, String), usize>,
    marks: Vec<Mark>,
}

pub(super) struct Active<'c> {
    path: &'c str,
    shown: Cow<'c, str>,
    filters: &'c [Filter],
    ranges: Vec<Annotated>,
    aliases: Vec<&'c (String, String)>,
    marked: Vec<Marked>,
    queried: Vec<Vec<Cached>>,
}

struct Annotated {
    names: Vec<String>,
    start: Place,
    end: Option<Place>,
}

fn annotated(source: &Source<'_, '_>) -> Vec<Annotated> {
    let place = |at: Ref| {
        let start = source.start(at);
        let first = offset(source.file.line_start(source.file.line_index(start)));
        let column = source.file.text(first, start).chars().count();
        (source.line(at), offset(column))
    };
    let mut all = Vec::new();
    for at in source.tree.walk() {
        let Some(list) = source
            .parent(at)
            .filter(|_| source.kind(at) == Kind::Annotation)
        else {
            continue;
        };
        let Some(target) = source.parent(list) else {
            continue;
        };
        let names = suppressed(source, at);
        if !names.is_empty() {
            all.push(Annotated {
                names,
                start: place(target),
                end: source.next(target).map(place),
            });
        }
    }
    all
}

fn suppressed(source: &Source<'_, '_>, annotation: Ref) -> Vec<String> {
    let name = source
        .child(annotation, Kind::Ident)
        .or_else(|| source.child(annotation, Kind::Dot));
    let name = name.map_or_else(String::new, |name| source.dotted(name));
    if name != "SuppressWarnings" && name != "java.lang.SuppressWarnings" {
        return Vec::new();
    }
    let pair = source
        .child(annotation, Kind::AnnotationMemberValuePair)
        .unwrap_or(annotation);
    let list = source
        .child(pair, Kind::AnnotationArrayInit)
        .unwrap_or(pair);
    let values = source
        .tree
        .children(list)
        .filter(|at| source.kind(*at) == Kind::Expr);
    values
        .filter_map(|value| constant(source, source.first(value)?))
        .collect()
}

fn constant(source: &Source<'_, '_>, value: Ref) -> Option<String> {
    let text = source.text(value);
    Some(
        match source.kind(value) {
            Kind::StringLiteral => text.strip_prefix('"')?.strip_suffix('"')?,
            Kind::TextBlockLiteralBegin => source.text(source.first(value)?).trim(),
            Kind::Ident => text,
            Kind::Dot => source.text(source.last(value)?),
            _ => return None,
        }
        .to_owned(),
    )
}

impl<'c> Active<'c> {
    pub(super) fn new(
        filters: &'c [Filter],
        source: &Source<'c, 'c>,
        shown: Cow<'c, str>,
    ) -> Result<Self, SyntaxError> {
        let mut active = Self {
            path: source.file.path,
            shown,
            filters,
            ranges: Vec::new(),
            aliases: Vec::new(),
            marked: Vec::new(),
            queried: Vec::new(),
        };
        let mut is_held = false;
        for filter in filters {
            let entries = match filter {
                Filter::Entries { entries, .. } => entries.as_slice(),
                _ => &[],
            };
            let queried = entries.iter().map(|_| Cached::default());
            active.queried.push(queried.collect());
            match filter {
                Filter::Holder(aliases) => {
                    is_held = true;
                    active.aliases.extend(aliases);
                }
                Filter::Marks(marks) => active.marked.push(marks.read(source.file)?),
                _ => {}
            }
        }
        if is_held
            && filters
                .iter()
                .any(|filter| matches!(filter, Filter::Annotations))
        {
            active.ranges = annotated(source);
        }
        Ok(active)
    }

    pub(super) fn hidden(&self, subject: &Subject<'_>) -> Hidden<'c> {
        let mut hidden = Hidden::default();
        for (filter, queried) in self.filters.iter().zip(&self.queried) {
            match filter {
                Filter::Severity { severity, accepts } => {
                    hidden.everything |= (Some(subject.severity) == *severity) != *accepts;
                }
                Filter::Entries { entries, only_tree } if subject.is_tree || !only_tree => {
                    let path = if *only_tree { self.path } else { &self.shown };
                    for (entry, cached) in entries.iter().zip(queried) {
                        if !entry.covers(path, subject) {
                            continue;
                        }
                        if let Some(query) = &entry.query {
                            let quoted = entry.quoted.as_ref();
                            let queried = Queried::new(query, quoted, Cached::clone(cached));
                            hidden.queried.push(queried);
                            continue;
                        }
                        hidden.everything |= entry.lines.is_none() && entry.columns.is_none();
                        hidden.entries.push(entry);
                    }
                }
                _ => {}
            }
        }
        if hidden.everything {
            return hidden;
        }
        for range in &self.ranges {
            if self.is_named(&range.names, subject) {
                let end = range.end.map_or(LAST, |(line, column)| (line, column + 1));
                hidden.places.push((range.start, end));
                let after = (end.0.saturating_add(1), 0);
                hidden.lines.push(((range.start.0, 0), after));
            }
        }
        for marked in &self.marked {
            if subject.is_tree || !marked.only_tree {
                marked.hide(subject, &mut hidden);
            }
        }
        merge(&mut hidden.places);
        merge(&mut hidden.lines);
        hidden
    }

    fn is_named(&self, names: &[String], subject: &Subject<'_>) -> bool {
        let class = subject.class.rsplit('.').next().unwrap_or_default();
        let simple = class.strip_suffix("Check").unwrap_or(class);
        let mut aliases = self.aliases.iter().rev();
        let alias =
            aliases.find(|(known, _)| [subject.class, class, simple].contains(&known.as_str()));
        let alias = alias.map_or(simple, |(_, alias)| alias);
        names.iter().any(|name| {
            let name = name.strip_prefix("checkstyle:").unwrap_or(name);
            let last = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
            let last = last.strip_suffix("check").unwrap_or(&last);
            name == "all"
                || subject.id == Some(name)
                || [alias, simple]
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(name))
                || last.eq_ignore_ascii_case(alias)
        })
    }
}

fn merge(spans: &mut Vec<(Place, Place)>) {
    spans.sort_unstable();
    spans.dedup_by(|next, last| {
        let is_joined = next.0 <= last.1;
        if is_joined {
            last.1 = last.1.max(next.1);
        }
        is_joined
    });
}

#[derive(Default)]
pub(super) struct Hidden<'c> {
    pub(super) everything: bool,
    entries: Vec<&'c Entry>,
    places: Vec<(Place, Place)>,
    lines: Vec<(Place, Place)>,
    queried: Vec<Queried<'c>>,
}

impl Hidden<'_> {
    pub(super) fn has(
        &self,
        finding: &Finding,
        subject: &Subject<'_>,
        source: &Source<'_, '_>,
    ) -> Result<bool, SyntaxError> {
        let place = (finding.line, finding.column.unwrap_or(0));
        let spans = if finding.column.is_some() {
            &self.places
        } else {
            &self.lines
        };
        let before = spans.partition_point(|(start, _)| *start <= place);
        let span = before.checked_sub(1).and_then(|last| spans.get(last));
        let is_hidden = self.everything
            || span.is_some_and(|(_, end)| place < *end)
            || self.entries.iter().any(|entry| entry.has(place));
        if is_hidden {
            return Ok(true);
        }
        for queried in &self.queried {
            if queried.has(place, subject, source)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl Marked {
    fn hide(&self, subject: &Subject<'_>, hidden: &mut Hidden<'_>) {
        let named: Vec<bool> = self
            .names
            .iter()
            .map(|(checks, id)| {
                checks.finds(subject.class)
                    && id
                        .as_ref()
                        .is_none_or(|format| subject.id.is_some_and(|id| format.finds(id)))
            })
            .collect();
        let marks = self.marks.iter();
        let mut marks = marks.filter(|mark| named[mark.names]).peekable();
        while let Some(mark) = marks.next() {
            let end = match mark.end {
                End::Next => marks.peek().map_or(LAST, |next| next.start),
                End::Here => continue,
                End::At(end) => end,
            };
            hidden.places.push((mark.start, end));
            hidden.lines.push((mark.start, end));
        }
    }
}

impl Marks {
    fn read(&self, file: &File<'_>) -> Result<Marked, SyntaxError> {
        let mut marked = Marked {
            only_tree: matches!(self.within, Within::Comments { .. }),
            ..Marked::default()
        };
        for (start, at, text) in self.within.texts(file) {
            let (groups, is_off) = match (self.off.groups(text), &self.until) {
                (Some(groups), _) => (groups, true),
                (None, Until::On(on)) => match on.groups(text) {
                    Some(groups) => (groups, false),
                    None => continue,
                },
                _ => continue,
            };
            let mark = self.mark(&mut marked, start, &groups, is_off);
            marked.marks.push(mark.ok_or_else(|| SyntaxError {
                offset: at,
                message: "The filter cannot read this comment".to_owned(),
            })?);
        }
        Ok(marked)
    }

    fn mark(
        &self,
        marked: &mut Marked,
        start: Place,
        groups: &[Option<&str>],
        is_off: bool,
    ) -> Option<Mark> {
        let names = marked.names(&self.checks, self.id.as_ref(), groups)?;
        let Until::Lines(reach) = &self.until else {
            let end = if is_off { End::Next } else { End::Here };
            return Some(Mark { names, start, end });
        };
        let other = i64::from(start.0) + i64::from(fill(reach, groups).parse::<i32>().ok()?);
        let other = u32::try_from(other.max(0)).ok()?;
        Some(Mark {
            names,
            start: (start.0.min(other), 0),
            end: End::At((start.0.max(other).saturating_add(1), 0)),
        })
    }
}

impl Marked {
    fn names(
        &mut self,
        checks: &Format,
        id: Option<&Format>,
        groups: &[Option<&str>],
    ) -> Option<usize> {
        let id_key = id.map_or_else(String::new, |id| id.key(groups));
        let key = (checks.key(groups), id_key);
        if let Some(index) = self.known.get(&key) {
            return Some(*index);
        }
        let id = match id {
            Some(id) => Some(id.pattern(&key.1)?),
            None => None,
        };
        self.names.push((checks.pattern(&key.0)?, id));
        _ = self.known.insert(key, self.names.len() - 1);
        Some(self.names.len() - 1)
    }
}

impl Format {
    fn key(&self, groups: &[Option<&str>]) -> String {
        match self {
            Self::Fixed(_) => String::new(),
            Self::Filled(text) => fill(text, groups),
        }
    }

    fn pattern(&self, key: &str) -> Option<Pattern> {
        match self {
            Self::Fixed(pattern) => Some(pattern.clone()),
            Self::Filled(_) => Pattern::new(key),
        }
    }
}

fn fill(text: &str, groups: &[Option<&str>]) -> String {
    let mut text = text.to_owned();
    for (index, group) in groups.iter().enumerate() {
        if let Some(group) = group {
            text = text.replace(&format!("${index}"), group);
        }
    }
    text
}

impl Within {
    fn texts<'s>(&self, file: &File<'s>) -> Vec<(Place, u32, &'s str)> {
        let Self::Comments { block, line } = self else {
            return lines(file);
        };
        let mut texts = Vec::new();
        for comment in file.single_comments(0, u32::MAX) {
            let is_block = file.text(comment.start, comment.end).starts_with("/*");
            if !(if is_block { *block } else { *line }) {
                continue;
            }
            for index in file.line_index(comment.start)..=file.line_index(comment.end) {
                let first = offset(file.line_start(index));
                let last = first + offset(file.line_text(index).len());
                let start = first.max(comment.start);
                let column = file.text(first, start).chars().count();
                let place = (offset(index + 1), offset(column));
                texts.push((place, start, file.text(start, last.min(comment.end))));
            }
        }
        texts
    }
}

fn offset(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn lines<'s>(file: &File<'s>) -> Vec<(Place, u32, &'s str)> {
    let count = file.line_count();
    let is_ended = file.line_text(count - 1).is_empty();
    (0..count - usize::from(is_ended))
        .map(|index| {
            let place = (offset(index + 1), 0);
            (place, offset(file.line_start(index)), file.line_text(index))
        })
        .collect()
}
