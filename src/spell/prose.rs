use std::cell::{LazyCell, OnceCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use markdown::mdast::Node;

use crate::comments::Comment;
use crate::diagnostic::Finding;
use crate::keep::Places;
use crate::keep::{self, holds};
use crate::kept_spaces::Place;
use crate::lang::Lang;
use crate::rules::FileCtx;

const NAME: &str = "not fixed: it may be a name";
const CODE: &str = "not fixed: part of code";
const OUTSIDE: &str = "not fixed: not in a plain paragraph";
const FOREIGN: &str = "not fixed: it may not be English";
const THE: &str = "the";
const ENGLISH: &[&str] = &[
    "because", "been", "between", "both", "cannot", "could", "didn't", "does", "doesn't", "don't",
    "each", "every", "how", "into", "isn't", "its", "only", "our", "should", "some", "than",
    "that", "their", "them", "there", "these", "they", "this", "those", "through", "using", "were",
    "what", "whether", "which", "with", "without", "would", "you", "your",
];
const SMALL: &[&str] = &[
    "a", "an", "are", "at", "be", "but", "by", "can", "has", "have", "is", "it", "of", "on", "so",
    "to", "used", "was", "we", "will",
];
const NOUNS: &[&str] = &[
    "argument",
    "attribute",
    "binary",
    "branch",
    "channel",
    "class",
    "column",
    "command",
    "constant",
    "directive",
    "directory",
    "endpoint",
    "enum",
    "event",
    "field",
    "file",
    "flag",
    "folder",
    "function",
    "header",
    "hook",
    "interface",
    "key",
    "label",
    "library",
    "macro",
    "method",
    "module",
    "name",
    "node",
    "object",
    "option",
    "package",
    "parameter",
    "plugin",
    "program",
    "property",
    "queue",
    "role",
    "script",
    "service",
    "setting",
    "struct",
    "table",
    "tag",
    "term",
    "tool",
    "topic",
    "type",
    "variable",
    "word",
];
const CALLS: &[&str] = &[
    "call", "called", "git", "install", "named", "run", "sudo", "use",
];
const REAL_WORDS: &[&str] = &[
    "algined",
    "buildd",
    "collapser",
    "darcula",
    "fallsback",
    "filetime",
    "gague",
    "invokable",
    "leafs",
    "occasionly",
    "precess",
    "requer",
    "requeue",
    "seeked",
    "similart",
    "skool",
    "structed",
    "vally",
    "vertex",
    "wheres",
];
const ABOUT_WORDS: &[&str] = &[
    "(sic)", "misspel", "rename", "spelled", "spelling", "spelt", "typo",
];
const SHORT_WORDS: &[&str] = &["and", "that", "the", "this", "with"];
const OTHERS: &[&str] = &[
    "ab", "af", "als", "att", "au", "auf", "aus", "aux", "av", "avec", "bei", "bij", "che", "con",
    "cu", "cun", "dan", "dans", "dari", "das", "de", "dei", "del", "della", "dem", "den", "der",
    "des", "det", "di", "du", "een", "ein", "eine", "el", "em", "er", "es", "est", "et", "het",
    "ich", "ik", "il", "ist", "je", "jest", "la", "las", "le", "les", "lo", "los", "met", "maar",
    "mit", "na", "niet", "ne", "nicht", "nie", "nous", "och", "oder", "og", "ou", "para", "pas",
    "por", "pour", "que", "qui", "sie", "som", "su", "sul", "sur", "till", "um", "uma", "un",
    "una", "und", "une", "untuk", "van", "vom", "von", "voor", "vous", "wat", "wir", "yang", "za",
    "ze", "zu", "zum", "zur",
];
const CODE_WORDS: &[&str] = &[
    "alter",
    "and",
    "begin",
    "changeset",
    "class",
    "const",
    "create",
    "def",
    "delete",
    "drop",
    "echo",
    "elif",
    "else",
    "end",
    "endif",
    "export",
    "exported",
    "extern",
    "from",
    "func",
    "global",
    "globals",
    "import",
    "include",
    "insert",
    "jshint",
    "jslint",
    "let",
    "noinspection",
    "raise",
    "return",
    "rollback",
    "select",
    "shellcheck",
    "sudo",
    "update",
    "var",
    "where",
    "while",
];
const SWITCHES: &[&str] = &[
    "ignore", "disable", "nolint", "noqa", "eslint", "pylint", "spell", "typos:",
];
const EXAMPLES: &[&str] = &[
    "```",
    "~~~",
    "::\n",
    "::\r\n",
    "@example",
    "@code",
    "\\code",
    "<pre",
    "<code",
    "<samp",
    "<tt>",
    "<screen",
    "<programlisting",
    "verbatim",
    "\\dot",
    "\\msc",
    "@startuml",
    "htmlonly",
    "|[",
    "{@snippet",
    "{@literal",
    "\\f[",
    ">>>",
    "Output:",
    "Example:",
    "Usage:",
    ".EXAMPLE",
];
const FEWEST_WORDS: usize = 3;
const SHORTEST_WORD: usize = 5;
const MOST_SLIPS: usize = 2;
const LONGEST_CHANGE: usize = 3;
const TAB: usize = 8;
const BOM: char = '\u{feff}';
const DEEPEST: usize = 100;
const LONGEST_LINE: usize = 1000;
const LARGEST_DOCUMENT: usize = 256 << 10;
const LARGEST_COMMENT: usize = 16 << 10;
const MOST_LINES: usize = 5000;
const MOST_LISTS: usize = 8;
const MOST_MARKS: usize = 8000;
const MOST_MARKS_IN_A_LINE: usize = 200;
const TAGS: &[&str] = &["code", "Code", "kbd", "math", "pre", "samp"];
const TEMPLATES: &[&str] = &[
    "$$",
    "\\[",
    "\\begin{",
    "{%",
    "{{",
    "<%",
    "\n@startuml",
    "\n#+",
    "\n<<<<<<<",
    "\n$ ",
    "\n.. ",
    "--8<--",
    ":::",
    "\n;;;",
];
const LABELS: &[&str] = &[
    "todo", "note", "fixme", "hack", "warning", "bug", "xxx", "nb",
];
const MARKERS: [char; 9] = ['/', '*', '#', '!', ';', '-', '%', '"', '<'];
const CLOSERS: [char; 7] = ['.', ',', ';', '!', '?', ')', '\u{201d}'];
const OPENERS: &[&str] = &[" '", "('", " \u{2018}", "\u{201c}"];
const CODE_MARKS: [char; 13] = [
    '=', '{', '}', '<', '>', '|', ';', '$', '\\', '@', '[', ']', '\t',
];

struct Prose<'a> {
    text: &'a str,
    lang: Lang,
    places: Places<'a>,
    examples: OnceCell<Vec<bool>>,
    page: Page,
    unknown: bool,
    is_jsx: bool,
    comments_are_code: bool,
}

