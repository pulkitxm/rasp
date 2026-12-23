use std::cell::LazyCell;
use std::collections::HashSet;

use crate::diagnostic::Finding;
use crate::keep;
use crate::lang::Lang;
use crate::rules::{self, FileCtx, Place, Places};

const NAME: &str = "not fixed: it may be a name";
const CODE: &str = "not fixed: part of code";
const FOREIGN: &str = "not fixed: it may not be English";
const FEWEST_WORDS: usize = 3;
const SHORTEST_WORD: usize = 4;
const CODE_INDENT: usize = 4;
const LONGEST_LINE: usize = 1000;
const SWITCHES: &[&str] = &[
    "ignore", "disable", "nolint", "noqa", "eslint", "pylint", "spell", "typos:",
];
const ENGLISH: &[&str] = &[
    "an", "and", "are", "be", "because", "been", "but", "by", "can", "could", "does", "each",
    "every", "from", "had", "has", "have", "how", "if", "into", "is", "it", "its", "not", "only",
    "or", "our", "should", "some", "than", "that", "the", "their", "then", "there", "these",
    "they", "this", "those", "to", "use", "used", "using", "was", "we", "were", "what", "when",
    "where", "which", "while", "will", "with", "without", "would", "you", "your",
];
const OTHERS: &[&str] = &[
    "ab", "af", "al", "att", "au", "auf", "aus", "av", "aux", "avec", "bei", "che", "com", "con",
    "cu", "cun", "dan", "dari", "das", "de", "dei", "del", "della", "dem", "den", "der", "des",
    "det", "di", "dos", "du", "e", "ein", "eine", "el", "em", "en", "er", "es", "est", "et", "een",
    "het", "il", "ist", "je", "jest", "la", "las", "le", "les", "lo", "los", "met", "mit", "na",
    "ne", "nicht", "nie", "och", "og", "os", "ou", "para", "pas", "per", "por", "pour", "que",
    "qui", "som", "su", "sul", "sur", "till", "um", "uma", "un", "una", "und", "une", "untuk",
    "van", "vom", "von", "voor", "y", "yang", "za", "ze", "zu", "zum", "zur",
];
const MARKERS: [char; 8] = ['/', '*', '#', '!', ';', '-', '%', '"'];
const CLOSERS: [char; 8] = ['.', ',', ';', ':', '!', '?', ')', '\u{201d}'];

struct Prose<'a> {
    text: &'a str,
    lang: Lang,
    places: Places,
    fenced: Vec<bool>,
    kept: Vec<std::ops::Range<usize>>,
    comments_are_code: bool,
}

impl<'a> Prose<'a> {
    fn new(rel: &'a str, text: &'a str) -> Self {
        let lang = Lang::detect(rel);
        let places = Places::new(&FileCtx {
            path: rel,
            text,
            lang,
        });
        let mut kept = rules::kept_in_prose(text);
        if let Some(end) = front_matter(text) {
            kept.retain(|span| span.start >= end);
            kept.insert(0, 0..end);
        }
        let mut fenced = Vec::new();
        let mut open = false;
        let mut last_end = 0;
        for comment in &places.lexed().comments {
            let between = text.get(last_end..comment.start).unwrap_or("");
            let follows = between.trim().is_empty() && between.matches('\n').count() <= 1;
            let body = text.get(comment.start..comment.end).unwrap_or("");
            open = open && follows;
            fenced.push(open || body.contains("```"));
            open ^= body.matches("```").count() % 2 == 1;
            last_end = comment.end;
        }
        let comments_are_code = lang == Lang::Go
            && (text.contains("import \"C\"") || text.contains("\nfunc Example"))
            || rel.ends_with("CMakeLists.txt");
        Self {
            text,
            lang,
            places,
            fenced,
            kept,
            comments_are_code,
        }
    }

    fn is_kept(&self, at: usize) -> bool {
        let after = self.kept.partition_point(|span| span.start <= at);
        after
            .checked_sub(1)
            .and_then(|index| self.kept.get(index))
            .is_some_and(|span| at < span.end)
    }

