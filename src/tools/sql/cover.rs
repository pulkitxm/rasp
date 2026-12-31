use std::collections::BTreeMap;
use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::templaters::{
    RawFileSlice, TemplateSliceKind, TemplatedFile, TemplatedFileSlice,
};

use super::lexer::{Kind, Lexer, Syntax, Token};

mod commands;
mod holes;

pub(super) use self::commands::lost_command;
pub(super) use self::holes::{has_a_tag_that_splits, is_name_of_a_hole, moved_hole};

const MOST_WORDS: usize = 4;
const READ_TOKENS_ONLY: &[&str] = &["CV01", "CV02", "CV04", "CV05", "CV09", "CV10", "CV11"];

const RULES_WITHOUT_NAMES: &str =
    "the LT and CP rules and CV01, CV02, CV04, CV05, CV09, CV10 and CV11";
const READ_ONE_COLUMN: &[&str] = &["AL02", "AL09", "CV03", "ST08"];
const ENDS_OF_A_LIST: &[&str] = &[
    "where", "having", "order", "join", "on", "update", "delete", "fetch", "revoke", "merge",
    "create", "restore",
];

fn with_name(message: &str, shown: &str, source: &str) -> String {
    let is_letter = |letter: char| letter.is_alphanumeric() || letter == '_';
    let mut result = String::with_capacity(message.len());
    let mut rest = message;
    while let Some((before, after)) = rest.split_once(shown) {
        let is_part = shown.starts_with(is_letter) && before.ends_with(is_letter)
            || shown.ends_with(is_letter) && after.starts_with(is_letter);
        result.push_str(before);
        result.push_str(if is_part { shown } else { source });
        rest = after;
    }
    result + rest
}

fn reads_tokens_only(code: &str) -> bool {
    code.starts_with("LT") || code.starts_with("CP") || READ_TOKENS_ONLY.contains(&code)
}

pub(super) fn changes_a_cover(fix: &LintFix) -> bool {
    let Some(marker) = fix.anchor().get_position_marker() else {
        return false;
    };
    let file = &marker.templated_file;
    let place = &marker.templated_slice;
    let slices = &file.sliced_file;
    let ending_after = |at: usize| {
        let first = slices.partition_point(|slice| slice.templated_slice.end <= at);
        slices.get(first..).unwrap_or_default().iter()
    };
    let shown = file.templated();
    let is_command = |slice: &TemplatedFileSlice| {
        let text = shown.get(slice.templated_slice.clone());
        text.is_some_and(|text| text.starts_with("--") || text.starts_with(';'))
    };
    let is_cover = |slice: &TemplatedFileSlice| slice.slice_type != TemplateSliceKind::Literal;
    let at = match fix {
        LintFix::Delete { .. } | LintFix::Replace { .. } => {
            return ending_after(place.start.saturating_sub(1))
                .take_while(|slice| slice.templated_slice.start <= place.end)
                .filter(|slice| is_cover(slice))
                .any(|slice| {
                    let cover = &slice.templated_slice;
                    is_command(slice) || place.start < cover.end && cover.start < place.end
                });
        }
        LintFix::CreateBefore { .. } => place.start,
        LintFix::CreateAfter { .. } => place.end,
    };
    let Some(after) = ending_after(at).next() else {
        return false;
    };
    if is_cover(after) && after.templated_slice.start < at {
        return true;
    }
    let is_glue = |letter: Option<char>| {
        letter.is_some_and(|letter| !letter.is_whitespace() && !holes::is_operator(letter))
    };
    let before = ending_after(at.saturating_sub(1)).next().filter(|_| at > 0);
    if [Some(after), before]
        .into_iter()
        .flatten()
        .any(|slice| is_cover(slice) && is_command(slice))
    {
        return true;
    }
    after.templated_slice.start == at
        && (is_cover(after) && is_glue(shown.get(..at).and_then(|head| head.chars().next_back()))
            || before.is_some_and(is_cover)
                && is_glue(shown.get(at..).and_then(|rest| rest.chars().next())))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Cover {
    source: Range<usize>,
    shown: String,
}

impl Cover {
    fn new(source: Range<usize>, shown: impl Into<String>) -> Self {
        Self {
            source,
            shown: shown.into(),
        }
    }

    fn hiding(source: Range<usize>, text: &str) -> Self {
        let text = text.get(source.clone()).unwrap_or_default();
        let width = if text.contains('\n') {
            0
        } else {
            text.chars().count().saturating_sub(4)
        };
        Self::new(source, format!("/*{:width$}*/", ""))
    }

    fn hides(&self) -> bool {
        self.shown.starts_with("/*") || self.is_command()
    }

    fn is_command(&self) -> bool {
        self.shown.starts_with("--") || self.ends_a_statement()
    }

    fn ends_a_statement(&self) -> bool {
        self.shown.starts_with(';')
    }

    fn text_after<'a>(&self, text: &'a str) -> &'a str {
        text.get(self.source.end..).unwrap_or_default().trim_start()
    }

    fn is_before_an_end(&self, text: &str) -> bool {
        self.ends_a_statement() || self.text_after(text).starts_with(';')
    }

    fn is_next_to_a_comma(&self, text: &str) -> bool {
        let before = text.get(..self.source.start).unwrap_or_default();
        self.text_after(text).starts_with(',') || before.trim_end().ends_with(',')
    }
}

