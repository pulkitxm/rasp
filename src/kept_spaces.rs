use std::borrow::Cow;
use std::cell::LazyCell;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use regex::Regex;

use crate::comments::{self, Comment, Lexed, is_within};
use crate::grammars::{self, Known};
use crate::lang::Lang;
use crate::plain::{self, Plain};
use crate::rules::FileCtx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Comment,
    Prose,
    Code,
    Value,
}

#[derive(Debug)]
pub(crate) struct Places<'a> {
    text: &'a str,
    lexed: Arc<Lexed>,
    markup_text: Vec<(usize, usize)>,
    prose_values: Vec<(usize, usize)>,
    yaml_blocks: Vec<YamlBlock<'a>>,
    scripts: Vec<(usize, usize)>,
    word_lists: Vec<(usize, usize)>,
    outside: Place,
    folds_lines: bool,
    unknown_from: usize,
    is_preformatted: bool,
}

#[derive(Debug)]
struct YamlBlock<'a> {
    start: usize,
    end: usize,
    indent: Option<usize>,
    chomping: &'a str,
}

pub(crate) type Script = (Arc<Lexed>, Vec<(usize, usize)>);

const fn is_strict(lang: Lang) -> bool {
    lang.is_js_family()
        || matches!(
            lang,
            Lang::Rust
                | Lang::Python
                | Lang::Go
                | Lang::Java
                | Lang::Kotlin
                | Lang::Swift
                | Lang::C
                | Lang::Cpp
                | Lang::CSharp
        )
}

#[cfg(feature = "js")]
pub(crate) fn parsed(ctx: &FileCtx<'_>) -> Option<Script> {
    matches!(ctx.lang, Lang::JavaScript | Lang::TypeScript)
        .then(|| crate::js_tokens::lex(ctx.text, ctx.path))
        .flatten()
        .map(|script| (script.lexed.into(), script.markup_text))
}

#[cfg(not(feature = "js"))]
pub(crate) const fn parsed(_ctx: &FileCtx<'_>) -> Option<Script> {
    None
}

#[cfg(feature = "js")]
fn reads_alike(text: &str, lexed: &Lexed) -> bool {
    if lexed.is_doubtful || lexed.has_doubtful_comments || lexed.needs_parser {
        return false;
    }
    let bytes = text.as_bytes();
    let holds = |mark: &str| memchr::memmem::find(bytes, mark.as_bytes()).is_some();
    let may_read_apart =
        |byte: u8| u8::from(byte | 2 == b'>') | u8::from(byte == b'\r') | u8::from(byte == b'\xE2');
    let mut apart = ["\r", "</", "/>", "<!--", "-->", "\u{2028}", "\u{2029}"].into_iter();
    !(crate::prose::holds_byte(text, may_read_apart) && apart.any(holds))
}

#[cfg(feature = "js")]
fn script(ctx: &FileCtx<'_>) -> Option<Script> {
    if !matches!(ctx.lang, Lang::JavaScript | Lang::TypeScript)
        || !reads_alike(ctx.text, ctx.lexed())
    {
        return ctx.parsed().cloned();
    }
    let mut lexed = Arc::clone(ctx.lexed());
    let is_trimmed = |comment: &Comment| comment.end - comment.start != comment.body.len();
    if lexed.comments.iter().any(is_trimmed) {
        for comment in &mut Arc::make_mut(&mut lexed).comments {
            if is_trimmed(comment) {
                let body = ctx.text.get(comment.start..comment.end).unwrap_or("");
                body.clone_into(&mut comment.body);
            }
        }
    }
    #[cfg(test)]
    if let Some((parsed, markup_text)) = ctx.parsed() {
        assert_eq!(format!("{parsed:?}"), format!("{lexed:?}"), "{}", ctx.text);
        assert!(markup_text.is_empty(), "{}", ctx.text);
    }
    Some((lexed, Vec::new()))
}

#[cfg(not(feature = "js"))]
fn script(ctx: &FileCtx<'_>) -> Option<Script> {
    ctx.parsed().cloned()
}