#[derive(Default)]
struct Page {
    paragraphs: Vec<Range<usize>>,
    code: Vec<Range<usize>>,
    start: usize,
}

struct Line<'a> {
    before: &'a str,
    word: &'a str,
    after: &'a str,
}

impl<'a> Prose<'a> {
    fn new(ctx: &'a FileCtx<'a>) -> Self {
        let (text, lang) = (ctx.text, ctx.lang);
        let name = ctx.path.to_ascii_lowercase();
        let places = Places::new(ctx);
        Self {
            text,
            lang,
            examples: OnceCell::new(),
            page: if lang == Lang::Markdown {
                Page::read(text)
            } else {
                Page::default()
            },
            unknown: lang == Lang::Text
                || [".mdx", "justfile"].iter().any(|end| name.ends_with(end)),
            is_jsx: holds(text, "</")
                && [".js", ".jsx", ".tsx"]
                    .iter()
                    .any(|end| name.ends_with(end)),
            comments_are_code: match lang {
                _ if ["<!-->", "<!--->", "--!>"]
                    .iter()
                    .any(|odd| holds(text, odd)) =>
                {
                    true
                }
                Lang::JavaScript | Lang::TypeScript => {
                    memchr::memchr_iter(b'`', text.as_bytes()).count() % 2 == 1
                        || holds(text, "String.raw")
                }
                Lang::Go => holds(text, "\"C\"") || holds(text, "func Example"),
                Lang::Python => holds(text, "# /// "),
                _ => false,
            },
            places,
        }
    }

