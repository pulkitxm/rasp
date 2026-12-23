use std::cell::LazyCell;
use std::collections::HashSet;
use std::ops::Range;

use markdown::mdast::Node;

use crate::comments::Comment;
use crate::diagnostic::Finding;
use crate::keep;
use crate::lang::Lang;
use crate::rules::{FileCtx, Place, Places};

const NAME: &str = "not fixed: it may be a name";
const CODE: &str = "not fixed: part of code";
const OUTSIDE: &str = "not fixed: not in a plain paragraph";
const FOREIGN: &str = "not fixed: it may not be English";
const ENGLISH: &[&str] = &[
    "and", "have", "our", "some", "were", "because", "been", "between", "both", "cannot", "could",
    "does", "doesn't", "each", "every", "from", "how", "into", "its", "not", "only", "should",
    "than", "that", "the", "their", "them", "then", "there", "these", "they", "this", "those",
    "through", "used", "using", "what", "when", "where", "whether", "which", "while", "with",
    "within", "without", "would", "you", "your",
];
const OTHERS: &[&str] = &[
    "ab", "af", "als", "att", "au", "auf", "aus", "aux", "av", "avec", "bei", "che", "con", "cu",
    "cun", "dan", "dans", "dari", "das", "de", "dei", "del", "della", "dem", "den", "der", "des",
    "det", "di", "du", "een", "ein", "eine", "el", "em", "er", "es", "est", "et", "het", "ich",
    "ik", "il", "ist", "je", "jest", "la", "las", "le", "les", "lo", "los", "met", "mit", "na",
    "ne", "nicht", "nie", "nous", "och", "oder", "og", "ou", "para", "pas", "por", "pour", "que",
    "qui", "sie", "som", "su", "sul", "sur", "till", "um", "uma", "un", "una", "und", "une",
    "untuk", "van", "vom", "von", "voor", "vous", "wat", "wir", "yang", "za", "ze", "zu", "zum",
    "zur",
];
const CODE_WORDS: &[&str] = &[
    "class", "const", "def", "echo", "export", "from", "func", "import", "include", "insert",
    "let", "return", "select", "var", "exported", "global", "globals", "create",
];
const SWITCHES: &[&str] = &[
    "ignore", "disable", "nolint", "noqa", "eslint", "pylint", "spell", "typos:",
];
const EXAMPLES: &[&str] = &[
    "@example", "@code", "\\code", "<pre", "<code", ">>>", "Output:",
];
const FEWEST_WORDS: usize = 3;
const SHORTEST_WORD: usize = 4;
const CODE_INDENT: usize = 4;
const LONGEST_LINE: usize = 1000;
const LARGEST_DOCUMENT: usize = 256 << 10;
const MOST_MARKS: usize = 8000;
const MOST_MARKS_IN_A_LINE: usize = 200;
const TEMPLATES: &[&str] = &[
    "$$", "\\[", "\\begin{", "{%", "{{", "\n<code", ":::", "\n;;;",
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
    places: Places,
    fenced: Vec<bool>,
    page: Page,
    unknown: bool,
    is_jsx: bool,
    comments_are_code: bool,
}

#[derive(Default)]
struct Page {
    paragraphs: Vec<Range<usize>>,
    code: Vec<Range<usize>>,
}

struct Line<'a> {
    before: &'a str,
    word: &'a str,
    after: &'a str,
}

