use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialect {
    Html,
    Template,
    Angular,
    Vue,
    Svelte,
    Astro,
    Jsx,
    Markdown,
}

impl Dialect {
    pub(crate) fn detect(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next()?.to_ascii_lowercase();
        if name.ends_with(".component.html") {
            return Some(Self::Angular);
        }
        Some(match name.rsplit_once('.')?.1 {
            "html" | "htm" | "njk" | "jinja" | "jinja2" | "j2" | "twig" | "liquid" | "hbs"
            | "handlebars" | "mustache" | "vto" | "ejs" | "erb" | "gohtml" | "gotmpl" | "tmpl"
            | "templ" | "tera" | "eta" | "tpl" => Self::Template,
            "vue" => Self::Vue,
            "svelte" => Self::Svelte,
            "astro" => Self::Astro,
            "jsx" | "tsx" | "js" | "mjs" | "ts" | "mts" => Self::Jsx,
            "md" | "mdx" | "markdown" => Self::Markdown,
            _ => return None,
        })
    }

    const fn braces(self) -> bool {
        matches!(self, Self::Svelte | Self::Astro)
    }

    const fn placeholders(self) -> bool {
        matches!(
            self,
            Self::Template | Self::Angular | Self::Vue | Self::Markdown
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Empty,
    Static(String),
    Dynamic,
}

impl Value {
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Empty => Some(""),
            Self::Static(text) => Some(text),
            Self::Dynamic => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attr {
    pub(crate) name: String,
    pub(crate) name_span: Range<usize>,
    pub(crate) value: Value,
    pub(crate) value_span: Option<Range<usize>>,
    pub(crate) span: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) fixed: String,
    pub(crate) dynamic: bool,
}

const TEXT_LIMIT: usize = 400;

impl Text {
    pub(crate) fn push(&mut self, text: &str) {
        for word in text.split_whitespace() {
            if self.fixed.len() > TEXT_LIMIT {
                self.dynamic = true;
                return;
            }
            if !self.fixed.is_empty() {
                self.fixed.push(' ');
            }
            self.fixed.push_str(word);
        }
    }

    const fn is_full(&self) -> bool {
        self.dynamic && self.fixed.len() > TEXT_LIMIT
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) name: String,
    pub(crate) span: Range<usize>,
    pub(crate) name_end: usize,
    pub(crate) attrs: Vec<Attr>,
    pub(crate) open_ended: bool,
    pub(crate) conditional: bool,
    pub(crate) text: Text,
    pub(crate) parent: Option<usize>,
    pub(crate) close: Option<usize>,
}

impl Tag {
    pub(crate) fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|attr| attr.name == name)
    }

    fn vary_between(&mut self, first: usize, last: usize) {
        self.conditional = true;
        for attr in &mut self.attrs {
            if attr.span.end > first && attr.span.start < last {
                attr.value = Value::Dynamic;
            }
        }
    }

    pub(crate) fn insert_at(&self, source: &str) -> usize {
        if self.conditional {
            let tag = source.get(self.span.clone()).unwrap_or_default();
            let open = tag.strip_suffix('>').unwrap_or(tag);
            let open = open.strip_suffix('/').unwrap_or(open);
            return self.span.start + open.trim_end().len();
        }
        self.attrs
            .last()
            .map_or(self.name_end, |attr| attr.span.end)
    }
}

const RAW: [&str; 9] = [
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "noscript",
];

pub(crate) const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

#[derive(Debug)]
enum Frame {
    Element { tag: usize, foreign: bool },
    Expression { depth: usize },
}

struct Scanner<'s> {
    source: &'s str,
    bytes: &'s [u8],
    dialect: Dialect,
    texts: bool,
    tags: Vec<Tag>,
    frames: Vec<Frame>,
    varied: usize,
    full: usize,
    comment: Range<usize>,
}

pub(crate) fn scan(source: &str, dialect: Dialect) -> Vec<Tag> {
    run(source, dialect, true)
}

pub(crate) fn scan_page(source: &str) -> Vec<Tag> {
    run(source, Dialect::Html, false)
}

fn run(source: &str, dialect: Dialect, texts: bool) -> Vec<Tag> {
    if dialect == Dialect::Jsx {
        return Vec::new();
    }
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        dialect,
        texts,
        tags: Vec::new(),
        frames: Vec::new(),
        varied: 0,
        full: 0,
        comment: 0..0,
    };
    scanner.all();
    scanner.tags
}