impl<'a> Places<'a> {
    pub(crate) fn new(ctx: &FileCtx<'a>) -> Self {
        if let Some(plain) = grammars::instead_of(ctx.path, ctx.lang) {
            return Self::of_plain(ctx.text, plain);
        }
        if ctx.lang.is_js_family() && ctx.text.starts_with(['<', '\u{feff}']) && is_xml(ctx.text) {
            return Self::of_data(ctx.text);
        }
        if ctx.lang != Lang::Text {
            return Self::of(ctx);
        }
        match grammars::known(ctx.path, ctx.text) {
            Some(Known::Like(lang)) => Self::of(&FileCtx::new(ctx.path, ctx.text, lang)),
            Some(Known::Plain(plain)) => Self::of_plain(ctx.text, plain),
            Some(Known::Prose) => Self::of_prose(ctx.text),
            Some(Known::Markup) => Self::of_data(ctx.text),
            None => Self::unknown(ctx.text),
        }
    }

    fn of_prose(text: &'a str) -> Self {
        Self {
            prose_values: crate::prose::text_values(text),
            ..Self::empty(text, Place::Prose)
        }
    }

    fn unknown(text: &'a str) -> Self {
        Self {
            unknown_from: 0,
            ..Self::empty(text, Place::Value)
        }
    }

    fn of_plain(text: &'a str, plain: &Plain) -> Self {
        let (comments, certain) = plain::comments(text, plain);
        if certain == 0 {
            return Self::unknown(text);
        }
        Self {
            lexed: Arc::new(Lexed {
                comments,
                ..Lexed::default()
            }),
            unknown_from: certain,
            ..Self::empty(text, Place::Value)
        }
    }

    fn empty(text: &'a str, outside: Place) -> Self {
        Self {
            text,
            lexed: Arc::default(),
            markup_text: Vec::new(),
            prose_values: Vec::new(),
            yaml_blocks: Vec::new(),
            scripts: Vec::new(),
            word_lists: Vec::new(),
            outside,
            folds_lines: false,
            unknown_from: usize::MAX,
            is_preformatted: false,
        }
    }

    fn of_data(text: &'a str) -> Self {
        let markup = crate::markup::scan(text, false);
        let mut strings = markup.attributes;
        strings.extend(markup.text);
        crate::quoting::join(&mut strings);
        Self {
            lexed: Arc::new(Lexed {
                comments: comments::lex(text, Lang::Html).comments,
                strings,
                ..Lexed::default()
            }),
            ..Self::empty(text, Place::Value)
        }
    }

    fn of(ctx: &FileCtx<'a>) -> Self {
        let (text, lang) = (ctx.text, ctx.lang);
        match lang {
            Lang::Markdown => {
                return Self {
                    lexed: comments::lex(text, lang).into(),
                    prose_values: crate::prose::markdown_values(
                        text,
                        has_extension(ctx.path, &["mdx"]),
                    ),
                    ..Self::empty(text, Place::Prose)
                };
            }
            Lang::Html if has_extension(ctx.path, &["xml"]) => return Self::of_data(text),
            Lang::Html | Lang::Vue | Lang::Svelte | Lang::Astro => {
                return Self::of_page(text, lang);
            }
            Lang::Yaml => {
                let lexed = comments::lex(text, lang);
                if lexed.is_doubtful {
                    return Self::unknown(text);
                }
                return Self {
                    lexed: lexed.into(),
                    yaml_blocks: yaml_blocks(text),
                    folds_lines: true,
                    ..Self::empty(text, Place::Value)
                };
            }
            _ => {}
        }
        let parsed = script(ctx);
        let may_hold_markup =
            parsed.is_none() && lang.is_js_family() && (text.contains("</") || text.contains("/>"));
        let outside = if is_strict(lang) && !may_hold_markup {
            Place::Code
        } else {
            Place::Value
        };
        let (mut lexed, markup_text) =
            parsed.unwrap_or_else(|| (Arc::clone(ctx.lexed()), Vec::new()));
        if lang == Lang::Php {
            let page = page_around_php(text);
            let lexed = Arc::make_mut(&mut lexed);
            lexed.strings.extend(page.strings);
            lexed.is_doubtful |= page.is_doubtful;
        }
        let is_preformatted = lang == Lang::Php && prints_preformatted_tags(text);
        if lexed.is_doubtful {
            return Self::unknown(text);
        }
        if lang == Lang::Makefile {
            let lexed = Arc::make_mut(&mut lexed);
            if let Some(script) = shell_named_as_a_makefile(text) {
                if script.is_doubtful {
                    return Self::unknown(text);
                }
                lexed.strings.extend(script.strings);
            }
            lexed.strings.extend(makefile_values(text));
        }
        if !crate::quoting::is_joined(&lexed.strings) {
            crate::quoting::join(&mut Arc::make_mut(&mut lexed).strings);
        }
        Self {
            lexed,
            markup_text,
            is_preformatted,
            ..Self::empty(text, outside)
        }
    }

