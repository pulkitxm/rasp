use std::collections::HashSet;
use std::ops::{Range, RangeInclusive};
use std::sync::LazyLock;

use regex::Regex;

const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];
const PRIVATE: RangeInclusive<char> = '\u{E000}'..='\u{F8FF}';
const JSX_TYPES: &[&str] = &["babel", "jsx", "tsx", "typescript"];

static FLUID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"</?f:[a-z]|\{f:[a-z]|\{namespace |typo3\.org/ns/").ok());
static FLUID_IN_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\{\s*(?:[\w.-]+\s*(?:\}|->)|[A-Za-z][\w.]*:[A-Za-z][\w.]*\()").ok()
});

pub(super) fn format_html<E>(
    name: &str,
    text: &str,
    format: impl Fn(&str) -> Result<String, E>,
) -> Result<String, E> {
    let fluid = is_fluid(name, text);
    if !has_html_tags(text, fluid) {
        return format(text);
    }
    let Some(hidden) =
        Marks::unused_in(text).and_then(|marks| Html::new(text, marks, fluid).hide())
    else {
        return Ok(text.to_owned());
    };
    let formatted = hidden.format(text, format)?;
    Ok(hidden
        .restore(&formatted)
        .unwrap_or_else(|| text.to_owned()))
}

fn is_fluid(name: &str, text: &str) -> bool {
    name.ends_with(".fluid.html") || FLUID.as_ref().is_some_and(|fluid| fluid.is_match(text))
}

fn has_html_tags(text: &str, fluid: bool) -> bool {
    let braces = if fluid { Braces::Fluid } else { Braces::Double };
    let mut tags = Tags::new(text);
    memchr::memchr_iter(b'{', text.as_bytes()).any(|at| tags.end(at, text.len(), braces).is_some())
}

pub(super) fn breaks_html<E>(text: &str, format: impl Fn(&str) -> Result<String, E>) -> bool {
    has_html_tags(text, is_fluid("", text))
        && format(text).is_ok_and(|plain| {
            format_html("", text, format)
                .ok()
                .is_none_or(|kept| kept != plain)
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Braces {
    None,
    Double,
    Fluid,
    FluidInCode,
}

const CLOSERS: [&str; 4] = ["%}", "#}", "}}}", "}}"];

#[derive(Debug, Clone, Copy, Default)]
struct Found {
    from: usize,
    at: Option<usize>,
    searched: bool,
}

struct Tags<'a> {
    text: &'a str,
    closers: [Found; CLOSERS.len()],
    pairs: Option<Vec<(usize, usize)>>,
}

impl<'a> Tags<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            closers: [Found::default(); CLOSERS.len()],
            pairs: None,
        }
    }

    fn end(&mut self, start: usize, limit: usize, braces: Braces) -> Option<usize> {
        let rest = self.text.get(start..limit)?;
        if !rest.starts_with('{') {
            return None;
        }
        let closer = if rest.starts_with("{%") {
            0
        } else if rest.starts_with("{#") {
            1
        } else if braces != Braces::None && rest.starts_with("{{{") {
            2
        } else if braces != Braces::None && rest.starts_with("{{") {
            3
        } else if braces == Braces::Fluid
            || braces == Braces::FluidInCode
                && FLUID_IN_CODE
                    .as_ref()
                    .is_some_and(|code| code.is_match(rest))
        {
            return self.balanced(start).filter(|end| *end <= limit);
        } else {
            return None;
        };
        let length = CLOSERS.get(closer)?.len();
        let end = self.closer(closer, start + length)? + length;
        (end <= limit).then_some(end)
    }

    fn closer(&mut self, closer: usize, from: usize) -> Option<usize> {
        let found = self.closers.get_mut(closer)?;
        if !found.searched || from < found.from || found.at.is_some_and(|at| at < from) {
            let at = self.text.get(from..)?.find(CLOSERS.get(closer)?);
            *found = Found {
                from,
                at: at.map(|at| from + at),
                searched: true,
            };
        }
        found.at
    }

    fn balanced(&mut self, start: usize) -> Option<usize> {
        let pairs = self.pairs.get_or_insert_with(|| pairs(self.text));
        let index = pairs.binary_search_by_key(&start, |(open, _)| *open).ok()?;
        pairs.get(index).map(|(_, close)| close + 1)
    }
}

fn pairs(text: &str) -> Vec<(usize, usize)> {
    let mut open = Vec::new();
    let mut pairs = Vec::new();
    for at in memchr::memchr2_iter(b'{', b'}', text.as_bytes()) {
        if text.as_bytes().get(at) == Some(&b'{') {
            open.push(at);
        } else if let Some(start) = open.pop() {
            pairs.push((start, at));
        }
    }
    pairs.sort_unstable();
    pairs
}

#[derive(Debug, Clone, Copy)]
struct Marks {
    open: char,
    close: char,
    fill: char,
}

