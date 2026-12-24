use super::meaning::{code_words_of, first_difference, markup_words, sorted_markup};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Html,
    Vue,
    Astro,
    Svelte,
}

#[derive(Debug)]
enum Piece<'a> {
    Text(&'a str),
    Raw(&'a str),
    Code(&'a str),
    Comment(&'a str),
    Declaration(&'a str),
    Open(Tag<'a>),
    Close(&'a str),
}

#[derive(Debug)]
struct Tag<'a> {
    name: &'a str,
    attributes: Vec<(&'a str, Option<Value<'a>>)>,
    closed: bool,
}

#[derive(Debug, Clone, Copy)]
enum Value<'a> {
    Text(&'a str),
    Code(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Display {
    Inline,
    InlineBlock,
    Block,
    Hidden,
}

const VOID: &[&str] = &[
    "area", "base", "basefont", "br", "col", "embed", "frame", "hr", "img", "input", "link",
    "meta", "param", "source", "track", "wbr",
];

const BLOCKS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "br",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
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
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "legend",
    "li",
    "listing",
    "main",
    "menu",
    "nav",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "plaintext",
    "pre",
    "search",
    "section",
    "source",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "track",
    "ul",
    "xmp",
];

fn display(name: &str, within: &[String]) -> Display {
    let drawn = |name: &String| {
        matches!(
            name.as_str(),
            "svg" | "text" | "foreignObject" | "foreignobject"
        )
    };
    if within
        .iter()
        .rfind(|name| drawn(name))
        .is_some_and(|name| name == "svg")
    {
        return Display::Block;
    }
    match name {
        "button" | "marquee" | "svg" | "meter" | "progress" | "object" | "video" | "audio"
        | "select" => Display::InlineBlock,
        "script" | "style" | "template" | "title" | "meta" | "link" | "base" | "datalist"
        | "noembed" | "noframes" | "rp" => Display::Hidden,
        name if BLOCKS.contains(&name) => Display::Block,
        _ => Display::Inline,
    }
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

fn code_end(dialect: Dialect, text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut open = Vec::new();
    let mut at = 0;
    let mut before = b'(';
    while let Some(&byte) = bytes.get(at) {
        let rest = &bytes[at..];
        let skipped = match byte {
            b'}' if open.last() == Some(&b'`') => {
                _ = open.pop();
                Some(template_end(bytes, at + 1, &mut open)?)
            }
            b'}' => {
                if open.pop().is_none() {
                    return Some(at);
                }
                None
            }
            b'{' => {
                open.push(b'{');
                None
            }
            b'`' => Some(template_end(bytes, at + 1, &mut open)?),
            b'"' | b'\'' => string_end(rest).map(|length| at + length),
            b'/' if rest.starts_with(b"//") => {
                Some(at + rest.iter().position(|byte| *byte == b'\n')?)
            }
            b'/' if rest.starts_with(b"/*") => Some(at + 4 + text.get(at + 2..)?.find("*/")?),
            b'<' if dialect == Dialect::Astro && rest.starts_with(b"<!--") => {
                Some(at + 7 + text.get(at + 4..)?.find("-->")?)
            }
            b'/' if b"(,=:[!&|?{};+\n".contains(&before) => {
                regex_end(rest).map(|length| at + length)
            }
            _ => None,
        };
        if !byte.is_ascii_whitespace() {
            before = byte;
        }
        at = skipped.unwrap_or(at + 1);
    }
    None
}

fn string_end(text: &[u8]) -> Option<usize> {
    let mut at = 1;
    loop {
        match *text.get(at)? {
            b'\\' => at += 2,
            b'\n' => return None,
            byte if byte == text[0] => return Some(at + 1),
            _ => at += 1,
        }
    }
}

fn regex_end(text: &[u8]) -> Option<usize> {
    let mut at = 1;
    let mut class = false;
    loop {
        match *text.get(at)? {
            b'\\' => at += 1,
            b'\n' => return None,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(at + 1),
            _ => {}
        }
        at += 1;
    }
}

fn template_end(bytes: &[u8], from: usize, open: &mut Vec<u8>) -> Option<usize> {
    let mut at = from;
    loop {
        match *bytes.get(at)? {
            b'\\' => at += 2,
            b'`' => return Some(at + 1),
            b'$' if bytes.get(at + 1) == Some(&b'{') => {
                open.push(b'`');
                return Some(at + 2);
            }
            _ => at += 1,
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    dialect: Dialect,
    pieces: Vec<Piece<'a>>,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn take(&mut self, length: usize) -> &'a str {
        let taken = &self.text[self.at..self.at + length];
        self.at += length;
        taken
    }

    fn name_length(&self, stops: &[char]) -> usize {
        self.rest()
            .find(|c| self.is_blank(c) || stops.contains(&c))
            .unwrap_or_else(|| self.rest().len())
    }

    fn read(mut self) -> Option<Vec<Piece<'a>>> {
        if self.dialect == Dialect::Astro
            && let Some(fenced) = self.text.trim_start().strip_prefix("---")
        {
            let start = self.text.len() - fenced.len();
            let end = fenced.find("\n---").map(|end| end + 1)?;
            self.pieces.push(Piece::Raw(&fenced[..end]));
            self.at = start + end + 3;
        }
        while !self.rest().is_empty() {
            let rest = self.rest();
            let short = ["<!-->", "<!--->"]
                .iter()
                .find(|short| rest.starts_with(**short));
            if let Some(short) = short.filter(|_| self.dialect != Dialect::Svelte) {
                self.at += short.len();
                self.pieces.push(Piece::Comment(""));
            } else if let Some(body) = rest.strip_prefix("<!--") {
                let end = body.find("-->")?;
                self.at += 4;
                let comment = self.take(end);
                self.pieces.push(Piece::Comment(comment));
                self.at += 3;
            } else if self.is_declaration(rest) {
                let end = rest.find('>')?;
                let declaration = self.take(end + 1);
                self.pieces.push(Piece::Declaration(declaration));
            } else if self.is_end_tag(rest) {
                self.at += 2;
                let after = self.rest();
                self.at += after.len() - after.trim_start_matches(|c| self.is_blank(c)).len();
                let length = if self.rest().starts_with('/') {
                    1
                } else {
                    self.name_length(&['>', '/'])
                };
                let name = self.take(length);
                self.pieces.push(Piece::Close(name));
                let end = self.rest().find('>')?;
                let ignored = self.take(end);
                if self.dialect != Dialect::Astro
                    && ignored.contains(|c| !self.is_blank(c) && c != '/')
                {
                    return None;
                }
                self.at += 1;
                self.depth = self.depth.saturating_sub(1);
            } else if self.is_start_tag(rest) {
                self.start_tag()?;
            } else if self.has_code(rest) {
                self.code()?;
            } else {
                self.text_run();
            }
        }
        Some(self.pieces)
    }

    fn is_end_tag(&self, rest: &str) -> bool {
        rest.strip_prefix("</").is_some_and(|after| {
            let after = if matches!(self.dialect, Dialect::Vue | Dialect::Astro) {
                after.trim_start_matches(is_space)
            } else {
                after
            };
            after.starts_with(|c: char| c.is_ascii_alphabetic())
                || self.dialect == Dialect::Astro && after.starts_with('>')
                || matches!(self.dialect, Dialect::Html | Dialect::Vue) && after.starts_with("/>")
        })
    }

    fn is_declaration(&self, rest: &str) -> bool {
        let bogus = matches!(self.dialect, Dialect::Html | Dialect::Vue)
            && rest.starts_with("</")
            && !rest.starts_with("</>");
        rest.starts_with("<!")
            || rest.starts_with("<?") && self.dialect != Dialect::Svelte
            || bogus && !self.is_end_tag(rest)
    }

    fn is_blank(&self, c: char) -> bool {
        is_space(c)
            || self.dialect == Dialect::Svelte
                && (c.is_whitespace() && c != '\u{85}' || c == '\u{feff}')
    }

    fn is_start_tag(&self, rest: &str) -> bool {
        rest.strip_prefix('<').is_some_and(|after| {
            after.starts_with(|c: char| c.is_ascii_alphabetic())
                || self.dialect == Dialect::Astro && after.starts_with('>')
        })
    }

    fn has_code(&self, rest: &str) -> bool {
        match self.dialect {
            Dialect::Html => false,
            Dialect::Vue => rest.starts_with("{{"),
            Dialect::Astro | Dialect::Svelte => rest.starts_with('{'),
        }
    }

    fn code(&mut self) -> Option<()> {
        let rest = self.rest();
        let (open, end) = if self.dialect == Dialect::Vue {
            (2, rest[2..].find("}}")?)
        } else {
            (1, code_end(self.dialect, &rest[1..])?)
        };
        self.at += open;
        let code = self.take(end);
        self.at += open;
        self.pieces.push(Piece::Code(code));
        Some(())
    }

    fn text_run(&mut self) {
        let rest = self.rest();
        let starts = |at: usize| {
            let rest = &rest[at..];
            self.is_declaration(rest)
                || self.is_end_tag(rest)
                || self.is_start_tag(rest)
                || self.has_code(rest)
        };
        let first = rest.chars().next().map_or(0, char::len_utf8);
        let end = rest[first..]
            .match_indices(['<', '{'])
            .map(|(at, _)| first + at)
            .find(|at| starts(*at));
        let text = self.take(end.unwrap_or(rest.len()));
        self.pieces.push(Piece::Text(text));
    }

    fn start_tag(&mut self) -> Option<()> {
        self.at += 1;
        let name = self.name_length(&['>', '/']);
        let name = self.take(name);
        let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '$');
        if self.dialect == Dialect::Astro && !name.chars().all(plain) {
            return None;
        }
        let mut attributes = Vec::new();
        let expressions = matches!(self.dialect, Dialect::Astro | Dialect::Svelte);
        let closed = loop {
            let rest = self.rest();
            self.at += rest.len() - rest.trim_start_matches(|c| self.is_blank(c)).len();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                break true;
            } else if rest.starts_with('/') && !rest.starts_with("//") && !rest.starts_with("/*") {
                self.at += 1;
            } else if rest.starts_with('>') {
                self.at += 1;
                break false;
            } else if expressions && rest.starts_with('{') {
                self.at += 1;
                let end = code_end(self.dialect, self.rest())?;
                let code = self.take(end);
                self.at += 1;
                attributes.push(("", Some(Value::Code(code))));
            } else {
                attributes.push(self.attribute()?);
            }
        };
        self.pieces.push(Piece::Open(Tag {
            name,
            attributes,
            closed,
        }));
        let lower = name.to_ascii_lowercase();
        if closed || VOID.contains(&lower.as_str()) {
            return Some(());
        }
        let Some(Piece::Open(tag)) = self.pieces.last() else {
            return None;
        };
        let block = self.dialect == Dialect::Vue && self.depth == 0;
        let is_raw = matches!(
            lower.as_str(),
            "script" | "style" | "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes"
        ) || block
            && (lower != "template" || tag.attributes.iter().any(|(name, _)| *name == "lang"))
            || tag.attributes.iter().any(|(name, _)| *name == "is:raw");
        if is_raw {
            let close = format!("</{lower}");
            let end = self.rest().to_ascii_lowercase().find(&close)?;
            let content = self.take(end);
            self.pieces.push(Piece::Raw(content));
        }
        self.depth += 1;
        Some(())
    }

    fn attribute(&mut self) -> Option<(&'a str, Option<Value<'a>>)> {
        let expressions = matches!(self.dialect, Dialect::Astro | Dialect::Svelte);
        let first = self.rest().chars().next()?.len_utf8();
        self.at += first;
        let length = first + self.name_length(&['>', '/', '=']);
        self.at -= first;
        let name = self.take(length);
        if name.contains('<') || expressions && name.contains(['{', '}', '=']) {
            return None;
        }
        let after = self.rest().trim_start_matches(|c| self.is_blank(c));
        let Some(value) = after.strip_prefix('=') else {
            return Some((name, None));
        };
        self.at = self.text.len() - value.trim_start_matches(|c| self.is_blank(c)).len();
        let rest = self.rest();
        let value = if expressions && rest.starts_with('{') {
            self.at += 1;
            let end = code_end(self.dialect, self.rest())?;
            let code = self.take(end);
            self.at += 1;
            let after = self.rest();
            if self.dialect == Dialect::Svelte
                && !after.starts_with(|c| self.is_blank(c) || matches!(c, '>' | '/'))
            {
                return None;
            }
            Value::Code(code)
        } else if let Some(quote) = rest
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\'') || *c == '`' && self.dialect == Dialect::Astro)
        {
            self.at += 1;
            let end = if self.dialect == Dialect::Svelte {
                self.quoted_with_code(quote)?
            } else {
                self.rest().find(quote)?
            };
            let text = self.take(end);
            self.at += 1;
            Value::Text(text)
        } else {
            let length = self.name_length(&['>']);
            let text = self.take(length);
            if expressions && text.contains('{') {
                return None;
            }
            Value::Text(text)
        };
        Some((name, Some(value)))
    }

    fn quoted_with_code(&self, quote: char) -> Option<usize> {
        let rest = self.rest();
        let mut at = 0;
        loop {
            let c = rest[at..].chars().next()?;
            if c == quote {
                return Some(at);
            }
            at += c.len_utf8();
            if c == '{' {
                at += code_end(self.dialect, &rest[at..])? + 1;
            }
        }
    }
}

fn unescaped(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
}

fn code(dialect: Dialect, text: &str) -> String {
    let text = unescaped(text).replace('_', " ");
    if dialect == Dialect::Astro {
        return markup_words(&text).join(" ");
    }
    code_words_of(&text).join(" ")
}

fn attribute(dialect: Dialect, name: &str, value: Option<Value<'_>>) -> String {
    let lower = name.to_ascii_lowercase();
    let is_code = match dialect {
        Dialect::Html => false,
        Dialect::Vue => {
            name.starts_with(['@', ':', '#', '.'])
                || name.starts_with("v-")
                || matches!(name, "slot-scope" | "generic" | "setup" | "vars")
        }
        Dialect::Astro => false,
        Dialect::Svelte => name.contains(':') || name == "generics",
    };
    match value {
        None => name.to_owned(),
        Some(Value::Code(value))
            if name.is_empty() && value.chars().all(|c| c.is_alphanumeric() || c == '_') =>
        {
            value.to_owned()
        }
        Some(Value::Code(value)) => {
            let value = code(dialect, value);
            let short = name.rsplit(':').next().unwrap_or(name);
            if value == short.to_lowercase() || value == code(dialect, short) {
                return name.to_owned();
            }
            format!("{name}={{{value}}}")
        }
        Some(Value::Text(value)) if dialect == Dialect::Svelte && value.contains('{') => {
            let whole = value
                .strip_prefix('{')
                .is_some_and(|value| code_end(dialect, value) == Some(value.len() - 1));
            if whole {
                let inner = Value::Code(&value[1..value.len() - 1]);
                return attribute(dialect, name, Some(inner));
            }
            format!("{name}={}", code(dialect, value))
        }
        Some(Value::Text(value)) if is_code || lower == "style" || lower.starts_with("on") => {
            format!("{name}={}", code(dialect, value))
        }
        Some(Value::Text(value))
            if matches!(lower.as_str(), "class" | "srcset" | "sizes" | "allow") =>
        {
            let words = unescaped(value).replace([',', ';'], " ");
            let words: Vec<&str> = words
                .split(is_space)
                .filter(|word| !word.is_empty())
                .collect();
            format!("{name}={}", words.join(" "))
        }
        Some(Value::Text(value)) => format!("{name}={:?}", unescaped(value)),
    }
}

#[derive(Default)]
struct Units {
    word: Option<usize>,
    hidden: bool,
    units: Vec<String>,
    gap: bool,
    free: bool,
    sections: Vec<String>,
}

impl Units {
    fn visible(&mut self, free_before: bool, unit: String, free_after: bool) {
        if self.gap && !self.free && !free_before && !self.hidden {
            self.units.push("(space)".to_owned());
        }
        self.gap = false;
        self.free = free_after;
        self.units.push(unit);
    }

    fn word(&mut self, word: &str, outside: bool) {
        let last = self.units.len().checked_sub(1);
        if !self.gap
            && last.is_some()
            && self.word == last
            && let Some(last) = self.units.last_mut()
        {
            last.push_str(word);
        } else {
            self.visible(outside, word.to_owned(), outside);
        }
        self.word = self.units.len().checked_sub(1);
    }
}

fn units(text: &str, dialect: Dialect) -> Option<Vec<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_start_matches(|c| is_space(c) || c == '\u{feff}');
    let text = if dialect == Dialect::Svelte {
        text.trim_end()
    } else {
        text.trim_end_matches(is_space)
    };
    let pieces = Reader {
        text,
        at: 0,
        dialect,
        pieces: Vec::new(),
        depth: 0,
    }
    .read()?;
    let mut found = Units {
        free: true,
        ..Units::default()
    };
    let mut kept = 0_usize;
    let mut open: Vec<String> = Vec::new();
    let mut section = false;
    for (at, piece) in pieces.iter().enumerate() {
        found.hidden = open
            .last()
            .is_some_and(|name| matches!(name.as_str(), "head" | "datalist"));
        match piece {
            Piece::Text(text) if kept > 0 => {
                let first = at > 0
                    && matches!(&pieces[at - 1], Piece::Open(tag) if tag.name.eq_ignore_ascii_case("pre"));
                let text = if first {
                    text.strip_prefix('\n').unwrap_or(text)
                } else {
                    text
                };
                found.units.push(format!("{text:?}"));
                found.gap = false;
                found.free = false;
            }
            Piece::Text(text) => {
                let edge = |text: &str| {
                    !text.is_empty() && (dialect != Dialect::Astro || !text.contains('\n'))
                };
                let body = text.trim_start_matches(is_space);
                let start = &text[..text.len() - body.len()];
                let after_comment =
                    at > 0 && matches!(pieces[at - 1], Piece::Comment(_) | Piece::Declaration(_));
                found.gap |= edge(start) || after_comment && !start.is_empty() && !body.is_empty();
                let trimmed = body.trim_end_matches(is_space);
                for word in trimmed.split(is_space).filter(|word| !word.is_empty()) {
                    let outside = dialect == Dialect::Vue && open.is_empty();
                    found.word(word, outside);
                    found.gap = true;
                }
                if !trimmed.is_empty() {
                    found.gap = edge(&body[trimmed.len()..]);
                }
            }
            Piece::Code(text) => {
                if matches!(text.trim(), "\" \"" | "' '") && dialect == Dialect::Astro {
                    found.gap = true;
                    continue;
                }
                let text = text.trim();
                let free = |edge: &[char]| dialect == Dialect::Svelte && text.starts_with(edge);
                let unit = format!("{{{}}}", code(dialect, text));
                found.visible(free(&['/', ':']), unit, free(&['#', ':']));
            }
            Piece::Comment(text) => {
                let inner = text.trim();
                let conditional = inner.starts_with("[if") || inner.ends_with("[endif]");
                let unit = if conditional {
                    format!("<!--{}-->", code(dialect, text))
                } else {
                    format!("<!--{text}-->")
                };
                if dialect == Dialect::Svelte && open.is_empty() {
                    found.sections.push(unit);
                } else {
                    found.units.push(unit);
                }
            }
            Piece::Declaration(text) => {
                let text = text.trim_matches(['<', '!', '?', '>']);
                let unit = match text.get(..7) {
                    Some(start) if start.eq_ignore_ascii_case("doctype") => {
                        format!("doctype {}", code(dialect, &text[7..]))
                    }
                    _ => code(dialect, text),
                };
                found.units.push(unit);
            }
            Piece::Raw(text) => {
                let name = open.last().map_or("", String::as_str);
                let unit = match name {
                    "textarea" => format!("{:?}", text.strip_prefix('\n').unwrap_or(text)),
                    "style" => text
                        .chars()
                        .filter(|c| c.is_alphanumeric() && *c != '0')
                        .flat_map(char::to_lowercase)
                        .collect(),
                    _ => {
                        let text = code(dialect, text);
                        let mut words: Vec<&str> = text.split(' ').collect();
                        words.sort_unstable();
                        words.join(" ")
                    }
                };
                if section && let Some(last) = found.sections.last_mut() {
                    last.push_str(&unit);
                } else {
                    found.units.push(unit);
                }
            }
            Piece::Open(tag) => {
                let name = if dialect == Dialect::Html {
                    tag.name.to_ascii_lowercase()
                } else {
                    tag.name.to_owned()
                };
                let mut unit = format!("<{name}");
                for (name, value) in &tag.attributes {
                    unit.push(' ');
                    let html = dialect == Dialect::Html;
                    let lower = name.to_ascii_lowercase();
                    let name = if html { &lower } else { *name };
                    unit.push_str(&attribute(dialect, name, *value));
                }
                unit.push('>');
                let void = VOID.contains(&name.as_str());
                let top = open.is_empty();
                if dialect == Dialect::Svelte
                    && top
                    && matches!(name.as_str(), "script" | "style" | "svelte:options")
                {
                    found.sections.push(unit);
                    if !tag.closed {
                        section = true;
                        open.push(name);
                    }
                    continue;
                }
                match display(&name, &open) {
                    _ if dialect == Dialect::Vue && top => {
                        found.visible(true, unit, true);
                    }
                    Display::Hidden => found.units.push(unit),
                    Display::Inline => {
                        found.visible(false, unit, dialect == Dialect::Svelte);
                    }
                    Display::InlineBlock => found.visible(false, unit, true),
                    Display::Block => found.visible(true, unit, true),
                }
                if void {
                    continue;
                }
                if tag.closed {
                    close(&name, dialect, &open, &mut found);
                } else {
                    kept += usize::from(is_kept(&name));
                    open.push(name);
                }
            }
            Piece::Close(name) => {
                let name = if dialect == Dialect::Html {
                    name.to_ascii_lowercase()
                } else {
                    (*name).to_owned()
                };
                let name = if name == "/" {
                    open.last().cloned().unwrap_or(name)
                } else {
                    name
                };
                if let Some(at) = open.iter().rposition(|open| *open == name) {
                    let closed = open.split_off(at);
                    let omitted = closed.iter().skip(1);
                    if omitted
                        .into_iter()
                        .any(|name| display(name, &[]) == Display::Block)
                    {
                        found.gap = false;
                    }
                    if dialect == Dialect::Svelte && closed.len() > 1 {
                        return None;
                    }
                    kept -= closed.iter().filter(|name| is_kept(name)).count();
                }
                if std::mem::take(&mut section) {
                    continue;
                }
                let is_empty = found
                    .units
                    .last()
                    .filter(|last| last.starts_with(&format!("<{name}")))
                    .is_some_and(|last| {
                        last.contains(" set:")
                            || name == "slot"
                            || name.starts_with(|c: char| c.is_uppercase())
                    });
                if dialect == Dialect::Astro && is_empty {
                    found.gap = false;
                }
                close(&name, dialect, &open, &mut found);
            }
        }
    }
    if dialect == Dialect::Svelte && !open.is_empty() {
        return None;
    }
    found.sections.sort_unstable();
    found.units.append(&mut found.sections);
    Some(found.units)
}

fn is_kept(name: &str) -> bool {
    matches!(name, "pre" | "listing" | "plaintext")
}

fn close(name: &str, dialect: Dialect, within: &[String], found: &mut Units) {
    let unit = format!("</{name}>");
    match display(name, within) {
        Display::Hidden => found.units.push(unit),
        Display::Inline => found.visible(dialect == Dialect::Svelte, unit, false),
        Display::InlineBlock => found.visible(true, unit, false),
        Display::Block => found.visible(true, unit, true),
    }
}

fn check(before: &str, after: &str, dialect: Dialect) -> Result<bool, String> {
    match (units(before, dialect), units(after, dialect)) {
        (Some(before), Some(after)) => first_difference(&before, &after),
        _ => sorted_markup(before, after).map(|_| false),
    }
}

pub(super) fn html(before: &str, after: &str) -> Result<bool, String> {
    check(before, after, Dialect::Html)
}

pub(super) fn vue(before: &str, after: &str) -> Result<bool, String> {
    check(before, after, Dialect::Vue)
}

pub(super) fn astro(before: &str, after: &str) -> Result<bool, String> {
    check(before, after, Dialect::Astro)
}

pub(super) fn svelte(before: &str, after: &str) -> Result<bool, String> {
    check(before, after, Dialect::Svelte)
}