#[derive(Debug, Default)]
pub(super) struct Covers {
    spans: BTreeMap<usize, Cover>,
    unread: Vec<Range<usize>>,
    unjudged: Vec<Range<usize>>,
    holes: Vec<Range<usize>>,
    ends: Vec<usize>,
    edges: Vec<usize>,
    hidden_clauses: Vec<Range<usize>>,
}

impl Covers {
    fn add(&mut self, cover: Cover) {
        if !self.touches(&cover.source) {
            drop(self.spans.insert(cover.source.start, cover));
        }
    }

    fn touches(&self, span: &Range<usize>) -> bool {
        self.last_before(span.end)
            .is_some_and(|other| span.start < other.source.end)
    }

    fn is_hole(&self, cover: &Cover) -> bool {
        let found = self
            .holes
            .binary_search_by_key(&cover.source.start, |hole| hole.start);
        found.is_ok()
    }

    fn last_before(&self, end: usize) -> Option<&Cover> {
        self.spans.range(..end).next_back().map(|(_, cover)| cover)
    }

    fn trusts(&self, code: &str) -> bool {
        code != "JJ01" && (self.holes.is_empty() || reads_tokens_only(code))
    }

    fn is_read_whole(&self, at: usize) -> bool {
        let next = self.ends.partition_point(|end| *end < at);
        let start = next.checked_sub(1).and_then(|last| self.ends.get(last));
        let first = self
            .unread
            .partition_point(|span| start.is_some_and(|start| span.start < *start));
        let end = self.ends.get(next).copied().unwrap_or(usize::MAX);
        self.unread.get(first).is_none_or(|span| span.start >= end)
    }

    fn reads_the_columns_of(&self, place: &Range<usize>, text: &str) -> bool {
        let next = self.edges.partition_point(|edge| *edge <= place.start);
        let start = next.checked_sub(1).and_then(|last| self.edges.get(last));
        let last = self.edges.partition_point(|edge| *edge < place.end);
        let end = self.edges.get(last.max(next)).copied();
        let mut hidden = self.hidden_clauses.iter();
        self.last_before(end.unwrap_or(usize::MAX))
            .is_none_or(|cover| cover.source.end <= start.copied().unwrap_or_default())
            && (text.get(place.clone()) == Some(",")
                || !hidden.any(|span| span.contains(&place.start)))
    }