impl Marks {
    fn unused_in(text: &str) -> Option<Self> {
        let used: HashSet<char> = text.chars().filter(|c| PRIVATE.contains(c)).collect();
        let mut unused = PRIVATE.filter(|private| !used.contains(private));
        Some(Self {
            open: unused.next()?,
            close: unused.next()?,
            fill: unused.next()?,
        })
    }

    fn placeholder(self, tag: &str, fill: char) -> String {
        let width = tag.lines().next().unwrap_or(tag).chars().count();
        std::iter::once(self.open)
            .chain(std::iter::repeat_n(fill, width.saturating_sub(2)))
            .chain(std::iter::once(self.close))
            .collect()
    }
}

struct Hidden<'a> {
    marks: Marks,
    text: String,
    tags: Vec<(&'a str, String)>,
}

impl<'a> Hidden<'a> {
    fn new(text: &str, marks: Marks) -> Self {
        Self {
            marks,
            text: String::with_capacity(text.len()),
            tags: Vec::new(),
        }
    }

    fn push_tag(&mut self, tag: &'a str, fill: char) {
        let placeholder = self.marks.placeholder(tag, fill);
        self.text.push_str(&placeholder);
        self.tags.push((tag, placeholder));
    }

    fn format<E>(
        &self,
        source: &str,
        format: impl Fn(&str) -> Result<String, E>,
    ) -> Result<String, E> {
        format(&self.text).map_err(|error| format(source).err().unwrap_or(error))
    }

    fn restore(&self, formatted: &str) -> Option<String> {
        let mut out = String::with_capacity(formatted.len());
        let mut rest = formatted;
        for (tag, placeholder) in &self.tags {
            let at = rest.find(self.marks.open)?;
            out.push_str(rest.get(..at)?);
            out.push_str(tag);
            rest = rest.get(at..)?.strip_prefix(placeholder.as_str())?;
        }
        out.push_str(rest);
        let marks = [self.marks.open, self.marks.close, self.marks.fill];
        (!out.contains(marks)).then_some(out)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Text,
    Comment,
    Name,
    Attributes { value_next: bool },
    Quoted { single: bool },
    Unquoted,
    Raw,
}

struct Html<'a> {
    source: &'a str,
    tags: Tags<'a>,
    hidden: Hidden<'a>,
    state: State,
    element: Range<usize>,
    attribute: Range<usize>,
    opening: Range<usize>,
    script_quote: Option<char>,
    raw_end: usize,
    fluid: bool,
}

impl<'a> Html<'a> {
    fn new(source: &'a str, marks: Marks, fluid: bool) -> Self {
        Self {
            source,
            tags: Tags::new(source),
            hidden: Hidden::new(source, marks),
            state: State::Text,
            element: 0..0,
            attribute: 0..0,
            opening: 0..0,
            script_quote: None,
            raw_end: source.len(),
            fluid,
        }
    }