pub(crate) fn front_matter_end(source: &str) -> usize {
    let blank = |c: char| c.is_whitespace() || c == '\u{feff}';
    let start = source.len() - source.trim_start_matches(blank).len();
    let Some(body) = source
        .get(start..)
        .and_then(|rest| rest.strip_prefix("---"))
    else {
        return 0;
    };
    memchr::memmem::find(body.as_bytes(), b"\n---").map_or(0, |end| start + 3 + end + 4)
}

fn ends_with(open: &str, next: &str) -> bool {
    match open {
        "li" => next == "li",
        "dt" | "dd" => matches!(next, "dt" | "dd"),
        "option" => matches!(next, "option" | "optgroup"),
        "td" | "th" => matches!(next, "td" | "th" | "tr" | "tbody" | "tfoot"),
        "tr" => matches!(next, "tr" | "tbody" | "tfoot"),
        "thead" | "tbody" => matches!(next, "tbody" | "tfoot"),
        "head" => next == "body" || ENDS_PARAGRAPH.contains(&next),
        "p" => ENDS_PARAGRAPH.contains(&next),
        _ => false,
    }
}

const ENDS_PARAGRAPH: [&str; 36] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "tbody",
    "td",
    "th",
    "tr",
    "ul",
];

fn item_text(line: &str) -> Option<&str> {
    let line = line.trim_start_matches([' ', '\t', '>']);
    let marker = line.strip_prefix(['-', '*', '+']).or_else(|| {
        line.trim_start_matches(|c: char| c.is_ascii_digit())
            .strip_prefix(['.', ')'])
            .filter(|_| line.starts_with(|c: char| c.is_ascii_digit()))
    })?;
    (marker.is_empty() || marker.starts_with([' ', '\t'])).then_some(marker)
}

fn opens_a_line(before: &str) -> bool {
    let mut left = before;
    while let Some(rest) = item_text(left) {
        left = rest;
    }
    left.trim_start_matches([' ', '\t', '>']).is_empty()
}

fn below_item(before: &str) -> bool {
    const FAR: usize = 200;
    let mut left_margin = false;
    for line in before.lines().rev().take(FAR) {
        if line.trim().is_empty() {
            if left_margin {
                return false;
            }
        } else if item_text(line).is_some() {
            return true;
        } else {
            left_margin |= !line.starts_with([' ', '\t']);
        }
    }
    before.lines().nth(FAR).is_some()
}

const fn is_name(byte: u8) -> bool {
    !byte.is_ascii_whitespace() && byte != b'/' && byte != b'>'
}