    fn reason(&self, start: usize, end: usize, fix: &str) -> Option<&'static str> {
        if self.unknown {
            return Some(keep::UNKNOWN);
        }
        if holding(&self.page.code, start).is_some() {
            return Some(CODE);
        }
        let place = self.places.at(start);
        let is_comment = matches!(place, Place::Comment);
        let own = match place {
            Place::Value => return Some(keep::VALUE),
            Place::Code => return Some(CODE),
            Place::Prose => match holding(&self.page.paragraphs, start) {
                Some(paragraph) if end <= paragraph.end => Some(paragraph.clone()),
                _ => return Some(OUTSIDE),
            },
            Place::Comment => self.comment(start),
        };
        let Some(own) = own else { return Some(CODE) };
        let around = if is_comment {
            own.clone()
        } else {
            0..self.text.len()
        };
        let (Some(line), Some(own_line)) = (
            Line::around(self.text, &around, start, end),
            Line::around(self.text, &own, start, end),
        ) else {
            return Some(NAME);
        };
        let is_common = [&[THE], ENGLISH, SMALL].iter().any(|list| is_in(list, fix));
        let is_code = own_line.holds_code_marks() || is_comment && self.is_directive(&own, &line);
        if is_code {
            Some(CODE)
        } else if line.holds_a_name(is_common)
            || line.is_about(fix)
            || self.goes_on_with_a_name(&own, start, &line, is_common)
            || is_comment && line.words() < FEWEST_WORDS
        {
            Some(NAME)
        } else {
            (!line.is_english(is_common)).then_some(FOREIGN)
        }
    }

    fn goes_on_with_a_name(
        &self,
        own: &Range<usize>,
        at: usize,
        line: &Line<'_>,
        is_common: bool,
    ) -> bool {
        let is_open = |text: &str| {
            ['"', '`']
                .iter()
                .any(|mark| text.matches(*mark).count() % 2 == 1)
        };
        let from = at.saturating_sub(LONGEST_LINE).max(own.start);
        let since = self.text.as_bytes().get(from..at).unwrap_or(&[]);
        let is_quoted = since.split(|byte| *byte == b'"').count() % 2 == 0;
        let above = at
            .checked_sub(line.before.len() + 1)
            .and_then(|end| self.text.get(..end))
            .unwrap_or("");
        let start = memchr::memrchr(b'\n', above.as_bytes()).map_or(0, |newline| newline + 1);
        let above = above.get(start..).unwrap_or("");
        let is_first = !line.before.contains(char::is_alphanumeric);
        let previous = above.split_whitespace().next_back().unwrap_or("");
        is_quoted
            || is_open(above)
            || is_first && !is_common && (CALLS.contains(&previous) || is_a_kind(previous))
    }

    fn comment(&self, at: usize) -> Option<Range<usize>> {
        let comments = &self.places.lexed().comments;
        let after = comments.partition_point(|comment| comment.start <= at);
        let index = after.checked_sub(1)?;
        let comment = comments.get(index)?;
        let body = self.text.get(comment.start..comment.end)?;
        let is_code = self.comments_are_code
            || body.len() > LARGEST_COMMENT
            || self.is_markup() && !body.starts_with("<!--")
            || starts_a_directive(body)
            || !self.margin(comment.start)?.trim_start().is_empty()
            || self.continues_a_line(comment.start)
            || *self
                .examples
                .get_or_init(|| examples(self.text, comments))
                .get(index)?;
        (!is_code).then_some(comment.start..comment.end)
    }

    const fn is_markup(&self) -> bool {
        matches!(
            self.lang,
            Lang::Html | Lang::Vue | Lang::Svelte | Lang::Astro | Lang::Markdown
        )
    }

    fn continues_a_line(&self, at: usize) -> bool {
        let above = self
            .text
            .get(..at)
            .unwrap_or("")
            .trim_end_matches([' ', '\t']);
        let above = above.strip_suffix('\n').unwrap_or("").trim_end();
        let last = above.rsplit('\n').next().unwrap_or("").trim_start();
        let is_code = above.is_empty()
            || above.ends_with("=>")
            || above.ends_with([';', '{', '}', ',', '(', ')', '[', ']', ':', '/']);
        above.ends_with('\\') || self.is_jsx && (!is_code || last.starts_with('{'))
    }

    fn margin(&self, at: usize) -> Option<&str> {
        let begin = memchr::memrchr(b'\n', self.text.as_bytes().get(..at)?);
        self.text.get(begin.map_or(0, |begin| begin + 1)..at)
    }

    fn is_directive(&self, comment: &Range<usize>, line: &Line<'_>) -> bool {
        let unmarked = line.before.trim_start().trim_start_matches(MARKERS);
        let is_marked = unmarked.len() < line.before.trim_start().len();
        let is_indented = if is_marked {
            indent(unmarked) != 1
        } else {
            let body = self.text.get(comment.clone()).unwrap_or("");
            let own = indent(line.before);
            let margin = self.margin(comment.start).map_or(0, indent);
            own >= margin + TAB || smallest_indent(body) != Some(own)
        };
        let body = unmarked.trim_start();
        let starts_with_a_word = body
            .chars()
            .next()
            .is_none_or(|c| c.is_alphabetic() || c == '(');
        let has_a_key = body
            .split_whitespace()
            .take(2)
            .any(|word| word.contains(':') && !is_label(word));
        is_indented
            || !starts_with_a_word
            || has_a_key
            || is_a_command(body.split_whitespace().next().unwrap_or(line.word))
            || is_switch(line.before)
            || is_switch(line.after)
    }
}