    pub(super) fn trusts_fixes_of(&self, code: &str, text: &str) -> bool {
        let hidden = || self.spans.values().filter(|cover| cover.hides());
        self.trusts(code)
            && (self.unread.is_empty() || reads_tokens_only(code))
            && match code {
                "CV06" => !hidden().any(|cover| cover.is_before_an_end(text)),
                "LT04" => !hidden().any(|cover| cover.is_next_to_a_comma(text)),
                _ => true,
            }
    }

    pub(super) fn judges(&self, code: &str, place: &Range<usize>, text: &str) -> bool {
        if code == "LT12" {
            return true;
        }
        let is_trusted = self.trusts(code)
            || READ_ONE_COLUMN.contains(&code) && self.reads_the_columns_of(place, text);
        if !(is_trusted && (reads_tokens_only(code) || self.is_read_whole(place.start))) {
            return false;
        }
        let around = self
            .last_before(place.start.saturating_add(1))
            .filter(|cover| place.start < cover.source.end);
        if let Some(cover) = around {
            let is_hole = self.is_hole(cover);
            if code == "LT05" {
                return !cover.is_command();
            }
            return !cover.hides()
                && (code.starts_with("LT")
                    || !is_hole && (code.starts_with("CP") || code == "RF05"));
        }
        let next = self.spans.range(place.end..).next().map(|(_, cover)| cover);
        match code {
            "LT01" | "LT02" => {
                !next.is_some_and(|cover| cover.is_command() && cover.source.start == place.end)
            }
            "CV06" => !self.has_an_end(place.start, text),
            "LT04" => {
                let near = [self.last_before(place.start), next];
                !near.into_iter().flatten().any(|cover| {
                    cover.hides() && self.is_hole(cover) && cover.is_next_to_a_comma(text)
                })
            }
            _ => true,
        }
    }

    fn has_an_end(&self, at: usize, text: &str) -> bool {
        let rest = text.get(at..).unwrap_or_default();
        let end = rest.find(';').map_or(text.len(), |found| at + found);
        let mut between = self.spans.range(at..end).map(|(_, cover)| cover);
        between.any(Cover::ends_a_statement)
            || self.last_before(end).is_some_and(|cover| {
                let gap = text.get(cover.source.end..end).unwrap_or_default();
                cover.hides() && end < text.len() && gap.trim().is_empty()
            })
    }

    pub(super) fn in_words_of_the_file(
        &self,
        message: &str,
        place: &Range<usize>,
        text: &str,
    ) -> String {
        let before = self.spans.range(..place.start).rev().take(2);
        let after = self.spans.range(place.start..).take(2);
        let near = before.chain(after).map(|(_, cover)| cover);
        near.filter(|cover| cover.shown.contains(['"', '_', '`', '\'']))
            .fold(message.to_owned(), |message, cover| {
                let source = text.get(cover.source.clone()).unwrap_or_default();
                let escaped = cover.shown.escape_debug().to_string();
                let message = with_name(&message, &escaped, source);
                with_name(&message, &cover.shown, source)
            })
    }