impl<'a> Prose<'a> {
    fn new(rel: &'a str, text: &'a str) -> Self {
        let lang = Lang::detect(rel);
        let places = Places::new(&FileCtx {
            path: rel,
            text,
            lang,
        });
        Self {
            text,
            lang,
            fenced: fenced(text, &places.lexed().comments),
            page: if lang == Lang::Markdown {
                Page::read(text)
            } else {
                Page::default()
            },
            unknown: lang == Lang::Text || rel.to_ascii_lowercase().ends_with(".mdx"),
            is_jsx: ["jsx", "tsx"].iter().any(|jsx| {
                let extension = std::path::Path::new(rel).extension();
                extension.is_some_and(|ext| ext.eq_ignore_ascii_case(jsx))
            }),
            comments_are_code: match lang {
                Lang::Go => text.contains("\"C\"") || text.contains("func Example"),
                Lang::Python => text.contains("# /// "),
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
        let is_code =
            own_line.holds_code_marks() || is_comment && self.is_directive(own.start, &line);
        if is_code {
            Some(CODE)
        } else if line.holds_a_name(is_in(ENGLISH, fix))
            || is_comment && line.words() < FEWEST_WORDS
        {
            Some(NAME)
        } else {
            (!line.is_english()).then_some(FOREIGN)
        }
    }

    fn comment(&self, at: usize) -> Option<Range<usize>> {
        let comments = &self.places.lexed().comments;
        let after = comments.partition_point(|comment| comment.start <= at);
        let index = after.checked_sub(1)?;
        let comment = comments.get(index)?;
        let before = self.text.get(comment.start..at)?;
        let is_code = self.comments_are_code
            || *self.fenced.get(index)?
            || before.len() > LARGEST_DOCUMENT
            || EXAMPLES.iter().any(|example| before.contains(example))
            || !self.margin(comment.start)?.trim_start().is_empty()
            || self.continues_a_line(comment.start);
        (!is_code).then_some(comment.start..comment.end)
    }

    fn continues_a_line(&self, at: usize) -> bool {
        let above = self
            .text
            .get(..at)
            .unwrap_or("")
            .trim_end_matches([' ', '\t']);
        let above = above.strip_suffix('\n').unwrap_or("").trim_end();
        above.ends_with('\\') || self.is_jsx && above.ends_with('>') && !above.ends_with("=>")
    }

    fn margin(&self, at: usize) -> Option<&str> {
        let begin = memchr::memrchr(b'\n', self.text.as_bytes().get(..at)?);
        self.text.get(begin.map_or(0, |begin| begin + 1)..at)
    }

    fn is_directive(&self, comment: usize, line: &Line<'_>) -> bool {
        let unmarked = line.before.trim_start().trim_start_matches(MARKERS);
        let is_marked = unmarked.len() < line.before.trim_start().len();
        let body = unmarked.trim_start();
        let indent = |text: &str| -> usize {
            let blanks = text.chars().take_while(|c| c.is_whitespace());
            blanks
                .map(|c| if c == '\t' { CODE_INDENT } else { 1 })
                .sum()
        };
        let is_indented = if is_marked {
            !(1..CODE_INDENT).contains(&indent(unmarked))
        } else {
            indent(line.before) >= self.margin(comment).map_or(0, indent) + 3 + CODE_INDENT
        };
        let starts_with_a_word = body
            .chars()
            .next()
            .is_none_or(|c| c.is_alphabetic() || c == '(');
        let first = body.split_whitespace().next().unwrap_or(line.word);
        let is_label = |word: &str| {
            let label = word.trim_end_matches(':');
            let label = label.split('(').next().unwrap_or(label);
            is_in(LABELS, label)
        };
        let has_a_key = body
            .split_whitespace()
            .take(2)
            .any(|word| word.contains(':') && !is_label(word));
        let is_switch = || {
            let lower = format!("{} {}", line.before, line.after).to_ascii_lowercase();
            SWITCHES.iter().any(|switch| lower.contains(switch))
        };
        is_indented
            || !starts_with_a_word
            || has_a_key
            || self.lang == Lang::Yaml && unmarked.len() + 2 < line.before.trim_start().len()
            || CODE_WORDS.contains(&first)
            || is_switch()
    }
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
            before: text.get(begin..start)?,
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
        !self.stands_alone()
            || !self.is_plain(next, is_common)
            || is_quoted
            || previous.starts_with('-') && previous.contains(char::is_alphanumeric)
            || next.starts_with(|c: char| c.is_ascii_digit() || c == '-')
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

    fn is_plain(&self, next: &str, is_common: bool) -> bool {
        let mut letters = self.word.chars();
        let is_title = letters.next().is_some_and(char::is_uppercase);
        let said = self.before.trim_end().trim_end_matches(MARKERS).trim_end();
        letters.all(char::is_lowercase)
            && (is_common || !is_title && self.word.len() >= SHORTEST_WORD)
            && (!is_title
                || (said.is_empty() || said.ends_with(['.', '!', '?']))
                    && !next.starts_with(char::is_uppercase))
    }

    fn is_english(&self) -> bool {
        let sides = [self.before, self.after];
        if sides
            .iter()
            .any(|side| side.contains(|c: char| c.is_alphabetic() && !c.is_ascii()))
        {
            return false;
        }
        let mut words = sides
            .into_iter()
            .flat_map(|side| side.split(|c: char| !c.is_ascii_alphabetic() && c != '\''))
            .filter(|word| !word.is_empty());
        let is_foreign = words.clone().any(|word| is_in(OTHERS, word));
        let starts_english = words
            .clone()
            .next()
            .is_some_and(|word| is_in(ENGLISH, word));
        !is_foreign && (starts_english || words.any(|word| ENGLISH.contains(&word)))
    }
}

fn is_in(words: &[&str], word: &str) -> bool {
    words.iter().any(|known| known.eq_ignore_ascii_case(word))
}

fn fenced(text: &str, comments: &[Comment]) -> Vec<bool> {
    let mut found = vec![false; comments.len()];
    let mut first = 0;
    let mut last_end = 0;
    let mut holds_a_fence = false;
    for (index, comment) in comments.iter().enumerate() {
        let between = text.get(last_end..comment.start).unwrap_or("");
        let follows = between.matches('\n').count() <= 2
            && (between.trim().is_empty() || between.trim_start().starts_with("#["));
        if !follows {
            mark(&mut found, first..index, holds_a_fence);
            first = index;
            holds_a_fence = false;
        }
        let body = text.get(comment.start..comment.end).unwrap_or("");
        holds_a_fence = holds_a_fence
            || body.contains("```")
            || body.contains("~~~")
            || body.trim_end().ends_with("::")
            || body.contains("::\n");
        last_end = comment.end;
    }
    mark(&mut found, first..comments.len(), holds_a_fence);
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
        && marks(text) <= MOST_MARKS
        && text.lines().all(|line| {
            let lists = line.matches("- ").count() + line.matches(". ").count();
            marks(line) + lists <= MOST_MARKS_IN_A_LINE
        })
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
        }
        page.code.sort_unstable_by_key(|span| span.start);
        page.paragraphs.sort_unstable_by_key(|span| span.start);
        if page.is_a_template(text) {
            page.paragraphs.clear();
        }
        page
    }

    fn is_a_template(&self, text: &str) -> bool {
        let ends = self.code.iter().map(|span| span.end);
        let starts = self.code.iter().map(|span| span.start);
        std::iter::once(0)
            .chain(ends)
            .zip(starts.chain([text.len()]))
            .filter_map(|(from, to)| text.get(from..to))
            .any(|part| TEMPLATES.iter().any(|template| part.contains(template)))
            || text.starts_with(";;;")
            || text.starts_with("---") && text.contains("\n...\n")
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
    let prose = LazyCell::new(|| Prose::new(rel, text));
    let mut names = HashSet::new();
    let word = |finding: &Finding| {
        let word = text.get(finding.start..finding.end).unwrap_or("");
        word.to_lowercase()
    };
    for finding in found.iter_mut() {
        let Some(fix) = &finding.fix else { continue };
        if let Some(reason) = prose.reason(fix.start, fix.end, &fix.replacement) {
            if reason == CODE {
                _ = names.insert(word(finding));
            }
            finding.lose_fix(reason);
        }
    }
    for finding in found.iter_mut().filter(|finding| finding.fix.is_some()) {
        if names.contains(&word(finding)) {
            finding.lose_fix(NAME);
        }
    }
}