fn is_label(word: &str) -> bool {
    let label = word.trim_end_matches(':');
    is_in(LABELS, label.split('(').next().unwrap_or(label))
}

fn is_a_command(word: &str) -> bool {
    let is_loud = word.len() > 1 && word.bytes().all(|byte| byte.is_ascii_uppercase());
    CODE_WORDS.contains(&word) || is_loud && !is_label(word)
}

fn is_switch(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    SWITCHES.iter().any(|switch| lower.contains(switch))
}

fn starts_a_directive(comment: &str) -> bool {
    let body = comment.trim_start_matches(MARKERS);
    let first = body.trim_start().lines().next().unwrap_or("");
    body.starts_with(|c: char| !c.is_whitespace())
        || is_switch(first)
        || first.split_whitespace().next().is_some_and(is_a_command)
}

fn indent(text: &str) -> usize {
    text.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { TAB } else { 1 })
        .sum()
}

fn smallest_indent(comment: &str) -> Option<usize> {
    let lines = comment.lines().skip(1).map(|line| (line, line.trim()));
    lines
        .filter(|(_, body)| !body.is_empty() && !body.starts_with(MARKERS))
        .map(|(line, _)| indent(line))
        .min()
}

fn without_a_mark(before: &str, begin: usize) -> &str {
    before
        .strip_prefix('\u{feff}')
        .filter(|_| begin == 0)
        .unwrap_or(before)
}

impl<'a> Line<'a> {
    fn around(text: &'a str, within: &Range<usize>, start: usize, end: usize) -> Option<Self> {
        let bytes = text.as_bytes();
        let left = start.saturating_sub(LONGEST_LINE).max(within.start);
        let begin = memchr::memrchr(b'\n', bytes.get(left..start)?)
            .map(|at| left + at + 1)
            .or_else(|| (left == within.start).then_some(left))?;
        let right = (end + LONGEST_LINE).min(within.end);
        let stop = memchr::memchr(b'\n', bytes.get(end..right)?)
            .map(|at| end + at)
            .or_else(|| (right == within.end).then_some(right))?;
        Some(Self {
            before: without_a_mark(text.get(begin..start)?, begin),
            word: text.get(start..end)?,
            after: text.get(end..stop)?.trim_end_matches('\r'),
        })
    }