    fn of_page(text: &'a str, lang: Lang) -> Self {
        let mut lexed = comments::lex(text, lang);
        if lang == Lang::Html {
            let page = comments::lex(text, Lang::Vue);
            lexed.strings = page.strings;
            lexed.is_doubtful = page.is_doubtful;
        }
        if lexed.is_doubtful {
            return Self::unknown(text);
        }
        let mut scripts = comments::script_blocks(text);
        crate::quoting::join(&mut scripts);
        lexed.strings.extend(comments::templates(text));
        let mut attributes = crate::markup::scan(text, true).attributes;
        let mut word_lists = attributes.clone();
        word_lists.retain(|&(start, end)| crate::keep::is_a_word_list(text, start, end));
        crate::quoting::join(&mut attributes);
        lexed.strings.extend(&attributes);
        lexed.strings.extend(elements(text));
        lexed
            .strings
            .extend(elements_outside(text, attributes.clone()));
        if lang != Lang::Html {
            let is_on_page = |at: &usize| !is_within(&scripts, *at) && !is_within(&attributes, *at);
            let ticks = || memchr::memchr_iter(b'`', text.as_bytes());
            let first = ticks().find(is_on_page);
            let last = ticks().rev().find(is_on_page);
            lexed
                .strings
                .extend(first.zip(last).filter(|(first, last)| first < last));
        }
        crate::quoting::join(&mut lexed.strings);
        let may_hold_markup = |&(start, end): &(usize, usize)| {
            text.get(start..end)
                .is_none_or(|script| script.contains("</"))
        };
        Self {
            lexed: lexed.into(),
            is_preformatted: keeps_white_space(text),
            word_lists,
            scripts: if lang == Lang::Html {
                Vec::new()
            } else {
                scripts.retain(|script| !may_hold_markup(script));
                scripts
            },
            ..Self::empty(text, Place::Value)
        }
    }

    pub(crate) fn at(&self, at: usize) -> Place {
        if self.yaml_block(at).is_some()
            || self.lexed.in_string(at)
            || is_within(&self.markup_text, at)
            || is_within(&self.prose_values, at)
        {
            Place::Value
        } else if self.comment(at).is_some() && !self.lexed.has_doubtful_comments {
            Place::Comment
        } else if is_within(&self.scripts, at) {
            Place::Code
        } else {
            self.outside
        }
    }

    pub(crate) fn comment(&self, at: usize) -> Option<&Comment> {
        self.lexed.comment_at(at)
    }

    pub(crate) fn is_in_a_parsed_comment(&self, at: usize) -> bool {
        self.outside == Place::Code
            && self.comment(at).is_some()
            && !is_within(&self.markup_text, at)
    }

    pub(crate) const fn is_unknown(&self, at: usize) -> bool {
        at >= self.unknown_from
    }

