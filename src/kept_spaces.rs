use std::cell::LazyCell;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::comments::{self, Comment, Lexed, is_within};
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
    yaml_blocks: Vec<YamlBlock<'a>>,
    scripts: Vec<(usize, usize)>,
    outside: Place,
    folds_lines: bool,
}

#[derive(Debug)]
struct YamlBlock<'a> {
    start: usize,
    end: usize,
    indent: Option<usize>,
    chomping: &'a str,
}

const PROSE: &[&str] = &["txt", "rst", "adoc"];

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
        let (text, lang) = (ctx.text, ctx.lang);
        let has_scripts = matches!(lang, Lang::Html | Lang::Vue | Lang::Svelte | Lang::Astro);
        let parsed = parsed(ctx);
        let may_hold_markup = || {
            parsed.is_none() && lang.is_js_family() && (text.contains("</") || text.contains("/>"))
        };
        let outside = match lang {
            Lang::Markdown => Place::Prose,
            Lang::Text if has_extension(ctx.path, PROSE) => Place::Prose,
            lang if is_strict(lang) && !has_scripts && !may_hold_markup() => Place::Code,
            _ => Place::Value,
        };
        let (mut lexed, markup_text) = parsed.unwrap_or_else(|| (ctx.lexed().clone(), Vec::new()));
        if lang == Lang::Html {
            lexed.strings = comments::lex(text, Lang::Vue).strings;
        }
        if has_scripts {
            lexed.strings.extend(elements(text));
        }
        crate::quoting::join(&mut lexed.strings);
        Self {
            text,
            lexed,
            markup_text,
            yaml_blocks: if lang == Lang::Yaml {
                yaml_blocks(text)
            } else {
                Vec::new()
            },
            scripts: if has_scripts && lang != Lang::Html {
                comments::script_blocks(text)
                    .into_iter()
                    .filter(|&(start, end)| {
                        !text
                            .get(start..end)
                            .is_some_and(|script| script.contains("</"))
                    })
                    .collect()
            } else {
                Vec::new()
            },
            outside,
            folds_lines: lang == Lang::Yaml,
        }
    }

    pub(crate) fn at(&self, at: usize) -> Place {
        if self.yaml_block(at).is_some()
            || self.lexed.in_string(at)
            || is_within(&self.markup_text, at)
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

    pub(crate) fn is_prose(&self) -> bool {
        self.outside == Place::Prose
    }

    fn keep_spaces(&self, start: usize, end: usize) -> bool {
        let before = self.text.get(..start).unwrap_or("");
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
        Lang::Python | Lang::Text => &["\"\"\"", "'''"],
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

pub(crate) fn keeps_missing_newline(ctx: &FileCtx<'_>) -> bool {
    if ctx.lang == Lang::Yaml {
        return last_yaml_chomping(ctx.text).is_some_and(|chomping| chomping != "-");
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
    holds_long_literals(ctx)
        && ctx
            .places()
            .lexed
            .in_string(ctx.text.len().saturating_sub(1))
}