    fn words(&self) -> usize {
        self.before.split_whitespace().count() + self.after.split_whitespace().count()
    }

    fn holds_code_marks(&self) -> bool {
        let before = self.before.trim_start().trim_start_matches(MARKERS);
        let after = self.after.trim_end().trim_end_matches(['*', '/', '-', '>']);
        before.contains(CODE_MARKS) || after.contains(CODE_MARKS)
    }

    fn holds_a_name(&self, is_common: bool) -> bool {
        let is_quoted = self.before.matches('"').count() % 2 == 1
            || self.before.matches('`').count() % 2 == 1
            || OPENERS.iter().any(|opener| self.before.contains(opener));
        let previous = self.before.split_whitespace().next_back().unwrap_or("");
        let next = self.after.trim_start_matches(CLOSERS).trim_start();
        let after = next
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or("");
        !self.stands_alone()
            || !self.is_plain(next)
            || is_quoted
            || !is_common && (CALLS.contains(&previous) || is_a_kind(previous) || is_a_kind(after))
            || previous.starts_with('-') && previous.contains(char::is_alphanumeric)
            || next.starts_with(|c: char| c.is_ascii_digit() || c == '-')
    }

    fn is_about(&self, fix: &str) -> bool {
        [self.before, self.after].iter().any(|side| {
            let lower = side.to_lowercase();
            lower.contains(&fix.to_lowercase()) && fix.len() >= SHORTEST_WORD
                || ABOUT_WORDS.iter().any(|about| lower.contains(about))
        })
    }

    fn stands_alone(&self) -> bool {
        let outside = self.before.strip_suffix('(');
        let starts = outside
            .unwrap_or(self.before)
            .chars()
            .next_back()
            .is_none_or(|c| c == ' ' || outside.is_none() && c == '(');
        let rest = self.after.trim_start_matches(CLOSERS);
        starts && (rest.is_empty() || rest.starts_with(' ') || rest.starts_with("*/"))
    }

    fn is_plain(&self, next: &str) -> bool {
        let mut letters = self.word.chars();
        let is_title = letters.next().is_some_and(char::is_uppercase);
        let said = self.before.trim_end().trim_end_matches(MARKERS).trim_end();
        letters.all(char::is_lowercase)
            && (!is_title
                || (said.is_empty() || said.ends_with(['.', '!', '?']))
                    && !next.starts_with(char::is_uppercase))
    }

    fn is_english(&self, is_common: bool) -> bool {
        let sides = [self.before, self.after];
        if sides
            .iter()
            .any(|side| side.contains(|c: char| c.is_alphabetic() && !c.is_ascii()))
        {
            return false;
        }
        let words: HashSet<String> = sides
            .into_iter()
            .flat_map(|side| side.split(|c: char| !c.is_ascii_alphabetic() && c != '\''))
            .map(str::to_ascii_lowercase)
            .collect();
        let known = |list: &[&str]| {
            words
                .iter()
                .filter(|word| list.contains(&word.as_str()))
                .count()
        };
        let clear = known(ENGLISH) + 2 * known(&[THE]);
        let small = known(SMALL);
        known(OTHERS) == 0 && (clear > 1 || clear == 1 && (is_common || small > 1))
    }
}

fn is_a_kind(word: &str) -> bool {
    NOUNS.contains(&word)
        || word
            .strip_suffix('s')
            .is_some_and(|one| NOUNS.contains(&one))
}

const DOUBTFUL: &[&str] = &["mmaped"];