    pub(crate) const fn reason(&self, at: usize) -> &'static str {
        if self.is_unknown(at) {
            crate::keep::UNKNOWN
        } else {
            crate::keep::VALUE
        }
    }

    pub(crate) fn keep_line_end(&self, at: usize) -> bool {
        self.is_unknown(at) || self.lexed.in_string(at)
    }

    fn keep_spaces(&self, start: usize, end: usize) -> bool {
        let before = self.text.get(..start).unwrap_or("");
        if self.is_unknown(end) || self.is_preformatted || is_within(&self.prose_values, end) {
            return true;
        }
        if let Some(block) = self.yaml_block(start) {
            let is_padding = (before.is_empty() || before.ends_with('\n'))
                && !self.text.get(start..end).unwrap_or("").contains('\t')
                && block.indent.is_some_and(|indent| end - start <= indent);
            return !is_padding;
        }
        !self.folds_lines
            && !is_within(&self.word_lists, start)
            && (self.lexed.in_string(end)
                || (end == self.text.len() && self.lexed.in_string(start)))
    }

    fn yaml_block(&self, at: usize) -> Option<&YamlBlock<'a>> {
        let after = self.yaml_blocks.partition_point(|block| block.start <= at);
        self.yaml_blocks
            .get(..after)
            .and_then(<[_]>::last)
            .filter(|block| at < block.end)
    }
}

pub(crate) struct Spaces<'c, 'a> {
    ctx: &'c FileCtx<'a>,
    may_hold: LazyCell<bool, Box<dyn FnOnce() -> bool + 'c>>,
}

impl<'c, 'a> Spaces<'c, 'a> {
    pub(crate) fn new(ctx: &'c FileCtx<'a>) -> Self {
        Self {
            ctx,
            may_hold: LazyCell::new(Box::new(|| holds_long_literals(ctx))),
        }
    }

    pub(crate) fn reason(&self, at: usize) -> &'static str {
        if *self.may_hold {
            self.ctx.places().reason(at)
        } else {
            crate::keep::VALUE
        }
    }

    pub(crate) fn keep(&self, start: usize, end: usize) -> bool {
        let before = self.ctx.text.get(..start).unwrap_or("");
        let escape = if self.ctx.lang == Lang::PowerShell {
            '`'
        } else {
            '\\'
        };
        let escapes = before.len() - before.trim_end_matches(escape).len();
        escapes % 2 == 1 || (*self.may_hold && self.ctx.places().keep_spaces(start, end))
    }
}

fn is_xml(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.starts_with("<?xml") || text.starts_with("<!DOCTYPE")
}

fn prints_an_expression(text: &str) -> bool {
    let bytes = text.as_bytes();
    memchr::memchr_iter(b'=', bytes).any(|at| {
        let mut after = bytes.get(at + 1..).unwrap_or(&[]).iter();
        matches!(
            after.find(|byte| !matches!(byte, b' ' | b'\t' | b'\r')),
            Some(b'}' | b'!' | b':' | b'\n')
        )
    })
}

fn holds_long_literals(ctx: &FileCtx<'_>) -> bool {
    let marks: &[&str] = match ctx.lang {
        Lang::JavaScript | Lang::TypeScript if is_xml(ctx.text) => return true,
        Lang::C | Lang::Cpp => &["R\""],
        Lang::Java | Lang::Kotlin | Lang::Swift => &["\"\"\""],
        Lang::Python if prints_an_expression(ctx.text) => return true,
        Lang::Python => &["\"\"\"", "'''"],
        Lang::CSharp => &["\"\"\"", "@\"", "@$\""],
        Lang::Go => &["`"],
        Lang::JavaScript | Lang::TypeScript => &["`", "</", "/>"],
        _ => return true,
    };
    marks
        .iter()
        .any(|mark| memchr::memmem::find(ctx.text.as_bytes(), mark.as_bytes()).is_some())
}

pub(crate) fn has_extension(path: &str, extensions: &[&str]) -> bool {
    Path::new(path).extension().is_some_and(|ext| {
        extensions
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

static ELEMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<pre\b.*?(?:</pre|\z)|<listing\b.*?(?:</listing|\z)|<xmp\b.*?(?:</xmp|\z)|<plaintext\b.*|<docs\b.*?(?:</docs|\z)|<i18n\b.*?(?:</i18n|\z)|<textarea\b.*?(?:</textarea|\z)|<!\[CDATA\[.*?(?:\]\]>|\z)",
    )
    .ok()
});

static KEEPS_WHITE_SPACE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)white-?space(?:\s*:\s*|-)(?:pre-wrap|break-spaces|pre(?:$|[^-\w]))").ok()
});

