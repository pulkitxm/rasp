use std::cell::LazyCell;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::comments::{self, Comment, Lexed, is_within};
use crate::grammars::{self, Known};
use crate::lang::Lang;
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
    lexed: Lexed,
    markup_text: Vec<(usize, usize)>,
    prose_values: Vec<(usize, usize)>,
    yaml_blocks: Vec<YamlBlock<'a>>,
    scripts: Vec<(usize, usize)>,
    outside: Place,
    folds_lines: bool,
    is_unknown: bool,
}

#[derive(Debug)]
struct YamlBlock<'a> {
    start: usize,
    end: usize,
    indent: Option<usize>,
    chomping: &'a str,
}

const LITERAL_BLOCKS: &[&str] = &["rst", "adoc", "asciidoc"];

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
fn parsed(ctx: &FileCtx<'_>) -> Option<(Lexed, Vec<(usize, usize)>)> {
    matches!(ctx.lang, Lang::JavaScript | Lang::TypeScript)
        .then(|| crate::js_tokens::lex(ctx.text, ctx.path))
        .flatten()
        .map(|script| (script.lexed, script.markup_text))
}

#[cfg(not(feature = "js"))]
const fn parsed(_ctx: &FileCtx<'_>) -> Option<(Lexed, Vec<(usize, usize)>)> {
    None
}

impl<'a> Places<'a> {
    pub(crate) fn new(ctx: &FileCtx<'a>) -> Self {
        if ctx.lang != Lang::Text {
            return Self::of(ctx);
        }
        match grammars::known(ctx.path, ctx.text) {
            Some(Known::Like(lang)) => Self::of(&FileCtx::new(ctx.path, ctx.text, lang)),
            Some(Known::Grammar(grammar)) => Self {
                lexed: crate::quoting::scan(ctx.text, 0, grammar),
                ..Self::empty(ctx.text, Place::Value)
            },
            Some(Known::Prose) => Self {
                prose_values: prose_values(ctx),
                ..Self::empty(ctx.text, Place::Prose)
            },
            Some(Known::Markup) => Self::of_data(ctx.text),
            None => Self {
                is_unknown: true,
                ..Self::empty(ctx.text, Place::Value)
            },
        }
    }

    fn empty(text: &'a str, outside: Place) -> Self {
        Self {
            text,
            lexed: Lexed::default(),
            markup_text: Vec::new(),
            prose_values: Vec::new(),
            yaml_blocks: Vec::new(),
            scripts: Vec::new(),
            outside,
            folds_lines: false,
            is_unknown: false,
        }
    }

    fn of_data(text: &'a str) -> Self {
        let markup = crate::markup::scan(text);
        let mut strings = markup.attributes;
        strings.extend(markup.text);
        crate::quoting::join(&mut strings);
        Self {
            lexed: Lexed {
                comments: comments::lex(text, Lang::Html).comments,
                strings,
            },
            ..Self::empty(text, Place::Value)
        }
    }

    fn of(ctx: &FileCtx<'a>) -> Self {
        let (text, lang) = (ctx.text, ctx.lang);
        match lang {
            Lang::Markdown => {
                return Self {
                    lexed: comments::lex(text, lang),
                    prose_values: prose_values(ctx),
                    ..Self::empty(text, Place::Prose)
                };
            }
            Lang::Html if has_extension(ctx.path, &["xml"]) => return Self::of_data(text),
            Lang::Html | Lang::Vue | Lang::Svelte | Lang::Astro => {
                return Self::of_page(text, lang);
            }
            Lang::Yaml => {
                return Self {
                    lexed: comments::lex(text, lang),
                    yaml_blocks: yaml_blocks(text),
                    folds_lines: true,
                    ..Self::empty(text, Place::Value)
                };
            }
            _ => {}
        }
        let parsed = parsed(ctx);
        let may_hold_markup =
            parsed.is_none() && lang.is_js_family() && (text.contains("</") || text.contains("/>"));
        let outside = if is_strict(lang) && !may_hold_markup {
            Place::Code
        } else {
            Place::Value
        };
        let (mut lexed, markup_text) = parsed.unwrap_or_else(|| (ctx.lexed().clone(), Vec::new()));
        match lang {
            Lang::Php => lexed.strings.extend(page_around_php(text)),
            Lang::Makefile => lexed.strings.extend(makefile_values(text)),
            _ => {}
        }
        crate::quoting::join(&mut lexed.strings);
        Self {
            lexed,
            markup_text,
            ..Self::empty(text, outside)
        }
    }