    pub(super) fn unread(&self, text: &str) -> Vec<Unread> {
        let part = |span: &Range<usize>| {
            let word = first_word(text.get(span.clone()).unwrap_or_default());
            let message = format!(
                "sqruff cannot read the part that starts with `{word}`, so it was not checked, \
                 and only {RULES_WITHOUT_NAMES} ran on the rest of its statement"
            );
            (span.start, message)
        };
        let words = |span: &Range<usize>| {
            let words = text.get(span.clone()).unwrap_or_default();
            let words: Vec<_> = words.split_whitespace().take(MOST_WORDS).collect();
            words.join(" ")
        };
        let hole = |span: &Range<usize>| {
            let message = format!(
                "sqruff cannot read `{}`, so only {RULES_WITHOUT_NAMES} ran on this file, and \
                 AL02, AL09, CV03 and ST08 on the columns without such a part",
                words(span)
            );
            (span.start, message)
        };
        let clause = |span: &Range<usize>| {
            let more = match self.unjudged.len() {
                1 => String::new(),
                all => format!(", and {} more like it in this file", all - 1),
            };
            let message = format!(
                "sqruff cannot read `{}`, so not every rule could check these words{more}",
                words(span)
            );
            (span.start, message)
        };
        let mut found: Vec<_> = self
            .unread
            .iter()
            .map(part)
            .chain(self.holes.first().map(hole))
            .chain(
                self.unjudged
                    .iter()
                    .min_by_key(|span| span.start)
                    .map(clause),
            )
            .collect();
        found.sort_unstable();
        found.dedup_by_key(|(at, _)| *at);
        let mut line = 1;
        let mut before = 0;
        found
            .into_iter()
            .map(|(at, message)| {
                let passed = text.get(before..at).unwrap_or_default();
                line += passed.matches('\n').count();
                before = at;
                let head = text.get(..at).unwrap_or_default();
                let start = head.rfind('\n').map_or(0, |found| found + 1);
                let column = head.get(start..).unwrap_or_default().chars().count() + 1;
                Unread {
                    line,
                    column,
                    message,
                }
            })
            .collect()
    }