static PREFORMATTED_TAG: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)<(?:pre|textarea|listing|xmp|plaintext)\b|<!\[CDATA\[").ok());

fn keeps_white_space(text: &str) -> bool {
    KEEPS_WHITE_SPACE
        .as_ref()
        .is_none_or(|regex| regex.is_match(text))
}

fn prints_preformatted_tags(text: &str) -> bool {
    let prints_a_tag = || {
        let Some(regex) = PREFORMATTED_TAG.as_ref() else {
            return true;
        };
        let mut tags = regex.find_iter(text).peekable();
        tags.peek().is_some() && {
            let page = crate::markup::scan(text, true);
            tags.any(|tag| is_within(&page.instructions, tag.start()))
        }
    };
    keeps_white_space(text) || (text.contains("?>") && prints_a_tag())
}

fn elements_outside(text: &str, mut hidden: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if ELEMENT.as_ref().is_none_or(|regex| !regex.is_match(text)) {
        return Vec::new();
    }
    hidden.extend(
        comments::lex(text, Lang::Html)
            .comments
            .iter()
            .map(|comment| (comment.start, comment.end)),
    );
    crate::quoting::join(&mut hidden);
    elements(&without(text, &hidden)).collect()
}

static ASSIGNMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^(?: *(?:export|override|private|unexport) +)*[^\t#=][^#=]*=|^\t\s*(?:(?:export|override|private) +)*[^\s:#=]+\s*[:?+!]*=").ok()
});

fn page_around_php(text: &str) -> Lexed {
    let page = crate::markup::scan(text, true);
    let is_php = |start: usize| is_within(&page.instructions, start);
    let attributes = page.attributes.clone();
    let mut found = page.attributes;
    found.extend(comments::templates(text));
    if !text.contains("</") {
        found.extend(page.text);
    }
    let scripts = comments::lex(text, Lang::Vue);
    found.extend(
        scripts
            .strings
            .into_iter()
            .filter(|&(start, _)| !is_php(start)),
    );
    found.extend(
        memchr::memmem::find_iter(text.as_bytes(), b"?>").filter_map(|close| {
            let end = close + 2;
            let rest = text.get(end..)?;
            let blank = rest.len() - rest.trim_start_matches([' ', '\t', '\r']).len();
            let is_whole = matches!(rest.as_bytes().get(blank), Some(b'\n') | None);
            (blank > 0 && is_whole).then_some((end, end + blank + 1))
        }),
    );
    found.extend(elements(text).filter(|&(start, _)| !is_php(start)));
    let mut hidden = page.instructions.clone();
    hidden.extend(attributes);
    found.extend(elements_outside(text, hidden));
    let closed = page.instructions.last().map(|&(_, end)| end);
    found.extend(
        closed
            .filter(|&end| text.get(..end).is_some_and(|php| php.ends_with("?>")))
            .map(|end| (text.trim_end().len().max(end), text.len()))
            .filter(|(start, end)| start < end),
    );
    Lexed {
        strings: found,
        is_doubtful: scripts.is_doubtful,
        ..Lexed::default()
    }
}

fn without<'a>(text: &'a str, spans: &[(usize, usize)]) -> Cow<'a, str> {
    if spans.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut left = String::with_capacity(text.len());
    let mut from = 0;
    for &(start, end) in spans {
        left.push_str(text.get(from..start).unwrap_or(""));
        left.extend(std::iter::repeat_n(' ', end.saturating_sub(start)));
        from = end;
    }
    left.push_str(text.get(from..).unwrap_or(""));
    Cow::Owned(left)
}

static SHELL_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)\A#!.*sh\b|^[ \t]*[A-Za-z_][\w.:+-]*[ \t]*\(\)[ \t]*(?:\{[ \t]*)?\r?$|^[ \t]*[A-Za-z_]\w*\+?="(?:[^"\\\n]|\\.)*$"#,
    )
    .ok()
});

fn shell_named_as_a_makefile(text: &str) -> Option<Lexed> {
    SHELL_LINE
        .as_ref()
        .is_some_and(|regex| regex.is_match(text))
        .then(|| crate::quoting::lex(text, Lang::Shell))
        .flatten()
}

