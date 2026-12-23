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
const FOREIGN: &str = "not fixed: it may not be English";
const ENGLISH: &[&str] = &[
    "and", "because", "been", "between", "both", "cannot", "could", "does", "doesn't", "each",
    "every", "from", "how", "into", "its", "not", "only", "should", "than", "that", "the", "their",
    "them", "then", "there", "these", "they", "this", "those", "through", "used", "using", "what",
    "when", "where", "whether", "which", "while", "with", "within", "without", "would", "you",
    "your",
];
const MAYBE_ENGLISH: &[&str] = &[
    "an", "are", "as", "at", "be", "but", "by", "can", "for", "had", "has", "have", "if", "in",
    "is", "it", "no", "of", "on", "or", "our", "some", "to", "use", "was", "we", "were", "will",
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
    "let", "select", "var",
];
const SWITCHES: &[&str] = &[
    "ignore", "disable", "nolint", "noqa", "eslint", "pylint", "spell", "typos:",
];
const EXAMPLES: &[&str] = &["@example", "@code", "<pre", "<code", ">>>", "Output:"];
const FEWEST_WORDS: usize = 3;
const SHORTEST_WORD: usize = 4;
const CODE_INDENT: usize = 4;
const LONGEST_LINE: usize = 1000;
const LARGEST_DOCUMENT: usize = 1 << 20;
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
    paragraphs: Vec<Range<usize>>,
    unknown: bool,
    comments_are_code: bool,
}

struct Line<'a> {
    before: &'a str,
    word: &'a str,
    after: &'a str,
    next: &'a str,
}

impl<'a> Prose<'a> {
    fn new(rel: &'a str, text: &'a str) -> Self {
        let lang = Lang::detect(rel);
        let places = Places::new(&FileCtx {
            path: rel,
            text,
            lang,
        });
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let is_text = std::path::Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
        Self {
            text,
            lang,
            fenced: fenced(text, &places.lexed().comments),
            paragraphs: if lang == Lang::Markdown {
                paragraphs(text)
            } else {
                Vec::new()
            },
            unknown: name.eq_ignore_ascii_case("CMakeLists.txt")
                || name.to_ascii_lowercase().ends_with(".mdx")
                || lang == Lang::Text && !is_text,
            comments_are_code: lang == Lang::Go
                && (text.contains("import \"C\"") || text.contains("\nfunc Example")),
            places,
        }
    }