    pub(super) fn show(&self, source: &str, name: &str) -> Option<TemplatedFile> {
        let mut shown = String::with_capacity(source.len());
        let mut slices = Vec::new();
        let mut raws = Vec::new();
        let mut at = 0;
        let mut push = |span: Range<usize>, text: &str, kind| {
            let raw = source.get(span.clone())?;
            if raw.is_empty() {
                return Some(());
            }
            let start = shown.len();
            shown.push_str(text);
            raws.push(RawFileSlice::new(
                raw.to_owned(),
                kind,
                span.start,
                None,
                None,
            ));
            slices.push(TemplatedFileSlice::new(kind, span, start..shown.len()));
            Some(())
        };
        for cover in self.spans.values() {
            let plain = at..cover.source.start;
            push(
                plain.clone(),
                source.get(plain)?,
                TemplateSliceKind::Literal,
            )?;
            push(
                cover.source.clone(),
                &cover.shown,
                TemplateSliceKind::Templated,
            )?;
            at = cover.source.end;
        }
        push(
            at..source.len(),
            source.get(at..)?,
            TemplateSliceKind::Literal,
        )?;
        TemplatedFile::new(
            source.to_owned(),
            name.to_owned(),
            Some(shown),
            Some(slices),
            Some(raws),
        )
        .ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Unread {
    pub(super) line: usize,
    pub(super) column: usize,
    pub(super) message: String,
}

fn ends_a_statement(token: &Token<'_>) -> bool {
    token.text == ";" || token.kind == Kind::Raw
}

fn is_word(token: &Token<'_>, word: &str) -> bool {
    token.kind == Kind::Word && token.text.eq_ignore_ascii_case(word)
}

fn is_an_edge(token: &Token<'_>) -> bool {
    token.text == ","
        || ends_a_statement(token)
        || is_word(token, "select")
        || is_word(token, "from")
}

fn wants_a_value(token: &Token<'_>) -> bool {
    token.kind == Kind::Symbol && !matches!(token.text, ")" | "]" | "}" | "*" | "?" | ",")
}

#[derive(Debug, Default)]
struct Level {
    is_a_list: bool,
    hidden: Option<usize>,
}

fn hidden_clauses(tokens: &[Token<'_>], covers: &Covers, end: usize) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut levels = Vec::new();
    let mut level = Level::default();
    let mut spans = covers.spans.values().peekable();
    let mut read = 0;
    let mut before: Option<&Token<'_>> = None;
    for token in tokens.iter().filter(|token| token.kind != Kind::Comment) {
        while let Some(cover) = spans.next_if(|cover| cover.source.start <= token.start) {
            if level.is_a_list && !before.is_some_and(wants_a_value) {
                _ = level.hidden.get_or_insert(cover.source.start);
            }
            read = cover.source.end;
            before = None;
        }
        if token.start < read {
            continue;
        }
        while let Some(cover) = spans.next_if(|cover| cover.source.start < span(token).end) {
            read = cover.source.end;
        }
        let hides = |level: &Level| level.hidden.map(|start| start..token.start);
        if token.text == "(" {
            levels.push(std::mem::take(&mut level));
        } else if token.text == ")" {
            found.extend(hides(&level));
            level = levels.pop().unwrap_or_default();
        } else if ends_a_statement(token) {
            levels.push(std::mem::take(&mut level));
            found.extend(levels.iter().filter_map(hides));
            levels.clear();
        } else if is_word(token, "select") {
            found.extend(hides(&level));
            level = Level {
                is_a_list: true,
                hidden: None,
            };
        } else if ENDS_OF_A_LIST.iter().any(|word| is_word(token, word)) {
            level.is_a_list &= level.hidden.is_none();
        } else if is_word(token, "from")
            && !before.is_some_and(|word| is_word(word, "distinct"))
            && (level.is_a_list || level.hidden.is_none())
        {
            level = Level::default();
        }
        before = Some(token);
    }
    levels.push(level);
    found.extend(levels.iter().filter_map(|level| Some(level.hidden?..end)));
    found
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

fn lexer(text: &str, dialect: DialectKind) -> impl Iterator<Item = Token<'_>> {
    let syntax = Syntax::readings(dialect, false).into_iter().next();
    syntax
        .into_iter()
        .flat_map(move |syntax| Lexer::new(text, syntax))
}

fn tokens(text: &str, dialect: DialectKind) -> Vec<Token<'_>> {
    let mut all = Vec::new();
    let mut offset = 0;
    let mut mark = None;
    while let Some(rest) = text.get(offset..) {
        let mut next = text.len() + 1;
        for token in lexer(rest, dialect).filter(|token| token.kind != Kind::Comment) {
            let token = Token {
                start: token.start + offset,
                ..token
            };
            if let Some(found) = commands::delimiter(&token, dialect) {
                mark = Some(found).filter(|mark| *mark != ";");
            }
            let Some(at) = mark.and_then(|mark| commands::end_mark(&token, text, mark)) else {
                all.push(token);
                continue;
            };
            next = at.end;
            if token.start < at.start {
                let text = text.get(token.start..at.start).unwrap_or_default();
                all.push(Token { text, ..token });
            }
            all.push(Token {
                kind: Kind::Symbol,
                text: text.get(at.clone()).unwrap_or_default(),
                start: at.start,
                ..token
            });
            break;
        }
        offset = next;
    }
    all
}

pub(super) fn with_one_last_line_end(
    text: &str,
    dialect: DialectKind,
    ending: &str,
) -> Option<String> {
    let last = lexer(text, dialect).last()?;
    let end = last.start + last.text.len();
    let blanks = text.get(end..)?;
    if blanks == ending || !blanks.trim().is_empty() {
        return None;
    }
    Some([text.get(..end)?, ending].concat())
}

pub(super) fn covers(text: &str, dialect: DialectKind) -> Option<Covers> {
    let tokens = tokens(text, dialect);
    let mut covers = Covers::default();
    commands::cover(text, &tokens, dialect, &mut covers);
    holes::cover(text, &tokens, dialect, &mut covers);
    covers.unread.sort_unstable_by_key(|span| span.start);
    let ends = tokens.iter().filter(|token| ends_a_statement(token));
    covers.ends.extend(ends.map(|token| token.start));
    covers.ends.sort_unstable();
    let edges = tokens.iter().filter(|token| is_an_edge(token));
    covers.edges.extend(edges.map(|token| token.start));
    covers.hidden_clauses = hidden_clauses(&tokens, &covers, text.len());
    (!covers.spans.is_empty()).then_some(covers)
}

const fn span(token: &Token<'_>) -> Range<usize> {
    token.start..token.start + token.text.len()
}

#[cfg(test)]
mod tests;