fn makefile_values(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut offset = 0;
    let (mut defines, mut continues, mut is_joined) = (0_usize, false, false);
    let mut has_recipe = false;
    let mut joined: Option<(usize, String)> = None;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let is_assignment = ASSIGNMENT
            .as_ref()
            .is_some_and(|regex| regex.is_match(line));
        let content = line.trim_end();
        let is_blank = content.is_empty();
        let empties_a_recipe = is_blank && !has_recipe && line.starts_with('\t');
        if defines > 0 || continues || is_assignment || empties_a_recipe {
            found.push((start, offset));
            continues = content.ends_with('\\');
        }
        let ending = line.trim_end_matches(['\n', '\r']);
        let escapes = ending.len() - ending.trim_end_matches('\\').len();
        let was_joined = std::mem::replace(&mut is_joined, escapes % 2 == 1);
        if is_joined || was_joined {
            let (_, logical) = joined.get_or_insert_with(|| (start, String::new()));
            let kept = ending.len() - usize::from(is_joined);
            logical.push_str(ending.get(..kept).unwrap_or(ending));
            logical.push(' ');
        }
        if !is_joined
            && let Some((from, logical)) = joined.take()
            && !logical.starts_with('\t')
            && ASSIGNMENT
                .as_ref()
                .is_some_and(|regex| regex.is_match(&logical))
        {
            found.push((from, offset));
        }
        if !(was_joined || is_blank) {
            let is_recipe = line.starts_with('\t');
            if is_recipe || !content.trim_start().starts_with('#') {
                has_recipe = is_recipe;
            }
        }
        if was_joined || (defines > 0 && line.starts_with('\t')) {
            continue;
        }
        let mut words = content.split_whitespace();
        let first = words
            .by_ref()
            .find(|word| !matches!(*word, "override" | "export" | "private" | "unexport"));
        match first {
            Some("define") => defines += 1,
            Some("endef") => defines = defines.saturating_sub(1),
            _ => {}
        }
    }
    found
}

fn elements(text: &str) -> impl Iterator<Item = (usize, usize)> {
    ELEMENT
        .iter()
        .flat_map(|regex| regex.find_iter(text))
        .map(|found| (found.start(), found.end()))
}

static YAML_BLOCK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?:^|[:?-][ \t]+)(?:[&!]\S*[ \t]+)*[|>](?:([1-9])([+-]?)|([+-]?)([1-9]?))[ \t]*(?:[ \t]#.*)?$",
    )
    .ok()
});

struct OpenBlock<'a> {
    parent: Option<usize>,
    block: YamlBlock<'a>,
}

fn yaml_blocks(text: &str) -> Vec<YamlBlock<'_>> {
    let mut blocks = Vec::new();
    let mut open: Option<OpenBlock<'_>> = None;
    let mut above = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let code = content.trim_start_matches(' ');
        let indent = content.len() - code.len();
        let start = offset;
        offset += line.len();
        if let Some(OpenBlock { parent, block }) = &mut open {
            let is_inside = content.trim().is_empty()
                || parent.map_or_else(
                    || !content.starts_with("---") && !content.starts_with("..."),
                    |parent| indent > parent,
                );
            if is_inside {
                if !content.trim().is_empty() {
                    _ = block.indent.get_or_insert(indent);
                }
                continue;
            }
            block.end = start;
            blocks.extend(open.take().map(|open| open.block));
        }
        let is_alone = code.starts_with(['|', '>', '&', '!']);
        let parent = if is_alone {
            above
        } else {
            parent_of(content, code)
        };
        open = opened(code, parent, offset);
        if !is_alone && !code.is_empty() && !code.starts_with('#') {
            above = parent;
        }
    }
    blocks.extend(open.map(|open| YamlBlock {
        end: text.len(),
        ..open.block
    }));
    blocks
}

fn parent_of(content: &str, code: &str) -> Option<usize> {
    let mut rest = code;
    while let Some(item) = rest.strip_prefix("- ").map(str::trim_start)
        && !item.is_empty()
        && !item.starts_with(['#', '|', '>', '&', '!'])
    {
        rest = item;
    }
    (!content.starts_with("---")).then(|| content.len() - rest.len())
}