impl Scanner<'_> {
    fn byte(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    fn at(&self, at: usize, text: &str) -> bool {
        self.bytes
            .get(at..)
            .is_some_and(|rest| rest.starts_with(text.as_bytes()))
    }

    fn after(&self, at: usize, needle: &str) -> usize {
        self.bytes
            .get(at..)
            .and_then(|rest| memchr::memmem::find(rest, needle.as_bytes()))
            .map_or(self.bytes.len(), |found| at + found + needle.len())
    }

    fn placeholder_end(&self, at: usize) -> Option<usize> {
        if self.dialect == Dialect::Markdown && self.at(at, "{/*") {
            return Some(self.after(at + 3, "*/}"));
        }
        if !self.dialect.placeholders() {
            return None;
        }
        if let Some(end) = self.liquid_comment_end(at) {
            return Some(end);
        }
        [
            ("{{!--", "--}}"),
            ("{{/*", "*/}}"),
            ("{{", "}}"),
            ("{%", "%}"),
            ("{#", "#}"),
            ("<%", "%>"),
            ("<?", "?>"),
        ]
        .into_iter()
        .find(|(open, _)| self.at(at, open))
        .map(|(open, close)| self.after(at + open.len(), close))
    }

    fn liquid_comment_end(&self, at: usize) -> Option<usize> {
        if !self.at(at, "{%") {
            return None;
        }
        let inner = at + 2 + usize::from(self.byte(at + 2) == Some(b'-'));
        self.source
            .get(inner..)?
            .trim_start()
            .strip_prefix("comment")?
            .starts_with([' ', '-', '%'])
            .then(|| self.after(self.after(inner, "endcomment"), "%}"))
    }

    fn all(&mut self) {
        let mut at = if matches!(
            self.dialect,
            Dialect::Astro | Dialect::Template | Dialect::Markdown
        ) {
            front_matter_end(self.source)
        } else {
            0
        };
        while at < self.bytes.len() {
            at = if matches!(self.frames.last(), Some(Frame::Expression { .. })) {
                self.expression(at)
            } else {
                self.markup(at)
            };
        }
    }

    fn parent(&self) -> Option<(usize, bool)> {
        self.frames.iter().rev().find_map(|frame| match frame {
            Frame::Element { tag, foreign } => Some((*tag, *foreign)),
            Frame::Expression { .. } => None,
        })
    }

    fn open_after(&self, first: usize) -> Vec<usize> {
        self.frames
            .get(first..)
            .unwrap_or_default()
            .iter()
            .filter_map(|frame| match frame {
                Frame::Element { tag, .. } => Some(*tag),
                Frame::Expression { .. } => None,
            })
            .collect()
    }

    fn end_frames(&mut self, left: usize) {
        self.frames.truncate(left);
        self.varied = self.varied.min(left);
        self.full = self.full.min(left);
    }

    fn say(&mut self, text: Range<usize>) {
        let raw = self.source.get(text).unwrap_or_default();
        if !self.texts || raw.trim().is_empty() {
            return;
        }
        let decoded = decode(raw);
        for tag in self.open_after(self.full) {
            if let Some(tag) = self.tags.get_mut(tag) {
                match &decoded {
                    Some(text) => tag.text.push(text),
                    None => tag.text.dynamic = true,
                }
            }
        }
        while self.frames.get(self.full).is_some_and(|frame| match frame {
            Frame::Element { tag, .. } => self.tags.get(*tag).is_none_or(|tag| tag.text.is_full()),
            Frame::Expression { .. } => true,
        }) {
            self.full += 1;
        }
    }

    fn vary(&mut self) {
        for tag in self.open_after(self.varied) {
            if let Some(tag) = self.tags.get_mut(tag) {
                tag.text.dynamic = true;
            }
        }
        self.varied = self.frames.len();
    }

    fn end_implied(&mut self, next: &str) {
        if !matches!(
            self.dialect,
            Dialect::Html | Dialect::Template | Dialect::Markdown
        ) {
            return;
        }
        while let Some(Frame::Element { tag, .. }) = self.frames.last()
            && self
                .tags
                .get(*tag)
                .is_some_and(|open| ends_with(&open.name, next))
        {
            self.end_frames(self.frames.len() - 1);
        }
    }

    fn markup(&mut self, at: usize) -> usize {
        if let Some(end) = self.placeholder_end(at) {
            self.vary();
            return end;
        }
        if let Some(end) = self.code_block_end(at) {
            return end;
        }
        match self.byte(at) {
            Some(b'<') => self.angle(at),
            Some(b'{') if self.dialect == Dialect::Astro => {
                self.vary();
                self.frames.push(Frame::Expression { depth: 0 });
                at + 1
            }
            Some(b'{') if self.dialect == Dialect::Svelte => {
                self.vary();
                self.braces_end(at)
            }
            Some(b'\\') if self.dialect == Dialect::Markdown && self.at(at + 1, "`") => {
                self.say(at + 1..at + 2);
                at + 2
            }
            Some(b'`') if self.dialect == Dialect::Markdown => self.code_end(at),
            _ => {
                let end = self
                    .bytes
                    .get(at + 1..)
                    .and_then(|rest| {
                        rest.iter().position(|b| {
                            matches!(b, b'<' | b'{')
                                || (matches!(b, b'`' | b'\n' | b'\\') && self.ticks())
                        })
                    })
                    .map_or(self.bytes.len(), |next| at + 1 + next);
                self.say(at..end);
                end
            }
        }
    }

    fn ticks(&self) -> bool {
        self.dialect == Dialect::Markdown
    }

    fn code_block_end(&self, at: usize) -> Option<usize> {
        if self.dialect != Dialect::Markdown {
            return None;
        }
        let start = match at {
            0 => 0,
            _ if self.byte(at) == Some(b'\n') => at + 1,
            _ => return None,
        };
        let rest = self.source.get(start..)?;
        let line = rest.lines().next()?;
        let indented = |line: &str| line.starts_with("    ") || line.starts_with('\t');
        if line.trim_start().starts_with("~~~") && !indented(line) {
            return Some(self.after(start + line.len(), "\n~~~"));
        }
        let before = self.source.get(..at)?;
        let blank_before = before
            .rsplit('\n')
            .next()
            .is_none_or(|line| line.trim().is_empty());
        if !blank_before || !indented(line) || line.trim().is_empty() || below_item(before) {
            return None;
        }
        let length: usize = rest
            .split_inclusive('\n')
            .take_while(|line| indented(line) || line.trim().is_empty())
            .map(str::len)
            .sum();
        let end = start + length;
        Some(if self.source.get(..end)?.ends_with('\n') {
            end - 1
        } else {
            end
        })
    }

    fn code_end(&self, at: usize) -> usize {
        let ticks = |text: &str| text.bytes().take_while(|b| *b == b'`').count();
        let rest = self.source.get(at..).unwrap_or_default();
        let run = ticks(rest);
        let inner = rest.get(run..).unwrap_or_default();
        let line = self.source.get(..at).unwrap_or_default().rsplit('\n');
        let fenced = run >= 3
            && line.take(1).all(opens_a_line)
            && !inner.lines().next().unwrap_or_default().contains('`');
        let mut next = at + run;
        for (number, line) in inner.split_inclusive('\n').enumerate() {
            if fenced {
                let text = line.trim_start_matches([' ', '\t', '>']);
                let closing = ticks(text);
                next += line.len();
                if number > 0 && closing >= run && text.trim().len() == closing {
                    return next - line.len() + line.trim_end().len();
                }
                continue;
            }
            if number > 0 && line.trim().is_empty() {
                break;
            }
            let mut from = 0;
            while let Some(found) = line.get(from..).and_then(|line| line.find('`')) {
                let closing = ticks(line.get(from + found..).unwrap_or_default());
                from += found + closing;
                if closing == run {
                    return next + from;
                }
            }
            next += line.len();
        }
        if fenced { self.bytes.len() } else { at + run }
    }

    fn angle(&mut self, at: usize) -> usize {
        if self.at(at, "<!--") {
            return if self.at(at + 4, ">") {
                at + 5
            } else if self.at(at + 4, "->") {
                at + 6
            } else {
                self.after(at + 4, "-->")
            };
        }
        match self.byte(at + 1) {
            Some(b'!' | b'?') => self.after(at + 1, ">"),
            Some(b'/') => {
                let end = self.after(at + 2, ">");
                let name = self
                    .source
                    .get(at + 2..end)
                    .unwrap_or_default()
                    .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                    .next()
                    .unwrap_or_default();
                self.close(name, at);
                end
            }
            Some(b'>') if self.dialect == Dialect::Astro => at + 2,
            Some(first) if first.is_ascii_alphabetic() => self.element(at),
            _ => {
                self.say(at..at + 1);
                at + 1
            }
        }
    }

    fn close(&mut self, name: &str, at: usize) {
        let found = self
            .frames
            .iter()
            .rposition(|frame| match frame {
                Frame::Element { tag, .. } => self
                    .tags
                    .get(*tag)
                    .is_some_and(|tag| tag.name.eq_ignore_ascii_case(name)),
                Frame::Expression { .. } => true,
            })
            .filter(|index| matches!(self.frames.get(*index), Some(Frame::Element { .. })));
        if let Some(index) = found {
            if let Some(Frame::Element { tag, .. }) = self.frames.get(index)
                && let Some(tag) = self.tags.get_mut(*tag)
            {
                tag.close = Some(at);
            }
            self.end_frames(index);
        }
    }

    fn element(&mut self, at: usize) -> usize {
        let name_end = self
            .bytes
            .get(at + 1..)
            .and_then(|rest| rest.iter().position(|b| !is_name(*b)))
            .map_or(self.bytes.len(), |length| at + 1 + length);
        let raw_name = self.source.get(at + 1..name_end).unwrap_or_default();
        let name = if matches!(
            self.dialect,
            Dialect::Html | Dialect::Template | Dialect::Angular
        ) {
            raw_name.to_ascii_lowercase()
        } else {
            raw_name.to_owned()
        };
        self.end_implied(&name);
        let above = self.parent();
        let mut tag = Tag {
            name,
            span: at..self.bytes.len(),
            name_end,
            attrs: Vec::new(),
            open_ended: false,
            conditional: false,
            text: Text::default(),
            parent: above.map(|(tag, _)| tag),
            close: None,
        };
        let Some((end, closed)) = self.attributes(name_end, &mut tag) else {
            return self.bytes.len();
        };
        tag.span.end = end;
        let foreign = above.is_some_and(|(_, foreign)| foreign);
        let raw = RAW.contains(&tag.name.as_str()) && !foreign;
        let leaf = VOID.contains(&tag.name.as_str())
            || (closed && (self.dialect != Dialect::Html || foreign));
        let index = self.tags.len();
        if tag.name == "slot" || tag.name.starts_with(|c: char| c.is_ascii_uppercase()) {
            self.vary();
        }
        let name = tag.name.clone();
        self.tags.push(tag);
        if leaf {
            return end;
        }
        self.frames.push(Frame::Element {
            tag: index,
            foreign: match name.as_str() {
                "svg" | "math" => true,
                "foreignObject" | "foreignobject" | "desc" => false,
                _ => foreign,
            },
        });
        if raw {
            let close = self.raw_end(end, &name);
            self.raw_text(&name, end..close);
            self.close(&name, close);
            return self.after(close, ">");
        }
        end
    }

    fn raw_end(&self, from: usize, name: &str) -> usize {
        let rest = self.bytes.get(from..).unwrap_or_default();
        memchr::memmem::find_iter(rest, b"</")
            .find(|found| {
                rest.get(found + 2..found + 2 + name.len())
                    .is_some_and(|text| text.eq_ignore_ascii_case(name.as_bytes()))
                    && rest
                        .get(found + 2 + name.len())
                        .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
            })
            .map_or(self.bytes.len(), |found| from + found)
    }

    fn raw_text(&mut self, name: &str, span: Range<usize>) {
        if !matches!(name, "title" | "textarea") {
            return;
        }
        let text = self.source.get(span.clone()).unwrap_or_default();
        let dynamic = (self.dialect.placeholders()
            && ["{{", "{%", "<%", "<?"].iter().any(|m| text.contains(m)))
            || (self.dialect.braces() && text.contains('{'));
        if dynamic {
            self.vary();
        } else {
            self.say(span);
        }
    }

    fn attributes(&self, from: usize, tag: &mut Tag) -> Option<(usize, bool)> {
        let mut at = from;
        let mut first = None;
        let mut last = from;
        loop {
            if let Some(end) = self.placeholder_end(at) {
                tag.open_ended = true;
                first = first.or(Some(at));
                last = at;
                at = end;
                continue;
            }
            let closed = match self.byte(at)? {
                b'>' => Some((at + 1, false)),
                b'/' if self.byte(at + 1) == Some(b'>') => Some((at + 2, true)),
                _ => None,
            };
            if closed.is_some() {
                if let Some(first) = first {
                    tag.vary_between(first, last);
                }
                return closed;
            }
            match self.byte(at)? {
                b'/' => at += 1,
                b if b.is_ascii_whitespace() => at += 1,
                b'{' if self.dialect.braces() => at = self.braced_attribute(at, tag),
                _ => at = self.attribute(at, tag),
            }
        }
    }

    fn braced_attribute(&self, at: usize, tag: &mut Tag) -> usize {
        let end = self.braces_end(at);
        let inner = self
            .source
            .get(at + 1..end.saturating_sub(1))
            .unwrap_or_default()
            .trim();
        if !inner.is_empty()
            && inner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
        {
            tag.attrs.push(Attr {
                name: inner.to_owned(),
                name_span: at..end,
                value: Value::Dynamic,
                value_span: None,
                span: at..end,
            });
        } else if !inner.starts_with("/*") {
            tag.open_ended = true;
        }
        end
    }

    fn attribute(&self, at: usize, tag: &mut Tag) -> usize {
        let mut name_end = at + 1;
        while self.byte(name_end).is_some_and(|b| is_name(b) && b != b'=')
            && self.placeholder_end(name_end).is_none()
        {
            name_end += 1;
        }
        if self.placeholder_end(name_end).is_some() {
            tag.open_ended = true;
        }
        let mut next = name_end;
        while self.byte(next).is_some_and(|b| b.is_ascii_whitespace()) {
            next += 1;
        }
        let raw = self.source.get(at..name_end).unwrap_or_default();
        let (value, value_span, end) = if self.byte(next) == Some(b'=') {
            let mut from = next + 1;
            while self.byte(from).is_some_and(|b| b.is_ascii_whitespace()) {
                from += 1;
            }
            let (value, end) = self.value(from);
            (value, Some(from..end), end)
        } else {
            (Value::Empty, None, name_end)
        };
        let Some((name, dynamic)) = self.attribute_name(raw, tag) else {
            return end;
        };
        if tag.attr(&name).is_some_and(|before| {
            before.value != Value::Dynamic && !dynamic && value != Value::Dynamic
        }) {
            return end;
        }
        tag.attrs.push(Attr {
            name,
            name_span: at..name_end,
            value: if dynamic { Value::Dynamic } else { value },
            value_span,
            span: at..end,
        });
        end
    }

    fn attribute_name(&self, raw: &str, tag: &mut Tag) -> Option<(String, bool)> {
        let lower = raw.to_ascii_lowercase();
        match self.dialect {
            Dialect::Vue => {
                if lower == "v-bind" {
                    tag.open_ended = true;
                    return None;
                }
                if matches!(lower.as_str(), "v-html" | "v-text") {
                    tag.text.dynamic = true;
                    return None;
                }
                if lower.starts_with('@') || lower.starts_with('#') || lower.starts_with("v-on:") {
                    return None;
                }
                if let Some(name) = lower
                    .strip_prefix("v-bind:")
                    .or_else(|| lower.strip_prefix(':'))
                {
                    if name.starts_with('[') {
                        tag.open_ended = true;
                        return None;
                    }
                    let name = name.split('.').next().unwrap_or_default();
                    return Some((name.to_owned(), true));
                }
                if lower.starts_with("v-") {
                    return None;
                }
            }
            Dialect::Svelte => {
                if lower.starts_with("on:")
                    || lower.starts_with("use:")
                    || lower.starts_with("transition:")
                    || lower.starts_with("in:")
                    || lower.starts_with("out:")
                    || lower.starts_with("animate:")
                {
                    return None;
                }
                if lower.starts_with("class:") {
                    return Some(("class".to_owned(), true));
                }
                if lower.starts_with("style:") {
                    return Some(("style".to_owned(), true));
                }
                if let Some(name) = lower.strip_prefix("bind:") {
                    return Some((name.to_owned(), true));
                }
            }
            Dialect::Astro => {
                if lower == "class:list" {
                    return Some(("class".to_owned(), true));
                }
                if lower == "set:html" || lower == "set:text" {
                    tag.text.dynamic = true;
                    return None;
                }
                if lower.contains(':') && !lower.starts_with("xml") && !lower.starts_with("xlink") {
                    return None;
                }
            }
            Dialect::Angular => {
                if lower.starts_with('(') || lower.starts_with('*') || lower.starts_with('#') {
                    return None;
                }
                if let Some(name) = lower
                    .strip_prefix('[')
                    .and_then(|name| name.strip_suffix(']'))
                {
                    let name = name.strip_prefix("attr.").unwrap_or(name);
                    let name = name.split('.').next().unwrap_or_default();
                    return Some((name.to_owned(), true));
                }
            }
            Dialect::Html | Dialect::Template | Dialect::Jsx | Dialect::Markdown => {}
        }
        Some((lower, false))
    }

    fn value(&self, from: usize) -> (Value, usize) {
        match self.byte(from) {
            Some(quote @ (b'"' | b'\'')) => {
                let mut at = from + 1;
                let mut dynamic = false;
                loop {
                    if let Some(end) = self.placeholder_end(at) {
                        dynamic = true;
                        at = end;
                        continue;
                    }
                    match self.byte(at) {
                        None => return (Value::Dynamic, self.bytes.len()),
                        Some(b) if b == quote => break,
                        Some(b'{') if self.dialect == Dialect::Svelte => {
                            dynamic = true;
                            at = self.braces_end(at);
                        }
                        Some(_) => at += 1,
                    }
                }
                let text = self.source.get(from + 1..at).unwrap_or_default();
                (fixed(text, dynamic), at + 1)
            }
            Some(b'{') if self.dialect.braces() => {
                let end = self.braces_end(from);
                let inner = self
                    .source
                    .get(from + 1..end.saturating_sub(1))
                    .unwrap_or_default();
                (literal(inner), end)
            }
            Some(b'`') if self.dialect == Dialect::Astro => (Value::Dynamic, self.string_end(from)),
            _ => {
                let mut at = from;
                let mut dynamic = false;
                while let Some(byte) = self.byte(at) {
                    if let Some(end) = self.placeholder_end(at) {
                        dynamic = true;
                        at = end;
                        continue;
                    }
                    if byte.is_ascii_whitespace() || byte == b'>' {
                        break;
                    }
                    at += 1;
                }
                let text = self.source.get(from..at).unwrap_or_default();
                (fixed(text, dynamic), at)
            }
        }
    }

    fn string_end(&self, at: usize) -> usize {
        let Some(quote) = self.byte(at) else {
            return self.bytes.len();
        };
        let mut next = at + 1;
        while let Some(byte) = self.byte(next) {
            match byte {
                b'\\' => next += 2,
                b'$' if quote == b'`' && self.byte(next + 1) == Some(b'{') => {
                    next = self.braces_end(next + 1);
                }
                b'\n' if quote != b'`' => return next,
                b if b == quote => return next + 1,
                _ => next += 1,
            }
        }
        self.bytes.len()
    }

    fn braces_end(&self, at: usize) -> usize {
        let mut depth = 0_usize;
        let mut next = at;
        while let Some(byte) = self.byte(next) {
            match byte {
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return next + 1;
                    }
                }
                b'"' | b'\'' | b'`' => {
                    next = self.string_end(next);
                    continue;
                }
                b'/' if self.at(next, "/*") => {
                    next = self.after(next + 2, "*/");
                    continue;
                }
                _ => {}
            }
            next += 1;
        }
        self.bytes.len()
    }

    fn expression(&mut self, at: usize) -> usize {
        let Some(byte) = self.byte(at) else {
            return self.bytes.len();
        };
        match byte {
            b'"' | b'\'' | b'`' => self.string_end(at),
            b'/' if self.at(at, "/*") => self.comment(at, "*/"),
            b'/' if self.at(at, "//") => self.comment(at, "\n"),
            b'{' => {
                if let Some(Frame::Expression { depth }) = self.frames.last_mut() {
                    *depth += 1;
                }
                at + 1
            }
            b'}' => {
                match self.frames.last_mut() {
                    Some(Frame::Expression { depth }) if *depth > 0 => *depth -= 1,
                    _ => _ = self.frames.pop(),
                }
                at + 1
            }
            b'<' if self
                .byte(at + 1)
                .is_some_and(|next| next.is_ascii_alphabetic())
                && self.starts_element(at) =>
            {
                self.element(at)
            }
            _ => at + 1,
        }
    }

    fn before_comments(&self, at: usize) -> usize {
        let between = self.source.get(self.comment.end..at).unwrap_or_default();
        if self.comment.is_empty() || !between.trim().is_empty() {
            at
        } else {
            self.comment.start
        }
    }

    fn comment(&mut self, at: usize, close: &str) -> usize {
        let end = self.after(at + 2, close);
        self.comment = self.before_comments(at)..end;
        end
    }

    fn starts_element(&self, at: usize) -> bool {
        let before = self
            .source
            .get(..self.before_comments(at))
            .unwrap_or_default()
            .trim_end();
        before.ends_with("return")
            || before
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '$' | ')' | ']')))
    }
}