    fn of_page(text: &'a str, lang: Lang) -> Self {
        let mut lexed = comments::lex(text, lang);
        if lang == Lang::Html {
            lexed.strings = comments::lex(text, Lang::Vue).strings;
        }
        let scripts = comments::script_blocks(text);
        let is_in_script = |&(start, _): &(usize, usize)| {
            scripts
                .iter()
                .any(|&(from, to)| (from..to).contains(&start))
        };
        lexed.strings.extend(elements(text));
        lexed.strings.extend(crate::markup::scan(text).attributes);
        if lang != Lang::Html {
            let templates = TEMPLATE.iter().flat_map(|regex| regex.find_iter(text));
            lexed.strings.extend(
                templates
                    .map(|found| (found.start(), found.end()))
                    .filter(|found| !is_in_script(found)),
            );
        }
        crate::quoting::join(&mut lexed.strings);
        let may_hold_markup = |&(start, end): &(usize, usize)| {
            text.get(start..end)
                .is_none_or(|script| script.contains("</"))
        };
        Self {
            lexed,
            scripts: if lang == Lang::Html {
                Vec::new()
            } else {
                let mut scripts = scripts;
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
        } else if self.comment(at).is_some() {
            Place::Comment
        } else if self
            .scripts
            .iter()
            .any(|&(start, end)| (start..end).contains(&at))
        {
            Place::Code
        } else {
            self.outside
        }
    }

    pub(crate) fn comment(&self, at: usize) -> Option<&Comment> {
        self.lexed.comment_at(at)
    }

    pub(crate) fn keep_line_end(&self, at: usize) -> bool {
        self.is_unknown || self.lexed.in_string(at)
    }

    fn keep_spaces(&self, start: usize, end: usize) -> bool {
        let before = self.text.get(..start).unwrap_or("");
        if self.is_unknown || is_within(&self.prose_values, end) {
            return true;
        }
        if let Some(block) = self.yaml_block(start) {
            let is_padding = (before.is_empty() || before.ends_with('\n'))
                && !self.text.get(start..end).unwrap_or("").contains('\t')
                && block.indent.is_some_and(|indent| end - start <= indent);
            return !is_padding;
        }
        !self.folds_lines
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

    pub(crate) fn keep(&self, start: usize, end: usize) -> bool {
        let before = self.ctx.text.get(..start).unwrap_or("");
        let backslashes = before.len() - before.trim_end_matches('\\').len();
        backslashes % 2 == 1 || (*self.may_hold && self.ctx.places().keep_spaces(start, end))
    }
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
        r"(?is)<pre\b.*?(?:</pre|\z)|<textarea\b.*?(?:</textarea|\z)|<!\[CDATA\[.*?(?:\]\]>|\z)",
    )
    .ok()
});

static TEMPLATE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("(?s)`[^`]*`").ok());

static ASSIGNMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^(?: *(?:export|override|private|unexport) +)*[^\t#=][^#=]*=").ok()
});

fn prose_values(ctx: &FileCtx<'_>) -> Vec<(usize, usize)> {
    let mut found: Vec<_> = crate::prose::inline_values(ctx.text).collect();
    if ctx.lang == Lang::Markdown {
        found.extend(crate::prose::markdown_code(ctx.text));
    } else if has_extension(ctx.path, LITERAL_BLOCKS) {
        found.extend(crate::prose::literal_blocks(ctx.text));
    }
    crate::quoting::join(&mut found);
    found
}

fn page_around_php(text: &str) -> Vec<(usize, usize)> {
    let page = crate::markup::scan(text);
    let mut found = page.attributes;
    found.extend(elements(text).filter(|&(start, _)| !is_within(&page.instructions, start)));
    let closed = page.instructions.last().map(|&(_, end)| end);
    found.extend(
        closed
            .filter(|&end| text.get(..end).is_some_and(|php| php.ends_with("?>")))
            .map(|end| (text.trim_end().len().max(end), text.len()))
            .filter(|(start, end)| start < end),
    );
    found
}

fn makefile_values(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut offset = 0;
    let (mut in_define, mut continues) = (false, false);
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let is_assignment = ASSIGNMENT
            .as_ref()
            .is_some_and(|regex| regex.is_match(line));
        let content = line.trim_end();
        if in_define || continues || is_assignment {
            let end = line.find(" #").map_or(offset, |comment| start + comment);
            found.push((start, if in_define { offset } else { end }));
            continues = content.ends_with('\\');
        }
        let first = content.split_whitespace().next();
        in_define = match first {
            Some("define") => true,
            Some("endef") => false,
            _ => in_define,
        };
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
        && !item.starts_with(['|', '>', '&', '!'])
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

fn last_yaml_chomping(text: &str) -> Option<&str> {
    yaml_blocks(text)
        .last()
        .filter(|block| block.end == text.len() && block.start < block.end)
        .map(|block| block.chomping)
}

fn is_unknown(ctx: &FileCtx<'_>) -> bool {
    ctx.lang == Lang::Text && grammars::known(ctx.path, ctx.text).is_none()
}

const RECORDED: &[&str] = &[
    "__fixtures__",
    "__snapshots__",
    "baseline",
    "baselines",
    "expected",
    "fixtures",
    "golden",
    "goldens",
    "snapshots",
    "test-data",
    "test_data",
    "testdata",
];

pub(crate) fn is_recorded(path: &str) -> bool {
    let folders = path.rsplit_once('/').map_or("", |(folders, _)| folders);
    folders.split('/').any(|folder| RECORDED.contains(&folder))
}

pub(crate) fn reads_crlf_as_lf(lang: Lang) -> bool {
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
    if is_unknown(ctx) {
        return true;
    }
    if !holds_long_literals(ctx) {
        return false;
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
    if is_unknown(ctx) {
        return true;
    }
    holds_long_literals(ctx)
        && ctx
            .places()
            .lexed
            .in_string(ctx.text.len().saturating_sub(1))
}