    fn hide(mut self) -> Option<Hidden<'a>> {
        let mut at = 0;
        while let Some(next) = self.source.get(at..)?.chars().next() {
            let braces = self.braces();
            if let Some(end) = self.tags.end(at, self.raw_end, braces) {
                self.tag(at..end)?;
                at = end;
                continue;
            }
            let quoted = matches!(self.state, State::Quoted { .. });
            self.step(at, next);
            self.hidden.text.push(next);
            at += next.len_utf8();
            if !quoted && let Some(value) = self.templated_style(at) {
                at = value.end;
                let fill = if self.state == (State::Quoted { single: true }) {
                    '"'
                } else {
                    '}'
                };
                self.hidden.push_tag(self.source.get(value)?, fill);
            }
        }
        Some(self.hidden)
    }

    fn braces(&self) -> Braces {
        match (self.state == State::Raw, self.fluid) {
            (true, _) if self.in_jsx() => Braces::None,
            (_, false) => Braces::Double,
            (true, true) => Braces::FluidInCode,
            (false, true) => Braces::Fluid,
        }
    }

    fn tag(&mut self, range: Range<usize>) -> Option<()> {
        let tag = self.source.get(range.clone())?;
        let plain = self.hidden.marks.fill;
        let fill = match self.state {
            State::Unquoted | State::Attributes { value_next: true } => return None,
            State::Name => {
                let spaced = self
                    .source
                    .get(range.end..)?
                    .starts_with(|next: char| next.is_whitespace());
                if tag.starts_with("{{") || !spaced {
                    return None;
                }
                self.hidden.text.push(' ');
                self.state = State::Attributes { value_next: false };
                plain
            }
            State::Quoted { single: true } => '"',
            State::Raw if self.name_is(&self.element, "style") => {
                self.script_quote.map_or('}', opposite)
            }
            State::Raw => self.script_quote.map_or(plain, opposite),
            State::Text | State::Comment | State::Attributes { .. } | State::Quoted { .. } => plain,
        };
        self.hidden.push_tag(tag, fill);
        Some(())
    }

    fn templated_style(&mut self, start: usize) -> Option<Range<usize>> {
        let State::Quoted { single } = self.state else {
            return None;
        };
        if !self.name_is(&self.attribute, "style") {
            return None;
        }
        let quote = if single { '\'' } else { '"' };
        let mut at = start;
        let braces = self.braces();
        let mut templated = false;
        while let Some(next) = self.source.get(at..)?.chars().next() {
            if let Some(end) = self.tags.end(at, self.source.len(), braces) {
                templated = true;
                at = end;
            } else if next == quote {
                break;
            } else {
                at += next.len_utf8();
            }
        }
        templated.then_some(start..at)
    }

    fn step(&mut self, at: usize, next: char) {
        let rest = self.source.get(at..).unwrap_or_default();
        self.state = match self.state {
            State::Text if rest.starts_with("<!--") => State::Comment,
            State::Text if opens_tag(rest) => {
                self.opening = at..at;
                self.element = at + 1..at + 1;
                State::Name
            }
            State::Comment if rest.starts_with("-->") => State::Text,
            State::Name | State::Attributes { .. } | State::Unquoted if next == '>' => {
                self.leave_tag(at)
            }
            State::Name | State::Unquoted if next.is_whitespace() => {
                State::Attributes { value_next: false }
            }
            State::Name => {
                self.element.end = at + next.len_utf8();
                State::Name
            }
            State::Attributes { .. } if next == '=' => State::Attributes { value_next: true },
            State::Attributes { value_next } if next.is_whitespace() => {
                State::Attributes { value_next }
            }
            State::Attributes { value_next: true } if matches!(next, '"' | '\'') => State::Quoted {
                single: next == '\'',
            },
            State::Attributes { value_next: true } => State::Unquoted,
            State::Attributes { value_next: false } => {
                if self.attribute.end != at {
                    self.attribute.start = at;
                }
                self.attribute.end = at + next.len_utf8();
                State::Attributes { value_next: false }
            }
            State::Quoted { single } if next == if single { '\'' } else { '"' } => {
                State::Attributes { value_next: false }
            }
            State::Raw if self.closes_raw(rest) => {
                self.element = at + 1..at + 1;
                State::Name
            }
            State::Raw => {
                self.script_quote = quote_after(self.script_quote, next, || self.escaped(at));
                State::Raw
            }
            state => state,
        };
    }

    fn leave_tag(&mut self, at: usize) -> State {
        self.opening.end = at;
        self.script_quote = None;
        self.raw_end = self.source.len();
        if RAW_TEXT.iter().any(|raw| self.name_is(&self.element, raw)) {
            let raw = self.source.get(at..).unwrap_or_default();
            if let Some((close, _)) = raw
                .match_indices("</")
                .find(|(close, _)| self.closes_raw(raw.get(*close..).unwrap_or_default()))
            {
                self.raw_end = at + close;
            }
            State::Raw
        } else {
            State::Text
        }
    }

    fn name_is(&self, range: &Range<usize>, name: &str) -> bool {
        self.source
            .get(range.clone())
            .is_some_and(|found| found.eq_ignore_ascii_case(name))
    }

    fn closes_raw(&self, rest: &str) -> bool {
        let Some(name) = self.source.get(self.element.clone()) else {
            return false;
        };
        rest.strip_prefix("</")
            .and_then(|closing| closing.get(..name.len()))
            .is_some_and(|closing| closing.eq_ignore_ascii_case(name))
    }

    fn in_jsx(&self) -> bool {
        self.name_is(&self.element, "script")
            && self
                .source
                .get(self.opening.clone())
                .is_some_and(|tag| JSX_TYPES.iter().any(|kind| tag.contains(kind)))
    }

    fn escaped(&self, at: usize) -> bool {
        let before = self.source.as_bytes().get(..at).unwrap_or_default();
        before
            .iter()
            .rev()
            .take_while(|byte| **byte == b'\\')
            .count()
            % 2
            == 1
    }
}

fn opens_tag(rest: &str) -> bool {
    let name = rest.strip_prefix('<').unwrap_or_default();
    rest.starts_with('<')
        && name
            .strip_prefix('/')
            .unwrap_or(name)
            .starts_with(|first: char| first.is_ascii_alphabetic())
}

const fn opposite(quote: char) -> char {
    match quote {
        '\'' => '"',
        _ => '\'',
    }
}

fn quote_after(open: Option<char>, next: char, escaped: impl Fn() -> bool) -> Option<char> {
    match (open, next) {
        (Some('`'), '`') if !escaped() => None,
        (Some('`'), _) => open,
        (_, '\n') => None,
        (Some(quote), _) if quote == next && !escaped() => None,
        (None, '"' | '\'' | '`') => Some(next),
        _ => open,
    }
}