    fn reason(&self, start: usize, end: usize, fix: &str) -> Option<&'static str> {
        let place = self.places.at(start);
        let from = match place {
            Place::Code => return Some(CODE),
            Place::Value => return Some(keep::VALUE),
            Place::Prose if self.is_kept(start) => return Some(CODE),
            Place::Prose => 0,
            Place::Comment => {
                let comments = &self.places.lexed().comments;
                let after = comments.partition_point(|comment| comment.start <= start);
                let index = after.checked_sub(1)?;
                if self.comments_are_code || self.fenced.get(index).is_some_and(|fenced| *fenced) {
                    return Some(CODE);
                }
                comments.get(index).map_or(0, |comment| comment.start)
            }
        };
        let Some((before, after)) = self.line_around(from, start, end) else {
            return Some(NAME);
        };
        let word = self.text.get(start..end).unwrap_or("");
        let few = self.lang != Lang::Markdown
            && before.split_whitespace().count() + after.split_whitespace().count() < FEWEST_WORDS;
        (self.is_code_line(matches!(place, Place::Comment), before, after)
            || !stands_alone(before, after)
            || !is_plain(before, word)
            || is_marked(before, after)
            || few
            || word.len() < SHORTEST_WORD && !is_in(ENGLISH, fix))
        .then_some(NAME)
        .or_else(|| (!is_english(before, after)).then_some(FOREIGN))
    }

    fn line_around(&self, from: usize, start: usize, end: usize) -> Option<(&str, &str)> {
        let bytes = self.text.as_bytes();
        let left = start.saturating_sub(LONGEST_LINE).max(from);
        let begin = memchr::memrchr(b'\n', bytes.get(left..start)?)
            .map(|at| left + at + 1)
            .or_else(|| (left == from).then_some(from))?;
        let right = (end + LONGEST_LINE).min(bytes.len());
        let stop = memchr::memchr(b'\n', bytes.get(end..right)?)
            .map(|at| end + at)
            .or_else(|| (right == bytes.len()).then_some(right))?;
        let before = self.text.get(begin..start)?;
        Some((before, self.text.get(end..stop)?.trim_end_matches('\r')))
    }

    fn is_code_line(&self, is_comment: bool, before: &str, after: &str) -> bool {
        let body = if is_comment {
            let line = before.trim_start();
            line.trim_start_matches(MARKERS)
        } else {
            before
        };
        let indent = body.len() - body.trim_start_matches(' ').len();
        let body = body.trim_start();
        let lower = format!("{before} {after}").to_ascii_lowercase();
        indent >= CODE_INDENT
            || before.contains('\t') && !is_comment
            || body.starts_with(">>>")
            || body.starts_with("$ ")
            || body.starts_with("type:")
            || before.trim_start().starts_with("/*+")
            || is_comment && SWITCHES.iter().any(|switch| lower.contains(switch))
            || !is_comment && (before.starts_with(['#', '=']) || before.starts_with(".. "))
            || self.lang == Lang::Markdown && lower.contains('|')
            || self.lang == Lang::Text && lower.contains(['=', '{', '<', '|', ';'])
    }
}

fn front_matter(text: &str) -> Option<usize> {
    let mark = ["---", "+++"].into_iter().find(|mark| {
        let rest = text.trim_start_matches('\u{feff}').strip_prefix(mark);
        rest.is_some_and(|rest| rest.starts_with(['\n', '\r']))
    })?;
    let close = format!("\n{mark}");
    text.match_indices(&close)
        .next()
        .map(|(at, _)| at + close.len())
}

fn stands_alone(before: &str, after: &str) -> bool {
    let starts = before.is_empty() || before.ends_with([' ', '\t', '(', '\u{201c}']);
    let rest = after.trim_start_matches(CLOSERS);
    starts && !after.starts_with("()") && (rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn is_plain(before: &str, word: &str) -> bool {
    let mut letters = word.chars();
    let first_is_upper = letters.next().is_some_and(char::is_uppercase);
    if letters.any(|c| !c.is_lowercase()) {
        return false;
    }
    let said = before.trim_end().trim_end_matches(MARKERS).trim_end();
    !first_is_upper || said.is_empty() || said.ends_with(['.', '!', '?', ':'])
}

fn is_in(words: &[&str], word: &str) -> bool {
    words.iter().any(|known| known.eq_ignore_ascii_case(word))
}

fn is_english(before: &str, after: &str) -> bool {
    let is_foreign_letter = |c: char| c.is_alphabetic() && !c.is_ascii();
    if before.contains(is_foreign_letter) || after.contains(is_foreign_letter) {
        return false;
    }
    let mut english = false;
    for word in [before, after]
        .into_iter()
        .flat_map(|side| side.split(|c: char| !c.is_ascii_alphabetic()))
    {
        if is_in(OTHERS, word) {
            return false;
        }
        english = english || is_in(ENGLISH, word);
    }
    english
}

fn is_marked(before: &str, after: &str) -> bool {
    let odd = |mark: char| before.matches(mark).count() % 2 == 1;
    let open =
        |opens: char, closes: char| before.matches(opens).count() > before.matches(closes).count();
    let last = before.split_whitespace().next_back().unwrap_or("");
    let mut words = before.split_whitespace().rev().skip(1);
    let behind_a_tag = last.starts_with(['@', '\\'])
        || last.ends_with('}')
        || words
            .next()
            .is_some_and(|word| word.starts_with('@') && last.starts_with('{'));
    odd('`')
        || odd('"')
        || open('{', '}')
        || open('[', ']')
        || open('<', '>') && after.contains('>')
        || behind_a_tag
}

pub(super) fn keep_names(rel: &str, text: &str, found: &mut [Finding]) {
    let prose = LazyCell::new(|| Prose::new(rel, text));
    let mut names = HashSet::new();
    let word = |finding: &Finding| {
        let word = text.get(finding.start..finding.end).unwrap_or("");
        word.to_lowercase()
    };
    let keep = |finding: &mut Finding, reason: &str| {
        *finding = std::mem::replace(finding, Finding::new(0, 0, "")).without_fix(reason);
    };
    for finding in found.iter_mut() {
        let Some(fix) = &finding.fix else { continue };
        if let Some(reason) = prose.reason(fix.start, fix.end, &fix.replacement) {
            if reason == CODE || reason == keep::VALUE {
                _ = names.insert(word(finding));
            }
            keep(finding, reason);
        }
    }
    for finding in found.iter_mut().filter(|finding| finding.fix.is_some()) {
        if names.contains(&word(finding)) {
            keep(finding, NAME);
        }
    }
}