fn opened(code: &str, parent: Option<usize>, start: usize) -> Option<OpenBlock<'_>> {
    if code.starts_with('#') || !code.contains(['|', '>']) {
        return None;
    }
    let found = YAML_BLOCK.as_ref()?.captures(code)?;
    let part = |group: usize| found.get(group).map_or("", |part| part.as_str());
    let has_width = !part(1).is_empty() || !part(4).is_empty();
    Some(OpenBlock {
        parent,
        block: YamlBlock {
            start,
            end: start,
            indent: has_width.then_some(0),
            chomping: if part(2).is_empty() { part(3) } else { part(2) },
        },
    })
}

pub(crate) fn yaml_block_spans(text: &str) -> Vec<(usize, usize)> {
    if !text.contains(['|', '>']) {
        return Vec::new();
    }
    yaml_blocks(text)
        .iter()
        .map(|block| (block.start, block.end))
        .collect()
}

fn last_yaml_chomping(text: &str) -> Option<&str> {
    yaml_blocks(text)
        .last()
        .filter(|block| block.end == text.len() && block.start < block.end)
        .map(|block| block.chomping)
}

pub(crate) const fn reads_crlf_as_lf(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::Rust
            | Lang::TypeScript
            | Lang::JavaScript
            | Lang::Python
            | Lang::Go
            | Lang::Java
            | Lang::Yaml
            | Lang::Html
            | Lang::Markdown
    )
}

pub(crate) fn keeps_missing_newline(ctx: &FileCtx<'_>) -> bool {
    if ctx.lang == Lang::Yaml {
        return last_yaml_chomping(ctx.text).is_some_and(|chomping| chomping != "-");
    }
    if !holds_long_literals(ctx) {
        return false;
    }
    if ctx.places().is_unknown(ctx.text.len()) {
        return true;
    }
    let last_line = ctx.text.rsplit('\n').next().unwrap_or("");
    let may_open = ctx
        .places()
        .lexed
        .strings
        .last()
        .is_some_and(|&(_, end)| end >= ctx.text.len())
        || last_line.contains("<<")
        || last_line == "__END__";
    may_open && {
        let text = format!("{}\n", ctx.text);
        let ended = FileCtx::new(ctx.path, &text, ctx.lang);
        ended.places().lexed.in_string(ctx.text.len())
    }
}

pub(crate) fn keeps_blank_lines(ctx: &FileCtx<'_>) -> bool {
    if ctx.lang == Lang::Yaml {
        return last_yaml_chomping(ctx.text) == Some("+");
    }
    holds_long_literals(ctx)
        && (ctx.places().is_unknown(ctx.text.len())
            || ctx
                .places()
                .lexed
                .in_string(ctx.text.len().saturating_sub(1)))
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use crate::lang::Lang;
    use crate::rules::FileCtx;

    fn is_read_without_the_parser(text: &str) -> bool {
        let ctx = FileCtx::new("a.js", text, Lang::JavaScript);
        drop(super::script(&ctx));
        super::reads_alike(text, ctx.lexed())
    }

    #[test]
    fn only_a_script_that_the_lexer_reads_alike_skips_the_parser() {
        for text in [
            "a = 'b'; // c\n",
            "a = \"b / c\"; /* d ' e */\n",
            "'use strict';\na = 'it\\'s \\\n d';\n",
            "a = { 'b': \"https://c.d/e\" }; // it's\n",
            "a = ;\n",
            "a = 'b\nc = 1;\n",
            "#!/usr/bin/env node\na = 1;\n",
            "#!/usr/bin/env -S node // b 'c\na = 1;\n",
        ] {
            assert!(is_read_without_the_parser(text), "{text}");
        }
        for text in [
            "a = b / c / d;\n",
            "a = /'/.test(b);\n",
            "a = `b`;\n",
            "a = <b>it's</b>;\n",
            "a = <b/>;\n",
            "// a\u{2028}b = 'c';\n",
            "// a\rb = 'c';\n",
            "<!-- it's\na = 'b';\n",
            "a = 1; /* b\n",
        ] {
            assert!(!is_read_without_the_parser(text), "{text}");
        }
    }
}