fn is_certain(word: &str, fix: &str) -> bool {
    let (word, fix) = (word.to_lowercase(), fix.to_lowercase());
    if DOUBTFUL.contains(&word.as_str()) {
        return false;
    }
    let sorted = |text: &str| {
        let mut letters: Vec<char> = text.chars().collect();
        letters.sort_unstable();
        letters
    };
    let is_swapped = sorted(&word) == sorted(&fix);
    let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
        a.zip(b).take_while(|(a, b)| a == b).count()
    };
    let (long, other) = (word.chars().count(), fix.chars().count());
    let start = same(&mut word.chars(), &mut fix.chars());
    let end = same(&mut word.chars().rev(), &mut fix.chars().rev()).min(long.min(other) - start);
    let changed = long.max(other) - start - end;
    let is_doubled = word
        .strip_prefix(fix.as_str())
        .is_some_and(|rest| fix.ends_with(rest));
    let is_another_form = start == long || start == other && !is_doubled;
    let is_variant = word.contains("eable") && fix.contains("able") && !fix.contains("eable");
    !REAL_WORDS.iter().any(|real| word.starts_with(real))
        && !is_variant
        && !is_another_form
        && start > 0
        && (is_swapped && SHORT_WORDS.contains(&fix.as_str())
            || long >= SHORTEST_WORD && changed <= LONGEST_CHANGE)
}

fn is_in(words: &[&str], word: &str) -> bool {
    words.iter().any(|known| known.eq_ignore_ascii_case(word))
}

fn examples(text: &str, comments: &[Comment]) -> Vec<bool> {
    let mut found = vec![false; comments.len()];
    let mut group = 0..0;
    let mut holds_one = false;
    for (index, comment) in comments.iter().enumerate() {
        let last_end = index.checked_sub(1).and_then(|last| comments.get(last));
        let between = text
            .get(last_end.map_or(0, |last| last.end)..comment.start)
            .unwrap_or("");
        let follows = between.matches('\n').count() <= 2
            && (between.trim().is_empty() || between.trim_start().starts_with("#["));
        if !follows {
            mark(&mut found, group, holds_one);
            group = index..index;
            holds_one = false;
        }
        let body = text.get(comment.start..comment.end).unwrap_or("");
        holds_one = holds_one
            || body.trim_end().ends_with("::")
            || EXAMPLES.iter().any(|example| body.contains(example));
        group.end = index + 1;
    }
    mark(&mut found, group, holds_one);
    found
}

fn mark(found: &mut [bool], range: Range<usize>, is_code: bool) {
    if let Some(range) = found.get_mut(range) {
        range.fill(is_code);
    }
}

fn holding(spans: &[Range<usize>], at: usize) -> Option<&Range<usize>> {
    let after = spans.partition_point(|span| span.start <= at);
    let span = spans.get(after.checked_sub(1)?)?;
    (at < span.end).then_some(span)
}

fn is_tame(text: &str) -> bool {
    let is_mark = |byte: &u8| matches!(byte, b'[' | b'>' | b'*' | b'_' | b'~' | b'`' | b'<' | b'&');
    let marks = |text: &str| text.as_bytes().iter().filter(|byte| is_mark(byte)).count();
    text.len() <= LARGEST_DOCUMENT
        && text.lines().count() <= MOST_LINES
        && marks(text) <= MOST_MARKS
        && text.lines().all(|line| {
            let words = line.split([' ', '\t']).filter(|word| !word.is_empty());
            marks(line) <= MOST_MARKS_IN_A_LINE
                && indent(line) <= DEEPEST
                && words.take_while(|word| is_a_list_marker(word)).count() <= MOST_LISTS
        })
}

fn is_a_list_marker(word: &str) -> bool {
    let number = word.trim_end_matches(['.', ')']);
    matches!(word, "-" | "+" | "*" | ">")
        || number.len() < word.len() && number.bytes().all(|byte| byte.is_ascii_digit())
}

fn front_matter(root: &Node) -> usize {
    let first = root.children().and_then(|children| children.first());
    let Some(Node::Yaml(_) | Node::Toml(_)) = first else {
        return 0;
    };
    let position = first.and_then(Node::position);
    position.map_or(0, |position| position.end.offset)
}

fn holds_an_open_tag(line: &str) -> bool {
    line.contains('<')
        && TAGS.iter().any(|tag| {
            line.matches(&format!("<{tag}")).count() != line.matches(&format!("</{tag}")).count()
        })
}

fn starts_with_a_key(text: &str) -> bool {
    text.split_once(':').is_some_and(|(key, rest)| {
        !key.is_empty()
            && key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            && rest.starts_with([' ', '\n', '\r'])
    })
}