    fn reason(&self, start: usize, end: usize, fix: &str) -> Option<&'static str> {
        if self.unknown {
            return Some(keep::UNKNOWN);
        }
        let whole = 0..self.text.len();
        let (within, around) = match self.places.at(start) {
            Place::Value => return Some(keep::VALUE),
            Place::Code => return Some(CODE),
            Place::Prose if self.lang == Lang::Markdown => {
                let after = self.paragraphs.partition_point(|span| span.start <= start);
                let paragraph = after
                    .checked_sub(1)
                    .and_then(|index| self.paragraphs.get(index))
                    .filter(|span| end <= span.end);
                let Some(paragraph) = paragraph else {
                    return Some(CODE);
                };
                (paragraph.clone(), whole)
            }
            Place::Prose => (whole.clone(), whole),
            Place::Comment => match self.comment(start) {
                Some(comment) => (comment.clone(), comment),
                None => return Some(CODE),
            },
        };
        let (Some(line), Some(own)) = (
            Line::around(self.text, &around, start, end),
            Line::around(self.text, &within, start, end),
        ) else {
            return Some(NAME);
        };
        if self.is_code(&line, &own) {
            Some(CODE)
        } else if line.holds_a_name()
            || self.lang != Lang::Markdown && line.words() < FEWEST_WORDS
            || line.word.len() < SHORTEST_WORD && !is_in(ENGLISH, fix)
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
            || before.starts_with("/*+")
            || before.len() > LARGEST_DOCUMENT
            || EXAMPLES.iter().any(|example| before.contains(example));
        (!is_code).then_some(comment.start..comment.end)
    }

    fn is_code(&self, line: &Line<'_>, own: &Line<'_>) -> bool {
        let is_text = self.lang == Lang::Text;
        let is_prose = is_text || self.lang == Lang::Markdown;
        let body = if is_prose {
            own.before
        } else {
            own.before.trim_start().trim_start_matches(MARKERS)
        };
        let after = own.after.trim_end().trim_end_matches(['*', '/', '-', '>']);
        let first = body.split_whitespace().next().unwrap_or(own.word);
        let indent = body.len() - body.trim_start_matches(' ').len();
        let is_underlined = || {
            let next = line.next.trim_end();
            let mark = next.chars().next().unwrap_or(' ');
            next.len() > 1 && mark.is_ascii_punctuation() && next.chars().all(|c| c == mark)
        };
        let is_switch = || {
            let lower = format!("{} {}", line.before, line.after).to_ascii_lowercase();
            SWITCHES.iter().any(|switch| lower.contains(switch))
        };
        body.contains(CODE_MARKS)
            || after.contains(CODE_MARKS)
            || self.lang != Lang::Markdown && indent >= CODE_INDENT
            || is_text && (line.before.starts_with(['#', '=']) || line.before.starts_with(".. "))
            || is_text && is_underlined()
            || self.lang == Lang::Yaml && body.trim_start().starts_with("- ")
            || !is_prose && (CODE_WORDS.contains(&first) || is_switch())
            || !is_prose && first == "type:"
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
        let next = bytes.get(stop..within.end)?.strip_prefix(b"\n");
        let next = next.and_then(|rest| {
            let near = rest.get(..rest.len().min(LONGEST_LINE))?;
            let length = memchr::memchr(b'\n', near).unwrap_or(near.len());
            text.get(stop + 1..stop + 1 + length)
        });
        Some(Self {
            before: text.get(begin..start)?,
            word: text.get(start..end)?,
            after: text.get(end..stop)?.trim_end_matches('\r'),
            next: next.unwrap_or(""),
        })
    }

    fn words(&self) -> usize {
        self.before.split_whitespace().count() + self.after.split_whitespace().count()
    }

    fn holds_a_name(&self) -> bool {
        let is_quoted = self.before.matches('"').count() % 2 == 1
            || self.before.matches('`').count() % 2 == 1
            || OPENERS.iter().any(|opener| self.before.contains(opener));
        let previous = self.before.split_whitespace().next_back().unwrap_or("");
        let next = self.after.trim_start_matches(CLOSERS).trim_start();
        !self.stands_alone()
            || !self.is_plain(next)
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

    fn is_plain(&self, next: &str) -> bool {
        let mut letters = self.word.chars();
        let is_title = letters.next().is_some_and(char::is_uppercase);
        let said = self.before.trim_end().trim_end_matches(MARKERS).trim_end();
        letters.all(char::is_lowercase)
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
        let mut proof = 0;
        for word in sides
            .into_iter()
            .flat_map(|side| side.split(|c: char| !c.is_ascii_alphabetic() && c != '\''))
        {
            if is_in(OTHERS, word) {
                return false;
            }
            proof += 2 * usize::from(is_in(ENGLISH, word));
            proof += usize::from(is_in(MAYBE_ENGLISH, word));
        }
        proof > 1
    }
}

fn is_in(words: &[&str], word: &str) -> bool {
    words.iter().any(|known| known.eq_ignore_ascii_case(word))
}

fn fenced(text: &str, comments: &[Comment]) -> Vec<bool> {
    let mut open = false;
    let mut last_end = 0;
    comments
        .iter()
        .map(|comment| {
            let between = text.get(last_end..comment.start).unwrap_or("");
            let follows = between.trim().is_empty() && between.matches('\n').count() <= 1;
            let fences = text
                .get(comment.start..comment.end)
                .map_or(0, |body| body.matches("```").count());
            last_end = comment.end;
            open = open && follows;
            let is_code = open || fences > 0;
            open ^= fences % 2 == 1;
            is_code
        })
        .collect()
}

fn paragraphs(text: &str) -> Vec<Range<usize>> {
    let mut options = markdown::ParseOptions::gfm();
    options.constructs.frontmatter = true;
    let mut found = Vec::new();
    if text.len() <= LARGEST_DOCUMENT
        && let Ok(root) = markdown::to_mdast(text, &options)
    {
        collect(&root, &mut found);
    }
    found.sort_unstable_by_key(|span| span.start);
    found
}

fn collect(node: &Node, found: &mut Vec<Range<usize>>) {
    let Some(children) = node.children() else {
        return;
    };
    let is_paragraph = matches!(node, Node::Paragraph(_));
    if is_paragraph && children.iter().any(|child| matches!(child, Node::Html(_))) {
        return;
    }
    for child in children {
        match child {
            Node::Text(text) if is_paragraph => {
                if let Some(position) = &text.position {
                    found.push(position.start.offset..position.end.offset);
                }
            }
            Node::Blockquote(_)
            | Node::List(_)
            | Node::ListItem(_)
            | Node::Paragraph(_)
            | Node::FootnoteDefinition(_) => collect(child, found),
            _ => {}
        }
    }
}

pub(super) fn keep_names(rel: &str, text: &str, found: &mut [Finding]) {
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
