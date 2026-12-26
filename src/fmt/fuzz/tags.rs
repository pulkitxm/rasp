use std::cell::Cell;

use super::meaning::{
    code_words_with_sorted_flags, first_difference, markup_words, sorted_markup, toml, words, yaml,
};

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
    Equals(&'a str),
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

const ENDS_SVG: &[&str] = &[
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "center",
    "code",
    "dd",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "i",
    "img",
    "li",
    "listing",
    "menu",
    "meta",
    "nobr",
    "ol",
    "p",
    "pre",
    "ruby",
    "s",
    "small",
    "span",
    "strong",
    "strike",
    "sub",
    "sup",
    "table",
    "tt",
    "u",
    "ul",
    "var",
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

fn is_drawn(within: &[String]) -> bool {
    within
        .iter()
        .rfind(|name| {
            matches!(
                name.as_str(),
                "svg" | "text" | "foreignObject" | "foreignobject"
            )
        })
        .is_some_and(|name| name == "svg")
}

fn ended_svg(within: &[String]) -> Option<usize> {
    let is_html = |name: &String| {
        matches!(
            name.as_str(),
            "foreignObject" | "foreignobject" | "desc" | "title" | "script" | "style"
        )
    };
    let start = within.iter().rposition(is_html).map_or(0, |at| at + 1);
    let svg = within[start..].iter().position(|name| name == "svg")?;
    Some(start + svg)
}

fn display(name: &str) -> Display {
    match name {
        "button" | "marquee" | "svg" | "meter" | "progress" | "object" | "video" | "audio"
        | "select" => Display::InlineBlock,
        "script" | "style" | "template" | "title" | "meta" | "link" | "base" | "datalist"
        | "noembed" | "noframes" | "rp" => Display::Hidden,
        name if BLOCKS.contains(&name) => Display::Block,
        _ => Display::Inline,
    }
}

const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

fn block_end(dialect: Dialect, text: &str) -> Option<usize> {
    let end = text.trim_start().strip_prefix('/');
    let closes = dialect == Dialect::Svelte && end.is_some_and(|end| !end.starts_with(['/', '*']));
    code_end_behind(dialect, text, if closes { b'a' } else { b'{' })
}

fn code_end(dialect: Dialect, text: &str) -> Option<usize> {
    code_end_behind(dialect, text, b'(')
}

fn behind_comments(text: &str) -> &str {
    let is_wide = |c: char| c.is_whitespace() || c == '\u{feff}';
    let mut start = text.trim_start_matches(is_wide);
    loop {
        let block = start.strip_prefix("/*");
        let line = start.strip_prefix("//");
        let after = block
            .and_then(|comment| comment.split_once("*/"))
            .or_else(|| line.and_then(|comment| comment.split_once('\n')));
        let Some((_, after)) = after else {
            return start;
        };
        start = after.trim_start_matches(is_wide);
    }
}

fn code_end_behind(dialect: Dialect, text: &str, mut before: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut open = Vec::new();
    let mut at = 0;
    let in_text = dialect == Dialect::Svelte && before != b'(';
    let start = behind_comments(text);
    let read_as_page = dialect == Dialect::Astro
        && start.strip_prefix('<').is_some_and(|tag| {
            let tag = behind_comments(tag);
            tag.starts_with("!--") || tag.starts_with(|c: char| c == '>' || c.is_alphabetic())
        });
    if read_as_page {
        at = text.len() - start.len();
    }
    while let Some(&byte) = bytes.get(at) {
        let rest = &bytes[at..];
        let skipped = match byte {
            _ if read_as_page
                && open.is_empty()
                && before != b'='
                && !matches!(byte, b'{' | b'}' | b'<') =>
            {
                None
            }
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
            b'"' | b'\'' if dialect == Dialect::Astro && before == b'=' => {
                let end = rest[1..].iter().position(|other| *other == byte)?;
                Some(at + end + 2)
            }
            b'"' | b'\''
                if dialect == Dialect::Astro
                    && (before.is_ascii_alphanumeric() || read_as_page && open.is_empty()) =>
            {
                None
            }
            b'"' | b'\'' if dialect == Dialect::Svelte => Some(at + string_end(rest)?),
            b'"' | b'\'' => string_end(rest).map(|length| at + length),
            b'/' if dialect == Dialect::Astro
                && rest.starts_with(b"//")
                && text[..at].ends_with('>')
                && !text[..at].ends_with("=>") =>
            {
                Some(at + 2)
            }
            b'/' if rest.starts_with(b"//") => {
                Some(at + rest.iter().position(|byte| *byte == b'\n')?)
            }
            b'/' if rest.starts_with(b"/*") => Some(at + 4 + text.get(at + 2..)?.find("*/")?),
            b'<' if dialect == Dialect::Astro && rest.starts_with(b"<script>") => {
                Some(at + text.get(at..)?.find("</script")?)
            }
            b'<' if dialect == Dialect::Astro && rest.starts_with(b"<!--") => {
                let after = text.get(at + 4..)?;
                let end = after.find("-->");
                let operand = before.is_ascii_alphanumeric() || matches!(before, b')' | b']');
                end.filter(|end| !operand || !after[..*end].contains('}'))
                    .map(|end| at + 7 + end)
            }
            b'/' if dialect == Dialect::Astro
                && (rest.starts_with(b"/>") || text[..at].ends_with('*')) =>
            {
                None
            }
            b'/' if dialect == Dialect::Svelte && before == b'}' && open.is_empty() => None,
            b'/' if dialect == Dialect::Svelte && matches!(before, b'<' | b'>' | b'/')
                || follows_keyword(&text[..at])
                || before == b'.' && !text[..at].ends_with(|c: char| c.is_ascii_digit())
                || b"(,=:[!&|?{};+-*%~^\n".contains(&before) =>
            {
                regex_end(rest)
                    .filter(|length| !in_text || !text[at..at + length].contains("}{/"))
                    .map(|length| at + length)
            }
            _ => None,
        };
        let is_comment =
            byte == b'/' && matches!(rest.get(1), Some(b'/' | b'*')) && skipped.is_some();
        let next = text.get(at..).and_then(|rest| rest.chars().next());
        let is_space = next.is_some_and(|c| c.is_whitespace() || c == '\u{feff}');
        if !is_space && !is_comment {
            before = if byte == b'/' && skipped.is_some() {
                b')'
            } else {
                byte
            };
        }
        let length = next.filter(|_| is_space).map_or(1, char::len_utf8);
        at = skipped.unwrap_or(at + length);
    }
    None
}

fn is_written_space(code: &str) -> bool {
    let code = code
        .trim()
        .replace("\\\n", "")
        .replace("\\ ", " ")
        .replace("\\x20", " ");
    matches!(code.as_str(), "\" \"" | "' '")
}

fn follows_keyword(text: &str) -> bool {
    let mut text = text.trim_end();
    while let Some((before, _)) = text
        .strip_suffix("*/")
        .and_then(|comment| comment.rsplit_once("/*"))
    {
        text = before.trim_end();
    }
    let word = text.rsplit(|c: char| !c.is_alphanumeric()).next();
    word.is_some_and(|word| {
        matches!(
            word,
            "await" | "if" | "each" | "key" | "html" | "return" | "typeof" | "in" | "of" | "case"
        )
    })
}

fn is_doctype(text: &str) -> bool {
    text.get(2..9)
        .is_some_and(|start| start.eq_ignore_ascii_case("doctype"))
}

fn fence_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let mut before = b'(';
    while let Some(&byte) = bytes.get(at) {
        let rest = &bytes[at..];
        let skipped = match byte {
            _ if rest.starts_with(b"---") => return Some(at),
            b'"' | b'\'' => string_end(rest).map(|length| at + length),
            b'`' => template_end(bytes, at + 1, &mut Vec::new()),
            b'/' if rest.starts_with(b"//") => text[at..].find('\n').map(|end| at + end),
            b'/' if rest.starts_with(b"/*") => Some(at + 4 + text.get(at + 2..)?.find("*/")?),
            b'/' if follows_keyword(&text[..at])
                || !(before.is_ascii_alphanumeric()
                    || !before.is_ascii()
                    || b"_$)]\"'`".contains(&before)) =>
            {
                regex_end(rest).map(|length| at + length)
            }
            _ => None,
        };
        let is_comment = byte == b'/' && matches!(rest.get(1), Some(b'/' | b'*'));
        if !byte.is_ascii_whitespace() && !is_comment {
            let is_pattern = byte == b'/' && skipped.is_some();
            before = if is_pattern { b')' } else { byte };
        }
        at = skipped.unwrap_or(at + 1);
    }
    None
}

fn opens_code(text: &str) -> bool {
    text.rsplit_once("{{")
        .is_some_and(|(_, after)| !after.contains("}}"))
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
    rejected: Cell<bool>,
}

impl<'a> Reader<'a> {
    const fn new(text: &'a str, dialect: Dialect) -> Self {
        Self {
            text,
            at: 0,
            dialect,
            pieces: Vec::new(),
            depth: 0,
            rejected: Cell::new(false),
        }
    }

    fn reject<T>(&self) -> Option<T> {
        self.rejected.set(true);
        None
    }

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

    fn read(&mut self) -> Option<Vec<Piece<'a>>> {
        if let Some((start, end)) = self.fence() {
            let front_matter = &self.text[start..end];
            let last = front_matter.rsplit('\n').next().unwrap_or_default();
            let kind = oxc_span::SourceType::ts().with_module(true);
            if last.contains('/') && !is_program(front_matter, kind) {
                return None;
            }
            if front_matter.contains("</") && front_matter.contains("/*") {
                return None;
            }
            self.pieces.push(Piece::Raw(front_matter));
            let after = &self.text[end..];
            let after = after[after.find("---")? + 3..].trim_start_matches(is_space);
            self.at = self.text.len() - after.len();
        }
        let prose = self.text.split('<').next().unwrap_or_default();
        if self.dialect == Dialect::Astro
            && self.at == 0
            && prose.contains("---")
            && self.text.matches("---").count() > 1
        {
            return None;
        }
        while !self.rest().is_empty() {
            let rest = self.rest();
            if self.dialect == Dialect::Astro && rest.starts_with("</*") {
                self.commented_tag()?;
                continue;
            }
            let short = ["<!-->", "<!--->"]
                .iter()
                .find(|short| rest.starts_with(**short));
            if let Some(short) =
                short.filter(|_| matches!(self.dialect, Dialect::Html | Dialect::Vue))
            {
                self.at += short.len();
                self.pieces.push(Piece::Comment(""));
            } else if let Some(body) = rest.strip_prefix("<!--") {
                let end = body.find("-->")?;
                let odd = body.find("--!>").filter(|odd| *odd < end);
                let odd = odd.filter(|_| matches!(self.dialect, Dialect::Html | Dialect::Vue));
                self.at += 4;
                let comment = self.take(odd.unwrap_or(end));
                if self.dialect == Dialect::Html && comment.contains("%}") {
                    return None;
                }
                self.pieces.push(Piece::Comment(comment));
                self.at += if odd.is_some() { 4 } else { 3 };
            } else if self.is_declaration(rest) {
                let is_strict = matches!(self.dialect, Dialect::Astro | Dialect::Svelte);
                if is_strict && rest.starts_with("<!") && !is_doctype(rest) {
                    return self.reject();
                }
                let end = rest.find('>')?;
                let declaration = self.take(end + 1);
                let ends_elsewhere = match self.dialect {
                    Dialect::Svelte => declaration.contains("/*"),
                    _ if declaration.starts_with("<![CDATA[") => !declaration.ends_with("]]>"),
                    _ => declaration.contains("{{") || declaration.contains("%}"),
                };
                if ends_elsewhere {
                    return None;
                }
                self.pieces.push(Piece::Declaration(declaration));
            } else if self.dialect == Dialect::Astro
                && rest.starts_with("</")
                && !self.is_end_tag(rest)
            {
                if rest.starts_with("<//") {
                    return None;
                }
                return self.reject();
            } else if self.dialect == Dialect::Svelte
                && let Some(after) = rest.strip_prefix('<')
                && after
                    .starts_with(|c: char| !c.is_ascii() && c.is_alphabetic() && !c.is_uppercase())
            {
                return self.reject();
            } else if self.is_end_tag(rest) {
                self.at += 2;
                let after = self.rest();
                self.at += after.len() - after.trim_start_matches(|c| self.is_blank(c)).len();
                if self.rest().starts_with('/') {
                    return None;
                }
                let length = self.name_length(&['>', '/']);
                let name = self.take(length);
                self.pieces.push(Piece::Close(name));
                let end = self.rest().find('>')?;
                let ignored = self.take(end);
                if ignored.contains(|c| !self.is_blank(c) && c != '/') {
                    if self.dialect == Dialect::Astro && !ignored.contains("/*") {
                        return self.reject();
                    }
                    return None;
                }
                self.at += 1;
                self.depth = self.depth.saturating_sub(1);
            } else if self.is_start_tag(rest) {
                self.start_tag()?;
            } else if self.has_code(rest) {
                self.code()?;
            } else {
                self.text_run()?;
            }
        }
        Some(std::mem::take(&mut self.pieces))
    }

    fn commented_tag(&mut self) -> Option<()> {
        self.at += 1;
        let mut comments = Vec::new();
        while let Some(comment) = self.rest().strip_prefix("/*") {
            let end = comment.find("*/")? + 4;
            comments.push(self.take(end));
            let rest = self.rest();
            self.at += rest.len() - rest.trim_start_matches(is_space).len();
        }
        if self.rest().starts_with('/') {
            let length = self.rest().find('>')?;
            let name = self.take(length)[1..].trim_matches(is_space);
            self.at += 1;
            if name.contains(|c: char| is_space(c) || c == '/') {
                return None;
            }
            self.pieces.extend(comments.into_iter().map(Piece::Comment));
            self.pieces.push(Piece::Close(name));
            self.depth = self.depth.saturating_sub(1);
            return Some(());
        }
        let at = self.pieces.len();
        self.at -= 1;
        self.start_tag()?;
        let Some(Piece::Open(tag)) = self.pieces.get_mut(at) else {
            return None;
        };
        tag.attributes
            .extend(comments.into_iter().map(|comment| (comment, None)));
        Some(())
    }

    fn fence(&self) -> Option<(usize, usize)> {
        if self.dialect != Dialect::Astro {
            return None;
        }
        let text = self.text.trim_start();
        let start = self.text.len() - text.len() + 3;
        Some((start, start + fence_end(text.strip_prefix("---")?)?))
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
                || matches!(self.dialect, Dialect::Html | Dialect::Vue)
                    && after
                        .strip_prefix('/')
                        .is_some_and(|after| after.trim_start_matches(is_space).starts_with('>'))
        })
    }

    fn is_declaration(&self, rest: &str) -> bool {
        let bogus = matches!(self.dialect, Dialect::Html | Dialect::Vue)
            && rest.starts_with("</")
            && !rest.starts_with("</>");
        rest.starts_with("<!")
            || rest.starts_with("<?") && matches!(self.dialect, Dialect::Html | Dialect::Vue)
            || bogus && !self.is_end_tag(rest)
    }

    fn is_blank(&self, c: char) -> bool {
        is_space(c)
            || matches!(self.dialect, Dialect::Astro | Dialect::Svelte)
                && (c.is_whitespace() && c != '\u{85}' || c == '\u{feff}')
    }

    fn is_start_tag(&self, rest: &str) -> bool {
        rest.strip_prefix('<').is_some_and(|after| {
            after.starts_with(|c: char| {
                c.is_ascii_alphabetic()
                    || self.dialect == Dialect::Svelte
                        && (matches!(c, '$' | '_') || !c.is_ascii() && c.is_alphabetic())
            }) || self.dialect == Dialect::Astro && after.starts_with('>')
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
            (1, self.known(block_end(self.dialect, &rest[1..]))?)
        };
        self.at += open;
        let code = self.take(end);
        let unfinished = |(_, tag): (&str, &str)| {
            tag.starts_with(|c: char| c.is_ascii_alphabetic()) && !tag.contains('>')
        };
        if self.dialect == Dialect::Astro && code.rsplit_once('<').is_some_and(unfinished) {
            return None;
        }
        let has_odd_end = code.match_indices("</").any(|(at, _)| {
            let known = |c: char| c.is_alphabetic() || is_space(c) || "/>*".contains(c);
            !code[at + 2..].starts_with(known)
        });
        let has_odd_declaration = code
            .match_indices("><!")
            .any(|(at, _)| !code[at + 3..].starts_with("--"));
        if self.dialect == Dialect::Astro && (has_odd_end || has_odd_declaration) {
            return self.reject();
        }
        self.at += open;
        self.pieces.push(Piece::Code(code));
        Some(())
    }

    fn code_length(&self, text: &str) -> Option<usize> {
        self.known(code_end(self.dialect, text))
    }

    fn known(&self, end: Option<usize>) -> Option<usize> {
        if end.is_none() && self.dialect == Dialect::Svelte {
            return self.reject();
        }
        end
    }

    fn text_run(&mut self) -> Option<()> {
        let rest = self.rest();
        let starts = |at: usize| {
            let rest = &rest[at..];
            self.dialect == Dialect::Astro && rest.starts_with("</")
                || self.is_declaration(rest)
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
        if self.dialect == Dialect::Astro && text.contains('}') {
            return self.reject();
        }
        if self.dialect == Dialect::Html && opens_code(text) {
            return None;
        }
        self.pieces.push(Piece::Text(text));
        Some(())
    }

    fn start_tag(&mut self) -> Option<()> {
        self.at += 1;
        let name = self.name_length(&['>', '/']);
        let name = match self.rest()[..name].find(':') {
            Some(colon) if self.dialect == Dialect::Astro => colon,
            _ => name,
        };
        let name = self.take(name);
        let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '$');
        if self.dialect == Dialect::Astro && !name.chars().all(plain) {
            return None;
        }
        if self.dialect == Dialect::Svelte && !name.chars().all(plain) {
            return self.reject();
        }
        let mut attributes = Vec::new();
        let expressions = matches!(self.dialect, Dialect::Astro | Dialect::Svelte);
        let closed = loop {
            let rest = self.rest();
            self.at += rest.len() - rest.trim_start_matches(|c| self.is_blank(c)).len();
            let rest = self.rest();
            if expressions && rest.starts_with("//") {
                let end = rest.find('\n')?;
                attributes.push((self.take(end), None));
            } else if expressions && let Some(comment) = rest.strip_prefix("/*") {
                let Some(end) = comment.find("*/") else {
                    return self.reject();
                };
                attributes.push((self.take(end + 4), None));
            } else if rest.starts_with("/>") {
                self.at += 2;
                break true;
            } else if rest.starts_with('/') && !rest.starts_with("//") && !rest.starts_with("/*") {
                self.at += 1;
            } else if rest.starts_with('>') {
                self.at += 1;
                break false;
            } else if expressions && rest.starts_with('{') {
                self.at += 1;
                let end = self.code_length(self.rest())?;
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
        let runs_on = self.dialect == Dialect::Html
            && matches!(lower.as_str(), "script" | "style" | "textarea" | "title")
            && self
                .rest()
                .to_ascii_lowercase()
                .contains(&format!("</{lower}"));
        if closed && !runs_on || VOID.contains(&lower.as_str()) {
            return Some(());
        }
        let Some(Piece::Open(tag)) = self.pieces.last() else {
            return None;
        };
        let block = self.dialect == Dialect::Vue && self.depth == 0;
        let is_raw = matches!(lower.as_str(), "script" | "style" | "textarea")
            || self.dialect != Dialect::Svelte
                && matches!(
                    lower.as_str(),
                    "title" | "xmp" | "iframe" | "noembed" | "noframes"
                )
            || block
                && (lower != "template" || tag.attributes.iter().any(|(name, _)| *name == "lang"))
            || tag.attributes.iter().any(|(name, _)| *name == "is:raw");
        if is_raw && !(self.dialect == Dialect::Vue && self.holds_markup_in_svg(&lower)) {
            let close = format!("</{lower}");
            let rest = self.rest().to_ascii_lowercase();
            let is_end = |at: usize| {
                let after = rest[at..].strip_prefix(&close);
                let is_code = self.dialect == Dialect::Svelte && lower != "textarea";
                after.is_some_and(|after| {
                    if is_code {
                        after
                            .trim_start_matches(|c| self.is_blank(c))
                            .starts_with('>')
                    } else {
                        after.starts_with(|c| self.is_blank(c) || matches!(c, '>' | '/'))
                    }
                })
            };
            let mut ends = rest.match_indices(&close).map(|(at, _)| at);
            let end = if self.dialect == Dialect::Html && lower == "script" {
                script_end(&rest, is_end)?
            } else {
                ends.find(|at| is_end(*at))?
            };
            let content = self.take(end);
            if lower == "iframe" && content.matches('"').count() % 2 == 1 {
                return None;
            }
            self.pieces.push(Piece::Raw(content));
        }
        self.depth += 1;
        Some(())
    }

    fn holds_markup_in_svg(&self, name: &str) -> bool {
        let mut drawings = 0_usize;
        for piece in &self.pieces {
            match piece {
                Piece::Open(tag) if tag.name == "svg" => drawings += 1,
                Piece::Close("svg") => drawings = drawings.saturating_sub(1),
                _ => {}
            }
        }
        let content = self.rest().split("</").next().unwrap_or_default();
        drawings > 0
            && matches!(name, "script" | "style")
            && content
                .match_indices('<')
                .any(|(at, _)| self.is_start_tag(&content[at..]))
    }

    fn attribute(&mut self) -> Option<(&'a str, Option<Value<'a>>)> {
        let expressions = matches!(self.dialect, Dialect::Astro | Dialect::Svelte);
        let first = self.rest().chars().next()?.len_utf8();
        self.at += first;
        let length = first + self.name_length(&['>', '/', '=']);
        self.at -= first;
        let name = self.take(length);
        if self.dialect == Dialect::Astro && name.contains('<') {
            return self.reject();
        }
        if name.starts_with('<') && self.rest().starts_with('/') && self.dialect != Dialect::Svelte
            || self.dialect == Dialect::Html && name.contains("{{")
            || self.dialect == Dialect::Astro && name.contains('<')
            || expressions && name.contains('=')
            || expressions && name.starts_with('{')
            || self.dialect == Dialect::Astro && name.contains('{')
            || self.dialect == Dialect::Astro && name.contains('}')
        {
            return None;
        }
        let after = self.rest().trim_start_matches(|c| self.is_blank(c));
        let Some(value) = after.strip_prefix('=') else {
            return Some((name, None));
        };
        let wide = self.dialect == Dialect::Svelte;
        let blank = move |c: char| {
            is_space(c) || wide && (c.is_whitespace() && c != '\u{85}' || c == '\u{feff}')
        };
        self.at = self.text.len() - value.trim_start_matches(blank).len();
        let rest = self.rest();
        let value = if expressions && rest.starts_with('{') {
            self.at += 1;
            let end = self.code_length(self.rest())?;
            let code = self.take(end);
            self.at += 1;
            if self.dialect == Dialect::Svelte && code.trim().is_empty() {
                return self.reject();
            }
            if self.dialect == Dialect::Svelte {
                let more = self.svelte_value_length(1)?;
                if more > 0 {
                    self.at += more;
                    return Some((
                        name,
                        Some(Value::Text(&rest[..rest.len() - self.rest().len()])),
                    ));
                }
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
        } else if self.dialect == Dialect::Astro && value.starts_with('=') {
            let value = rest.trim_start_matches(|c| c == '=' || blank(c));
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let length = match quote {
                Some(quote) => value[1..].find(quote)? + 2,
                None => value.find(|c| c == '>' || blank(c))?,
            };
            let text = self.take(rest.len() - value.len() + length);
            if text.contains('{') {
                return None;
            }
            Value::Equals(text)
        } else {
            let ends = |c: char| c == '>' || blank(c);
            let rest = self.rest();
            let length = if wide {
                self.svelte_value_length(0)?
            } else {
                rest.find(ends).unwrap_or(rest.len())
            };
            let text = self.take(length);
            if self.dialect == Dialect::Astro && text.contains('{') {
                return None;
            }
            Value::Text(text)
        };
        if self.dialect == Dialect::Html && matches!(value, Value::Text(text) if opens_code(text)) {
            return None;
        }
        Some((name, Some(value)))
    }

    fn svelte_value_length(&self, read: usize) -> Option<usize> {
        let rest = self.rest();
        let mut at = 0;
        while let Some(c) = rest[at..].chars().next() {
            let ends = self.is_blank(c) || "\"'=<>`".contains(c);
            if ends || at + read > 0 && rest[at..].starts_with("/>") {
                break;
            }
            at += c.len_utf8();
            if c == '{' {
                at += code_end(self.dialect, &rest[at..])? + 1;
            }
        }
        Some(at)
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
    let has_comment = {
        let is_wide = |c: char| c.is_whitespace() || c == '\u{feff}';
        let packed = text.replace(is_wide, "");
        packed.contains("/*") || packed.contains("//")
    };
    let text = unescaped(text).replace('_', " ");
    let mut words = if dialect == Dialect::Astro {
        let mut joined = String::with_capacity(text.len());
        for part in text.split_inclusive('<') {
            let is_end = joined.ends_with('<') && part.trim_start().starts_with('/');
            joined.push_str(if is_end { part.trim_start() } else { part });
        }
        markup_words(&joined)
    } else {
        code_words_with_sorted_flags(&text)
    };
    if has_comment {
        words.sort_unstable();
    }
    words.join(" ")
}

fn candidate(word: &str) -> String {
    let number = word
        .strip_suffix(['w', 'x'])
        .and_then(|number| number.parse::<f64>().ok());
    number.map_or_else(
        || word.to_owned(),
        |number| format!("{number}{}", &word[word.len() - 1..]),
    )
}

fn attribute(dialect: Dialect, name: &str, value: Option<Value<'_>>) -> String {
    if let Some(Value::Equals(value)) = value {
        let start = value.trim_start_matches(|c| c == '=' || is_space(c));
        let equals = value[..value.len() - start.len()].replace(is_space, "");
        let text = start.trim_matches(['"', '\'']);
        return format!("{name}={equals}{text}");
    }
    let lower = name.to_ascii_lowercase();
    let is_code = match dialect {
        Dialect::Html | Dialect::Astro => false,
        Dialect::Vue => {
            name.starts_with(['@', ':', '#', '.'])
                || name.starts_with("v-")
                || matches!(name, "slot-scope" | "generic" | "setup" | "vars")
        }
        Dialect::Svelte => name.contains(':') || name == "generics",
    };
    match value {
        None | Some(Value::Equals(_)) => name.to_owned(),
        Some(Value::Code(value))
            if name.is_empty()
                && value
                    .trim()
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_') =>
        {
            value.trim().to_owned()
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
        Some(Value::Text(value)) if dialect == Dialect::Vue && is_code => {
            format!("{name}={}", code(dialect, value))
        }
        Some(Value::Text(value)) if is_code || lower == "style" || lower.starts_with("on") => {
            format!("{name}={}", code(dialect, value))
        }
        Some(Value::Text(value))
            if matches!(lower.as_str(), "class" | "srcset" | "sizes" | "allow") =>
        {
            let words = unescaped(value).replace([',', ';'], " ");
            let words = words.split(is_space).filter(|word| !word.is_empty());
            let words: Vec<String> = words.map(candidate).collect();
            format!("{name}={}", words.join(" "))
        }
        Some(Value::Text(value)) => format!("{name}={:?}", unescaped(value)),
    }
}

#[derive(Clone, Copy)]
enum Before {
    LastText,
    Comment,
    Tag,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one fact about the page so far"
)]
struct Walk {
    dialect: Dialect,
    open: Vec<String>,
    behind_svg: Option<usize>,
    units: Vec<String>,
    sections: Vec<String>,
    word: Option<usize>,
    gap: bool,
    gap_before_list: bool,
    gap_before_title: bool,
    free: bool,
    line: bool,
    page: bool,
    rejected: bool,
}

impl Walk {
    const fn reject(&mut self) -> Option<()> {
        self.rejected = true;
        None
    }

    fn visible(&mut self, free_before: bool, unit: String, free_after: bool) {
        let never_shown = |name: &String| matches!(name.as_str(), "datalist" | "script" | "style");
        if self.open.iter().any(never_shown) {
            self.units.push(unit);
            self.gap = false;
            return;
        }
        let hidden = self
            .open
            .last()
            .is_some_and(|name| matches!(name.as_str(), "head" | "svelte:head"));
        if self.gap && !self.free && !free_before && !hidden {
            self.units.push("(space)".to_owned());
        }
        self.gap = false;
        self.free = free_after;
        self.units.push(unit);
    }

    fn word(&mut self, word: &str) {
        let outside = self.dialect == Dialect::Vue && self.open.is_empty();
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

    fn display(&mut self, name: &str) -> Display {
        self.behind_svg = self.behind_svg.filter(|svg| *svg < self.open.len());
        if self.behind_svg.is_none() && ENDS_SVG.contains(&name) {
            self.behind_svg = ended_svg(&self.open);
        }
        if self.behind_svg.is_none() && is_drawn(&self.open) {
            Display::Block
        } else {
            display(name)
        }
    }

    fn name(&self, name: &str) -> String {
        if self.dialect == Dialect::Html || self.page {
            name.to_ascii_lowercase()
        } else {
            name.to_owned()
        }
    }

    fn piece(
        &mut self,
        piece: &Piece<'_>,
        previous: Option<&Piece<'_>>,
        is_last: bool,
    ) -> Option<()> {
        if std::mem::take(&mut self.line) && matches!(piece, Piece::Comment(_)) {
            self.units.push("(line)".to_owned());
        }
        match piece {
            Piece::Text(text) if self.open.iter().any(|name| is_kept(name)) => {
                let first = matches!(previous, Some(Piece::Open(tag)) if tag.name.eq_ignore_ascii_case("pre"));
                let text = text.strip_prefix('\n').filter(|_| first).unwrap_or(text);
                if text.is_empty() {
                    return Some(());
                }
                self.units.push(format!("{text:?}"));
                self.gap = false;
                self.free = false;
            }
            Piece::Text(text) => {
                let before = match previous {
                    Some(Piece::Comment(_)) => Before::Comment,
                    Some(_) if is_last && self.open.is_empty() => Before::LastText,
                    _ => Before::Tag,
                };
                self.text(text, before);
            }
            Piece::Code(text) => {
                self.code(text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}'));
            }
            Piece::Comment(text) => {
                let inner = text.trim();
                let conditional = inner.starts_with("[if") || inner.ends_with("[endif]");
                let unit = if conditional {
                    format!("<!--{}-->", code(self.dialect, text))
                } else {
                    format!("<!--{text}-->")
                };
                if self.dialect == Dialect::Svelte && self.open.is_empty() {
                    self.sections.push(unit);
                } else {
                    self.units.push(unit);
                }
            }
            Piece::Declaration(text) => {
                let text = text.trim_matches(['<', '!', '?', '>']);
                self.units.push(match text.get(..7) {
                    Some(start) if start.eq_ignore_ascii_case("doctype") => {
                        self.free = true;
                        format!("doctype {}", code(self.dialect, &text[7..]))
                    }
                    _ => code(self.dialect, text),
                });
            }
            Piece::Raw(text) => self.raw(text),
            Piece::Open(tag) => self.open(tag),
            Piece::Close(name) => self.close(name)?,
        }
        Some(())
    }

    fn text(&mut self, text: &str, before: Before) {
        let raw = !text.trim_matches(is_space).is_empty()
            && self.open.last().is_some_and(|name| {
                name.starts_with(char::is_uppercase) || name.contains(['.', '-'])
            });
        let astro = self.dialect == Dialect::Astro && !raw;
        let edge = |text: &str| !(text.is_empty() || astro && text.contains('\n'));
        let body = text.trim_start_matches(is_space);
        let start = &text[..text.len() - body.len()];
        let breaks = |text: &str| astro && !body.is_empty() && text.contains('\n');
        if breaks(start) {
            match before {
                Before::LastText => self.gap = true,
                Before::Comment if !self.gap || self.free => self.units.push("(line)".to_owned()),
                Before::Comment | Before::Tag => {}
            }
        }
        let in_title = self.open.last().is_some_and(|name| name == "title");
        let in_component = self.open.last().is_some_and(|name| {
            !name.contains('-') && (name.starts_with(char::is_uppercase) || name.contains('.'))
        });
        let is_dropped = astro
            && in_component
            && body.is_empty()
            && self.units.last().is_some_and(|unit| unit.starts_with('{'));
        self.gap |= edge(start) && !is_dropped;
        self.gap &= !in_title
            || self
                .units
                .last()
                .is_none_or(|unit| !unit.starts_with("<title"));
        let trimmed = body.trim_end_matches(is_space);
        let bracket = trimmed.find('<').filter(|_| astro);
        for word in trimmed.split(is_space).filter(|word| !word.is_empty()) {
            let at = word.as_ptr() as usize - trimmed.as_ptr() as usize;
            if bracket == Some(at) && at > 0 {
                let before = &trimmed[trimmed[..at].trim_end_matches(is_space).len()..at];
                if before.contains('\n') {
                    self.units.push("(line)".to_owned());
                }
            }
            self.word(word);
            self.gap = true;
        }
        if !trimmed.is_empty() {
            self.gap = edge(&body[trimmed.len()..]);
            self.line = breaks(&body[trimmed.len()..]);
        }
    }

    fn code(&mut self, text: &str) {
        if self.dialect == Dialect::Astro && is_written_space(text) {
            self.gap = true;
            return;
        }
        let block = |marks: &[char]| self.dialect == Dialect::Svelte && text.starts_with(marks);
        if block(&[':']) && text[1..].trim_start().starts_with("elseif") {
            self.rejected = true;
        }
        if block(&[':'])
            && let Some(rest) = text[1..].strip_prefix("then")
            && rest.starts_with(|c: char| !c.is_whitespace() && !matches!(c, '{' | '['))
        {
            self.rejected = true;
        }
        let outside = self.dialect == Dialect::Vue && self.open.is_empty();
        let is_comment = text.starts_with("/*") || text.starts_with("//");
        let ends = block(&['/', ':']) && !is_comment;
        let starts = block(&['#', ':']);
        let mark = if self.dialect == Dialect::Astro && has_text_beside_markup(text) {
            " and text"
        } else {
            ""
        };
        if starts && let Some(awaited) = text[1..].trim_start().strip_prefix("await") {
            let (value, branch) = awaited_parts(awaited).unwrap_or((awaited, None));
            let unit = format!("{{#await {}}}", code(self.dialect, value));
            self.visible(false, unit, true);
            if let Some(branch) = branch {
                self.units.push(branch_unit(branch));
            }
            return;
        }
        let is_space = |c: char| c.is_whitespace() || c == '\u{feff}';
        let end = text
            .strip_prefix(':')
            .map_or("", |end| end.trim_start_matches(is_space));
        if ends && (end.starts_with("then") || end.starts_with("catch")) {
            self.visible(true, branch_unit(end), true);
            return;
        }
        let end = if ends && text.starts_with('/') {
            "/"
        } else {
            ""
        };
        let unit = format!("{{{end}{}{mark}}}", code(self.dialect, text));
        self.visible(ends || outside, unit, starts || outside);
    }

    fn raw(&mut self, text: &str) {
        if self.dialect == Dialect::Svelte && text.is_empty() {
            return;
        }
        let unit = match self.open.last().map_or("", String::as_str) {
            "textarea" => format!("{:?}", text.strip_prefix('\n').unwrap_or(text)),
            "style" => {
                let letters = comments_last(text);
                let letters = letters
                    .chars()
                    .filter(|c| c.is_alphanumeric() && *c != '0')
                    .flat_map(char::to_lowercase);
                let packed = text.replace(is_space, "");
                let mut lines = packed.match_indices("//");
                let has_line = lines.any(|(at, _)| !packed[at + 2..].starts_with('*'));
                if has_line && packed.contains("/*") {
                    let mut letters: Vec<char> = letters.collect();
                    letters.sort_unstable();
                    letters.into_iter().collect()
                } else {
                    letters.collect()
                }
            }
            _ => {
                let text = code(self.dialect, &text.replace("<\\/", "</"));
                let mut words: Vec<&str> = text.split(' ').collect();
                words.sort_unstable();
                words.join(" ")
            }
        };
        if self.in_section()
            && let Some(last) = self.sections.last_mut()
        {
            last.push_str(&unit);
        } else {
            self.units.push(unit);
        }
    }

    fn in_section(&self) -> bool {
        self.dialect == Dialect::Svelte
            && matches!(self.open.as_slice(), [only] if is_section(only))
    }

    fn open(&mut self, tag: &Tag<'_>) {
        let name = self.name(tag.name);
        if self.dialect == Dialect::Svelte
            && let Some(last) = self.open.pop_if(|last| is_closed_by(last, &name))
        {
            self.end(&last);
        }
        let mut unit = format!("<{name}");
        let mut attributes: Vec<_> = tag.attributes.iter().collect();
        if self.dialect == Dialect::Svelte && name.starts_with("svelte:") {
            attributes.sort_by_key(|(name, _)| name.starts_with("/*"));
        }
        for (name, value) in attributes {
            unit.push(' ');
            if name.starts_with("//") || name.starts_with("/*") {
                let words: Vec<&str> = name.split_whitespace().collect();
                unit.push_str(&words.join(" "));
                continue;
            }
            unit.push_str(&attribute(self.dialect, &self.name(name), *value));
        }
        unit.push('>');
        if name == "datalist" {
            self.gap_before_list = self.gap;
        }
        if name == "title" {
            self.gap_before_title = self.gap && !self.free;
        }
        let top = self.open.is_empty();
        if self.dialect == Dialect::Svelte && top && is_section(&name) {
            self.rejected |= tag.closed && name != "svelte:options";
            self.sections.push(unit);
            if !tag.closed {
                self.open.push(name);
            }
            return;
        }
        match self.display(&name) {
            _ if self.dialect == Dialect::Vue && top => self.visible(true, unit, true),
            Display::Hidden => self.units.push(unit),
            Display::Inline => self.visible(false, unit, self.dialect == Dialect::Svelte),
            Display::InlineBlock => self.visible(false, unit, true),
            Display::Block => self.visible(true, unit, true),
        }
        let closed = tag.closed && self.dialect != Dialect::Html;
        if closed && !VOID.contains(&name.as_str()) {
            self.end(&name);
        } else if !tag.closed && !VOID.contains(&name.as_str()) {
            self.open.push(name);
        }
    }

    fn close(&mut self, name: &str) -> Option<()> {
        let name = match name {
            "/" => self.open.last().cloned().unwrap_or_default(),
            name => self.name(name),
        };
        if self.dialect == Dialect::Astro && VOID.contains(&name.as_str()) {
            return None;
        }
        let section = self.in_section();
        if name == "title" {
            self.gap = self.gap_before_title;
        }
        if let Some(at) = self.open.iter().rposition(|open| *open == name) {
            let closed = self.open.split_off(at);
            if self.dialect == Dialect::Astro && closed.len() > 1 {
                return self.reject();
            }
            if self.dialect == Dialect::Svelte {
                for name in closed.iter().skip(1).rev() {
                    self.end(name);
                }
            }
            let mut omitted = closed.iter().skip(1);
            if omitted.any(|name| display(name) == Display::Block) {
                self.gap = false;
            }
        } else if matches!(self.dialect, Dialect::Astro | Dialect::Svelte) {
            return self.reject();
        }
        if section {
            return Some(());
        }
        let start = format!("<{name}");
        let drops_spaces = self.dialect == Dialect::Astro
            && self.units.last().is_some_and(|last| {
                last.starts_with(&start)
                    && (last.contains(" set:")
                        || name == "slot"
                        || name.starts_with(char::is_uppercase))
            });
        if drops_spaces {
            self.gap = false;
        }
        self.end(&name);
        Some(())
    }

    fn end(&mut self, name: &str) {
        let unit = format!("</{name}>");
        if name == "datalist" {
            self.gap = self.gap_before_list;
        }
        match self.display(name) {
            Display::Hidden => self.units.push(unit),
            Display::Inline => self.visible(self.dialect == Dialect::Svelte, unit, false),
            Display::InlineBlock => self.visible(true, unit, false),
            Display::Block => self.visible(true, unit, true),
        }
    }
}

enum Read {
    Units(Vec<String>, Vec<bool>),
    Rejected,
    Unsure,
}

fn gaps_beside_inline(pieces: &[Piece<'_>]) -> Vec<bool> {
    let is_inline = |name: &str| matches!(display(name), Display::Inline | Display::InlineBlock);
    let (mut gaps, mut gap) = (Vec::new(), false);
    let mut previous: Option<&Piece<'_>> = None;
    for piece in pieces {
        match piece {
            Piece::Text(text) if text.chars().all(is_space) => {
                gap = true;
                continue;
            }
            Piece::Code(code) if is_written_space(code) => {
                gap = true;
                continue;
            }
            _ => {}
        }
        let ends = match previous {
            Some(Piece::Text(text)) => {
                gap |= text.ends_with(is_space);
                !matches!(piece, Piece::Text(_))
            }
            Some(Piece::Code(_)) => true,
            Some(Piece::Close(name)) => is_inline(name),
            Some(Piece::Open(tag)) => {
                (tag.closed || VOID.contains(&tag.name)) && is_inline(tag.name)
            }
            _ => false,
        };
        let starts = match piece {
            Piece::Text(text) => {
                gap |= text.starts_with(is_space);
                true
            }
            Piece::Code(_) => true,
            Piece::Open(tag) => is_inline(tag.name),
            _ => false,
        };
        if ends && starts {
            gaps.push(gap);
        }
        gap = false;
        previous = Some(piece);
    }
    gaps
}

fn decoded_spaces(text: &str, dialect: Dialect) -> String {
    let mut with_spaces = text.to_owned();
    if dialect == Dialect::Svelte {
        with_spaces = with_spaces
            .replace("&nbsp;", "\u{a0}")
            .replace('\u{b}', " ");
        for wide in [
            '\u{1680}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}',
        ]
        .into_iter()
        .chain('\u{2000}'..='\u{200a}')
        .chain(['\u{85}', '\u{feff}'])
        {
            with_spaces =
                with_spaces.replace(&format!("&#{};", u32::from(wide)), &wide.to_string());
        }
    }
    with_spaces
}

fn units(text: &str, dialect: Dialect) -> Read {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_start_matches(|c| is_space(c) || c == '\u{feff}');
    let text = if dialect == Dialect::Svelte {
        text.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
    } else {
        text.trim_end_matches(is_space)
    };
    let with_spaces = decoded_spaces(text, dialect);
    let text = with_spaces.as_str();
    let mut reader = Reader::new(text, dialect);
    let pieces = reader.read();
    if reader.rejected.get() {
        return Read::Rejected;
    }
    let mut walk = Walk {
        dialect,
        open: Vec::new(),
        behind_svg: None,
        units: Vec::new(),
        sections: Vec::new(),
        word: None,
        gap: false,
        gap_before_list: false,
        gap_before_title: false,
        free: true,
        line: false,
        page: dialect == Dialect::Vue && text.to_ascii_lowercase().contains("<html"),
        rejected: false,
    };
    let gaps = pieces
        .as_deref()
        .filter(|_| dialect == Dialect::Astro)
        .map_or_default(gaps_beside_inline);
    let walked = pieces.and_then(|pieces| {
        let mut previous = None;
        for (at, piece) in pieces.iter().enumerate() {
            walk.piece(piece, previous, at + 1 == pieces.len())?;
            previous = Some(piece);
        }
        Some(())
    });
    let left_open = match dialect {
        Dialect::Astro => !walk.open.is_empty(),
        Dialect::Svelte => walk.open.iter().any(|name| !may_stay_open(name)),
        Dialect::Vue => {
            let first = walk.open.first();
            !walk.page
                && first
                    .is_some_and(|name| name.starts_with(char::is_uppercase) || name == "template")
        }
        Dialect::Html => false,
    };
    if walk.rejected || walked.is_some() && left_open {
        return Read::Rejected;
    }
    if walked.is_none() || dialect == Dialect::Svelte && !walk.open.is_empty() {
        return Read::Unsure;
    }
    if dialect == Dialect::Svelte {
        walk.units = without_empty_results(walk.units);
    }
    walk.sections.sort_unstable();
    walk.units.append(&mut walk.sections);
    Read::Units(walk.units, gaps)
}

fn without_empty_then(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("then") {
        kept.push_str(before);
        if !after.trim_start().starts_with('}') {
            kept.push_str("then");
        }
        rest = after;
    }
    kept + rest
}

fn may_stay_open(name: &str) -> bool {
    matches!(
        name,
        "li" | "dt"
            | "dd"
            | "p"
            | "rt"
            | "rp"
            | "optgroup"
            | "option"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
    )
}

fn comments_last(text: &str) -> String {
    let (mut code, mut comments, mut rest) = (String::new(), String::new(), text);
    while let Some((before, comment)) = rest.split_once("/*") {
        if let Some(line) = before.find("//") {
            let end = rest[line..].find('\n').map_or(rest.len(), |end| line + end);
            code.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let (comment, after) = comment.split_once("*/").unwrap_or((comment, ""));
        code.extend([before, " "]);
        comments.extend([" ", comment]);
        rest = after;
    }
    code + rest + &comments
}

fn is_closed_by(open: &str, next: &str) -> bool {
    let closing: &[&str] = match open {
        "li" => &["li"],
        "dt" | "dd" => &["dt", "dd"],
        "rt" | "rp" => &["rt", "rp"],
        "option" => &["option", "optgroup"],
        "optgroup" => &["optgroup"],
        "thead" | "tbody" => &["tbody", "tfoot"],
        "tfoot" => &["tbody"],
        "tr" => &["tr", "tbody"],
        "td" | "th" => &["td", "th", "tr"],
        "p" => &[
            "address",
            "article",
            "aside",
            "blockquote",
            "div",
            "dl",
            "fieldset",
            "footer",
            "form",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "header",
            "hgroup",
            "hr",
            "main",
            "menu",
            "nav",
            "ol",
            "p",
            "pre",
            "section",
            "table",
            "ul",
        ],
        _ => &[],
    };
    closing.contains(&next)
}

fn has_text_beside_markup(code: &str) -> bool {
    if !code.starts_with('<') {
        return false;
    }
    let mut packed = String::with_capacity(code.len());
    for c in code.chars() {
        if !((c.is_whitespace() || c == '\u{feff}') && packed.ends_with('<')) {
            packed.push(c);
        }
    }
    let code = packed.as_str();
    let mut reader = Reader::new(code, Dialect::Astro);
    let Some(pieces) = reader.read() else {
        return code
            .rsplit_once('>')
            .is_some_and(|(_, tail)| !tail.trim().is_empty());
    };
    let mut depth = 0_usize;
    pieces.iter().any(|piece| {
        match piece {
            Piece::Open(tag) if !tag.closed && !VOID.contains(&tag.name) => depth += 1,
            Piece::Close(_) => depth = depth.saturating_sub(1),
            Piece::Text(text) => return depth == 0 && !text.trim().is_empty(),
            _ => {}
        }
        false
    })
}

fn branch_unit(branch: &str) -> String {
    let has_comment = branch.contains("/*") || branch.contains("//");
    let comment = if has_comment { " /*" } else { "" };
    let (name, binding) = branch.split_at(if branch.starts_with("then") { 4 } else { 5 });
    format!("{{:{name} {}{comment}}}", code(Dialect::Svelte, binding))
}

fn without_empty_results(units: Vec<String>) -> Vec<String> {
    let is_branch = |unit: &str| unit.starts_with("{:then") || unit.starts_with("{:catch");
    let mut kept: Vec<String> = Vec::with_capacity(units.len());
    for unit in units {
        if is_branch(&unit) || unit == "{/await}" {
            drop(kept.pop_if(|last| is_branch(last) && !last.contains("/*")));
        }
        kept.push(unit);
    }
    kept
}

fn is_section(name: &str) -> bool {
    matches!(name, "script" | "style" | "svelte:options")
}

fn script_end(text: &str, is_end: impl Fn(usize) -> bool) -> Option<usize> {
    let (mut in_comment, mut in_script) = (false, false);
    for (at, c) in text.char_indices() {
        let rest = &text[at..];
        if in_comment && rest.starts_with("-->") {
            (in_comment, in_script) = (false, false);
        } else if c == '<' && !in_comment && rest.starts_with("<!--") {
            in_comment = true;
        } else if c == '<' && is_end(at) {
            if !in_script {
                return Some(at);
            }
            in_script = false;
        } else if in_comment
            && rest
                .strip_prefix("<script")
                .is_some_and(|after| after.starts_with(|c| is_space(c) || matches!(c, '>' | '/')))
        {
            in_script = true;
        }
    }
    None
}

fn is_kept(name: &str) -> bool {
    matches!(name, "pre" | "listing" | "plaintext")
}

fn check(before: &str, after: &str, dialect: Dialect) -> Result<bool, String> {
    compared(before, after, dialect).or_else(|difference| {
        if dialect == Dialect::Svelte && holds_broken_code(before) {
            if before.contains("await") {
                return Ok(false);
            }
            let read = |text| decoded_spaces(text, dialect);
            return sorted_markup(&read(before), &read(after)).map(|_| false);
        }
        Err(difference)
    })
}

fn holds_broken_code(page: &str) -> bool {
    let typed = page.contains("lang=") && page.contains("ts");
    let kind = if typed {
        oxc_span::SourceType::ts().with_module(true)
    } else {
        oxc_span::SourceType::mjs()
    };
    let mut reader = Reader::new(page, Dialect::Svelte);
    let pieces = reader.read();
    pieces
        .as_ref()
        .unwrap_or(&reader.pieces)
        .iter()
        .any(|piece| match piece {
            Piece::Code(code) => is_broken(code, kind),
            Piece::Open(tag) => tag.attributes.iter().any(|(_, value)| match value {
                Some(Value::Code(code)) => !is_list(code, kind),
                Some(Value::Text(text)) => codes_in(text).any(|code| !is_list(code, kind)),
                _ => false,
            }),
            _ => false,
        })
}

fn codes_in(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let after = &rest[rest.find('{')? + 1..];
        let end = code_end(Dialect::Svelte, after)?;
        rest = &after[end..];
        Some(&after[..end])
    })
}

fn is_broken(code: &str, kind: oxc_span::SourceType) -> bool {
    let is_space = |c: char| c.is_whitespace() || c == '\u{feff}';
    if code.contains('\u{85}') {
        return true;
    }
    let code = code.trim_matches(is_space);
    let end = code.strip_prefix('/');
    if code.starts_with([':', '@']) || end.is_some_and(|end| !end.starts_with(['/', '*'])) {
        return false;
    }
    let Some(block) = code.strip_prefix('#') else {
        return !is_list(code, kind);
    };
    let Some(awaited) = block.trim_start_matches(is_space).strip_prefix("await") else {
        return false;
    };
    awaited_parts(awaited).is_none_or(|(value, _)| !parses_as(value, kind))
}

fn is_list(code: &str, kind: oxc_span::SourceType) -> bool {
    parses_as(&format!("[{code}\n]"), kind)
}

fn awaited_parts(code: &str) -> Option<(&str, Option<&str>)> {
    if parses(code) {
        return Some((code, None));
    }
    let mut ends: Vec<usize> = ["then", "catch"]
        .iter()
        .flat_map(|word| code.match_indices(word))
        .map(|(at, _)| at)
        .collect();
    ends.sort_unstable();
    let at = ends.into_iter().find(|&at| parses(&code[..at]))?;
    Some((&code[..at], Some(&code[at..])))
}

fn parses(code: &str) -> bool {
    parses_as(code, oxc_span::SourceType::ts().with_module(true))
}

fn parses_as(code: &str, kind: oxc_span::SourceType) -> bool {
    is_program(&format!("({code}\n)"), kind)
}

fn is_program(code: &str, kind: oxc_span::SourceType) -> bool {
    let allocator = oxc_allocator::Allocator::default();
    let parsed = oxc_parser::Parser::new(&allocator, code, kind).parse();
    parsed.diagnostics.is_empty()
}

fn compared(before: &str, after: &str, dialect: Dialect) -> Result<bool, String> {
    match (units(before, dialect), units(after, dialect)) {
        (Read::Units(before, gaps), Read::Units(after, gaps_after)) => {
            let compared = first_difference(&before, &after)?;
            let lost = gaps.iter().zip(&gaps_after).position(|(a, b)| *a && !*b);
            let same = gaps.len() == gaps_after.len();
            lost.filter(|_| same).map_or(Ok(compared && same), |at| {
                Err(format!("the gap {at} beside an inline element was lost"))
            })
        }
        (Read::Rejected, _) => Ok(false),
        _ => {
            let read = |text| {
                let text = decoded_spaces(text, dialect).replace("<\\/", "</");
                if dialect == Dialect::Svelte {
                    return without_empty_then(&text);
                }
                text
            };
            let [before, after] = [before, after].map(read);
            if before
                .split("<style")
                .skip(1)
                .filter_map(|style| style.split("</style").next())
                .any(|style| style.contains("</"))
            {
                return Ok(false);
            }
            sorted_markup(&before, &after).map(|_| false)
        }
    }
}

pub(super) fn html(before: &str, after: &str) -> Result<bool, String> {
    if before.replace("\r\n", "").contains('\r') {
        let read = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
        return html(&read(before), &read(after));
    }
    let (fence, page) = front_matter(before);
    let (fence_after, page_after) = front_matter(after);
    let (language, body) = fence.unwrap_or_default();
    let (language_after, body_after) = fence_after.unwrap_or_default();
    if fence.is_some() != fence_after.is_some() || language != language_after {
        return Err(format!("front matter {fence:?} became {fence_after:?}"));
    }
    if matches!(language, "" | "yaml") {
        _ = yaml(body, body_after)?;
    } else if language == "toml" {
        _ = toml(body, body_after)?;
    } else {
        _ = words(body, body_after)?;
    }
    if page.contains("{%%}") || page.contains("{%>") || page.contains("{{{}}") {
        return Ok(false);
    }
    check(page, page_after, Dialect::Html)
}

fn front_matter(text: &str) -> (Option<(&str, &str)>, &str) {
    let read = || {
        let (opening, body) = text.split_once('\n')?;
        let fence = opening
            .get(..3)
            .filter(|fence| ["---", "+++"].contains(fence))?;
        let language = opening[3..].trim();
        let is_blank = |c| matches!(c, ' ' | '\t' | '\r');
        if language.starts_with(|c: char| !c.is_alphanumeric())
            || language.contains("{{")
            || opening[3..].trim_matches(is_blank) != language
        {
            return None;
        }
        let mut at = 0;
        for line in body.split_inclusive('\n') {
            if line.strip_prefix(fence).is_some_and(|rest| {
                rest.trim_end_matches('\n')
                    .trim_matches(is_blank)
                    .is_empty()
            }) {
                let is_open = |(_, code): (&str, &str)| !code.contains("}}");
                if body[..at].rsplit_once("{{").is_some_and(is_open) {
                    return None;
                }
                let default = if fence == "+++" { "toml" } else { "yaml" };
                let language = if language.is_empty() {
                    default
                } else {
                    language
                };
                return Some(((language, &body[..at]), &body[at + 3..]));
            }
            at += line.len();
        }
        None
    };
    read().map_or((None, text), |(fence, page)| (Some(fence), page))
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

#[test]
fn a_lost_gap_beside_an_inline_element_of_astro_is_found() {
    let page = "<a>x</a>\n|\n<a>y</a>\n";
    assert_eq!(
        astro(page, "<a>x</a>|<a>y</a>\n"),
        Err("the gap 0 beside an inline element was lost".to_owned())
    );
    assert_eq!(astro(page, page), Ok(true));
    assert_eq!(astro("<a>x</a><a>y</a>", "<a>x</a>\n<a>y</a>\n"), Ok(true));
}

#[test]
fn code_that_becomes_text_behind_the_markup_of_astro_is_found() {
    for (page, changed) in [
        ("{(<b>x</b>) || a}", "{<b>x</b> || a}"),
        ("{(<b>x</b>) /* c */}", "{<b>x</b> /* c */}"),
        ("{(<b>x</b>) || <i>y</i>}", "{<b>x</b> || <i>y</i>}"),
        ("{(<br>) || <A />}", "{<br> || <A />}"),
    ] {
        assert!(astro(page, changed).is_err(), "{page}");
        assert_eq!(astro(page, page), Ok(true));
    }
    for page in [
        "{<b>x</b>}",
        "{<b>x</b>\n<i>y {a} z</i>}",
        "{<br><A b=\">\" />}",
    ] {
        let code = page.trim_matches(['{', '}']);
        assert_eq!(astro(&format!("{{({code})}}"), page), Ok(true), "{page}");
    }
}