fn holds_loose_keys(body: &str) -> bool {
    let mut is_first = true;
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let is_rule = matches!(line.trim(), "---" | "+++");
        if is_rule && lines.peek().is_some_and(|next| starts_with_a_key(next))
            || is_first && starts_with_a_key(line)
        {
            return true;
        }
        is_first = is_first && line.trim().is_empty();
    }
    false
}

impl Page {
    fn read(text: &str) -> Self {
        let mut options = markdown::ParseOptions::gfm();
        options.constructs.frontmatter = true;
        let mut page = Self::default();
        if is_tame(text)
            && let Ok(root) = markdown::to_mdast(text, &options)
        {
            page.collect(&root, true);
            page.start = front_matter(&root);
        }
        page.code.sort_unstable_by_key(|span| span.start);
        page.paragraphs.sort_unstable_by_key(|span| span.start);
        if page.is_a_template(text) {
            page.paragraphs.clear();
        }
        page
    }

    fn is_a_template(&self, text: &str) -> bool {
        let body = text.trim_start_matches(BOM);
        let ends = self.code.iter().map(|span| span.end);
        let starts = self.code.iter().map(|span| span.start);
        std::iter::once(0)
            .chain(ends)
            .zip(starts.chain([text.len()]))
            .filter_map(|(from, to)| text.get(from..to))
            .any(|part| TEMPLATES.iter().any(|template| part.contains(template)))
            || body.starts_with(";;;")
            || body.lines().any(holds_an_open_tag)
            || body.starts_with("<%")
            || body.starts_with(".. ")
            || holds_loose_keys(text.get(self.start..).unwrap_or("").trim_start_matches(BOM))
    }

    fn collect(&mut self, node: &Node, is_plain: bool) {
        let span = |node: &Node| {
            let position = node.position()?;
            Some(position.start.offset..position.end.offset)
        };
        if matches!(node, Node::Code(_) | Node::InlineCode(_)) {
            self.code.extend(span(node));
        }
        let children = node.children().map_or(&[][..], Vec::as_slice);
        let is_paragraph = is_plain
            && matches!(node, Node::Paragraph(_))
            && !children.iter().any(|child| matches!(child, Node::Html(_)));
        for child in children {
            if is_paragraph && matches!(child, Node::Text(_)) {
                self.paragraphs.extend(span(child));
            }
            let stays_plain = matches!(
                child,
                Node::Blockquote(_)
                    | Node::List(_)
                    | Node::ListItem(_)
                    | Node::Paragraph(_)
                    | Node::FootnoteDefinition(_)
            );
            self.collect(child, is_plain && stays_plain);
        }
    }
}

pub(super) fn fix_only_prose(rel: &str, text: &str, found: &mut [Finding]) {
    let ctx = FileCtx::new(rel, text, Lang::detect(rel));
    let prose = LazyCell::new(|| Prose::new(&ctx));
    let mut names = HashSet::new();
    let mut slips: HashMap<String, usize> = HashMap::new();
    let word = |finding: &Finding| {
        let word = text.get(finding.start..finding.end).unwrap_or("");
        word.to_lowercase()
    };
    for finding in found.iter_mut() {
        let Some(fix) = &finding.fix else { continue };
        *slips.entry(word(finding)).or_default() += 1;
        let reason = if is_certain(&word(finding), &fix.replacement) {
            prose.reason(fix.start, fix.end, &fix.replacement)
        } else {
            Some(NAME)
        };
        if let Some(reason) = reason {
            if reason == CODE {
                _ = names.insert(word(finding));
            }
            finding.lose_fix(reason);
        }
    }
    let mut has_right_word: HashMap<String, bool> = HashMap::new();
    for finding in found.iter_mut() {
        let Some(fix) = &finding.fix else { continue };
        let word = word(finding);
        let mut is_deliberate = || {
            slips.get(&word).is_some_and(|slips| *slips > MOST_SLIPS)
                && !*has_right_word
                    .entry(fix.replacement.clone())
                    .or_insert_with(|| text.contains(&fix.replacement))
        };
        if names.contains(&word) || is_deliberate() {
            finding.lose_fix(NAME);
        }
    }
}