fn fixed(text: &str, dynamic: bool) -> Value {
    if dynamic {
        return Value::Dynamic;
    }
    decode(text).map_or(Value::Dynamic, Value::Static)
}

pub(crate) fn literal(expression: &str) -> Value {
    let text = expression.trim();
    if text.parse::<f64>().is_ok() || text == "true" {
        return Value::Static(text.to_owned());
    }
    for quote in ['"', '\'', '`'] {
        if let Some(inner) = text
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
            && !inner.contains(quote)
            && !inner.contains('\\')
            && !(quote == '`' && inner.contains("${"))
        {
            return Value::Static(inner.to_owned());
        }
    }
    Value::Dynamic
}

pub(crate) fn decode(text: &str) -> Option<String> {
    if !text.contains('&') {
        return Some(text.to_owned());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let known = [
            ("amp;", '&'),
            ("lt;", '<'),
            ("gt;", '>'),
            ("quot;", '"'),
            ("apos;", '\''),
            ("nbsp;", '\u{a0}'),
            ("copy;", '\u{a9}'),
        ]
        .into_iter()
        .find_map(|(name, c)| after.strip_prefix(name).map(|rest| (c, rest)));
        if let Some((c, tail)) = known {
            out.push(c);
            rest = tail;
            continue;
        }
        if let Some(numeric) = after.strip_prefix('#') {
            let (digits, tail) = numeric.split_once(';')?;
            let code = digits.strip_prefix(['x', 'X']).map_or_else(
                || digits.parse().ok(),
                |hex| u32::from_str_radix(hex, 16).ok(),
            )?;
            out.push(char::from_u32(code)?);
            rest = tail;
            continue;
        }
        if after
            .split_once(';')
            .is_some_and(|(name, _)| name.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            return None;
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{Dialect, Tag, Value, decode, scan};

    fn names(tags: &[Tag]) -> Vec<&str> {
        tags.iter().map(|tag| tag.name.as_str()).collect()
    }

    #[test]
    fn html_skips_comments_and_raw_text() {
        let source = "<!doctype html><HTML lang=en><!-- <img> --><script>'<img>'</script><title>A &amp; B</title><IMG src='a.png' alt></html>";
        let tags = scan(source, Dialect::Html);
        assert_eq!(names(&tags), ["html", "script", "title", "img"], "names");
        assert_eq!(tags[2].text.fixed, "A & B", "text");
        assert_eq!(
            tags[3].attr("src").unwrap().value,
            Value::Static("a.png".to_owned())
        );
        assert_eq!(tags[3].attr("alt").unwrap().value, Value::Empty, "empty");
        assert_eq!(
            source.get(tags[3].span.clone()),
            Some("<IMG src='a.png' alt>")
        );
    }

    #[test]
    fn templates_mark_what_they_fill_in() {
        let tags = scan(
            "---\ntitle: <b>\n---\n<a href=\"{{ url | default('x\"y') }}\" class=\"nav\" {% if x %}target=\"_blank\"{% endif %}>Go {{ name }}</a>",
            Dialect::Template,
        );
        assert_eq!(names(&tags), ["a"], "names");
        assert_eq!(tags[0].attr("href").unwrap().value, Value::Dynamic, "href");
        assert!(tags[0].open_ended, "conditional attributes");
        assert!(tags[0].text.dynamic, "text");
        assert_eq!(tags[0].text.fixed, "Go", "fixed part");
    }

    #[test]
    fn astro_finds_elements_inside_expressions_only() {
        let source = "---\nconst a = \"<img>\";\n---\n<ul>{list.map((x) => <li class=\"x\">don't {x < 3 && \"<b>\"}</li>)}</ul>{a < b}<Image src={logo} {...rest} />";
        let tags = scan(source, Dialect::Astro);
        assert_eq!(names(&tags), ["ul", "li", "Image"], "names");
        assert_eq!(tags[1].text.fixed, "don't", "text");
        assert!(tags[1].text.dynamic, "dynamic");
        assert!(tags[2].open_ended, "spread");
    }

    #[test]
    fn vue_and_svelte_bindings_are_dynamic() {
        let vue = scan(
            "<template><img :src=\"logo\" v-if=\"a > b\" alt=\"Logo\"><button @click=\"go\" v-bind=\"attrs\">{{ label }}</button></template>",
            Dialect::Vue,
        );
        assert_eq!(names(&vue), ["template", "img", "button"], "vue");
        assert_eq!(vue[1].attr("src").unwrap().value, Value::Dynamic, "bound");
        assert_eq!(vue[1].attrs.len(), 2, "directives are not attributes");
        assert!(vue[2].open_ended, "v-bind object");
        let svelte = scan(
            "{#if a < b}<img {src} alt=\"{name}'s\" class:big={x}>{/if}<p>{\"<i>\"}</p>",
            Dialect::Svelte,
        );
        assert_eq!(names(&svelte), ["img", "p"], "svelte");
        assert_eq!(svelte[0].attr("src").unwrap().value, Value::Dynamic, "src");
        assert_eq!(svelte[0].attr("alt").unwrap().value, Value::Dynamic, "alt");
    }

    #[test]
    fn markdown_ignores_code() {
        let tags = scan(
            "# Hi\n\n```html\n<img src=\"x\">\n```\n\n`<b>` <img src=\"y\">\n",
            Dialect::Markdown,
        );
        assert_eq!(names(&tags), ["img"], "names");
    }

    #[test]
    fn entities() {
        assert_eq!(decode("a &#39;b&#x27; &lt; & c").unwrap(), "a 'b' < & c");
        assert_eq!(decode("&hellip;"), None, "unknown names are not guessed");
    }

    #[test]
    fn hostile_input_ends() {
        for source in [
            "<", "<a", "<a b", "<a b=", "<a b=\"", "{", "<!--", "</", "<a {", "{%",
        ] {
            for dialect in [
                Dialect::Html,
                Dialect::Template,
                Dialect::Vue,
                Dialect::Svelte,
                Dialect::Astro,
                Dialect::Markdown,
            ] {
                drop(scan(source, dialect));
            }
        }
    }
}
