use std::sync::LazyLock;

use regex::Regex;
use rustc_hash::FxHashSet;

use super::html;
use super::options::{
    DuplicateHeading, FirstHeading, HeadingBlanks, HeadingKind, HeadingPunctuation, HeadingStyle,
    NoOptions, RequiredHeadings, SingleTitle, Title,
};
use super::page::{Page, is_blank, is_space};
use super::rules::Out;
use super::tokens::{HEADINGS, Kind, Token, is_html_comment};

type Pattern = LazyLock<Option<Regex>>;

static CLOSED: Pattern = LazyLock::new(|| {
    Regex::new(r"^(#+)([ \t]*)([^# \t\\]|[^# \t][^#]*?[^# \t\\])([ \t]*)((?:\\#)?)(#+)(\s*)$").ok()
});

static ENTITY: Pattern = LazyLock::new(|| {
    Regex::new(
        "&(?:#[0-9]+|#[xX][0-9a-fA-F]+|[a-zA-Z]{2,31}|blk[0-9]{2}|emsp1[34]|frac[0-9]{2}|sup[0-9]|there4);$",
    )
    .ok()
});

static EMOJI_NAME: Pattern = LazyLock::new(|| {
    Regex::new(
        ":(?:[abmovx]|[-+]1|100|1234|(?:1st|2nd|3rd)_place_medal|8ball|clock[0-9]{1,4}|e-mail|non-potable_water|o2|t-rex|u5272|u5408|u55b6|u6307|u6708|u6709|u6e80|u7121|u7533|u7981|u7a7a|[a-z]{2,15}2?|[a-z]{1,14}(?:_[a-z0-9]{1,16})+):$",
    )
    .ok()
});

fn matches(pattern: &Pattern, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

pub(super) fn level(page: &Page<'_>, id: usize) -> usize {
    let marker = page
        .tree
        .first(id, &[&[Kind::AtxHeadingSequence, Kind::SetextHeadingLine]])
        .unwrap_or_default();
    match marker.as_bytes().first() {
        Some(b'#') => marker.len().min(6),
        Some(b'-') => 2,
        _ => 1,
    }
}

fn style(page: &Page<'_>, id: usize, heading: &Token) -> HeadingKind {
    if heading.kind == Kind::SetextHeading {
        return HeadingKind::Setext;
    }
    let last = page
        .tree
        .children(id)
        .filter(|(_, child)| child.kind != Kind::Whitespace)
        .map(|(_, child)| child.kind == Kind::AtxHeadingSequence)
        .skip(1)
        .last();
    if last == Some(true) {
        HeadingKind::AtxClosed
    } else {
        HeadingKind::Atx
    }
}

const fn style_name(style: HeadingKind) -> &'static str {
    match style {
        HeadingKind::Consistent => "consistent",
        HeadingKind::Atx => "atx",
        HeadingKind::AtxClosed => "atx_closed",
        HeadingKind::Setext => "setext",
        HeadingKind::SetextWithAtx => "setext_with_atx",
        HeadingKind::SetextWithAtxClosed => "setext_with_atx_closed",
    }
}

fn text(page: &Page<'_>, id: usize) -> String {
    let text: String = page
        .tree
        .path(id, &[&[Kind::HeadingText]])
        .into_iter()
        .flat_map(|(text, _)| page.tree.children(text))
        .filter(|(_, child)| child.kind != Kind::HtmlText)
        .map(|(_, child)| page.tree.text(child))
        .collect();
    text.replace('\n', " ").trim_matches(is_space).to_owned()
}

pub(super) fn is_docfx_tab(page: &Page<'_>, id: usize) -> bool {
    let tree = &page.tree;
    let is_atx = tree
        .get(id)
        .is_some_and(|heading| heading.kind == Kind::AtxHeading);
    let texts = tree.path(id, &[&[Kind::HeadingText]]);
    let [(text, _)] = *texts else {
        return false;
    };
    let mut inside = tree.children(text);
    let (Some((link, token)), None) = (inside.next(), inside.next()) else {
        return false;
    };
    let mut targets = tree
        .below(link)
        .filter(|(_, token)| token.kind == Kind::ResourceDestinationString);
    is_atx
        && token.kind == Kind::Link
        && matches!(
            (targets.next(), targets.next()),
            (Some((_, target)), None) if tree.text(target).starts_with("#tab/")
        )
}

pub(super) fn md001(page: &Page<'_>, options: &Title, out: &mut Out<'_>) {
    let mut last: Option<usize> = page
        .has_title(options.front_matter_title.as_deref())
        .then_some(1);
    for (id, heading) in page.tree.of(HEADINGS) {
        let level = level(page, id);
        if let Some(last) = last
            && level > last.saturating_add(1)
        {
            let expected = last.saturating_add(1);
            out.line(
                heading.start_line,
                format!("expected h{expected}, found h{level}"),
            );
        }
        last = Some(level);
    }
}

pub(super) fn md003(page: &Page<'_>, options: &HeadingStyle, out: &mut Out<'_>) {
    let mut wanted = options.style;
    for (id, heading) in page.tree.of(HEADINGS) {
        let found = style(page, id, heading);
        if wanted == HeadingKind::Consistent {
            wanted = found;
        }
        let is_big = level(page, id) <= 2;
        let expected = match wanted {
            HeadingKind::SetextWithAtx | HeadingKind::SetextWithAtxClosed if is_big => {
                HeadingKind::Setext
            }
            HeadingKind::SetextWithAtx => HeadingKind::Atx,
            HeadingKind::SetextWithAtxClosed => HeadingKind::AtxClosed,
            one => one,
        };
        if found != expected {
            let (expected, found) = (style_name(expected), style_name(found));
            out.line(
                heading.start_line,
                format!("expected {expected}, found {found}"),
            );
        }
    }
}

pub(super) fn md018(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let ignored = page.lines_of(&[
        Kind::CodeFenced,
        Kind::CodeIndented,
        Kind::HtmlFlow,
        Kind::MathFlow,
    ]);
    for (number, line) in page.numbered() {
        let rest = line.trim_start_matches('#');
        let hashes = line.len().saturating_sub(rest.len());
        if hashes > 0
            && !ignored.has(number)
            && !rest.is_empty()
            && !rest.starts_with([' ', '\t'])
            && !line.trim_end_matches(is_space).ends_with('#')
            && !line.starts_with("#\u{fe0f}\u{20e3}")
        {
            let next = rest.chars().next().map_or(0, char::len_utf8);
            out.span(number, 0..hashes.saturating_add(next), "");
        }
    }
}

fn check_spaces(page: &Page<'_>, id: usize, heading: &Token, is_end: bool, out: &mut Out<'_>) {
    let mut children: Vec<(usize, &Token)> = page.tree.children(id).collect();
    if is_end {
        children.reverse();
    }
    let sequence = children
        .iter()
        .position(|(_, child)| child.kind == Kind::AtxHeadingSequence);
    let space = sequence.and_then(|at| children.get(at.saturating_add(1)));
    if let Some((_, space)) = space
        && space.kind == Kind::Whitespace
        && page.tree.text(space).len() > 1
    {
        let start = page.column(space).saturating_add(1);
        out.span(heading.start_line, start..page.end_column(space), "");
    }
}

pub(super) fn md019(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, heading) in page.tree.of(&[Kind::AtxHeading]) {
        if style(page, id, heading) == HeadingKind::Atx {
            check_spaces(page, id, heading, false, out);
        }
    }
}

pub(super) fn md021(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, heading) in page.tree.of(&[Kind::AtxHeading]) {
        if style(page, id, heading) == HeadingKind::AtxClosed {
            check_spaces(page, id, heading, false, out);
            check_spaces(page, id, heading, true, out);
        }
    }
}

pub(super) fn md020(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let ignored = page.lines_of(&[
        Kind::CodeFenced,
        Kind::CodeIndented,
        Kind::HtmlFlow,
        Kind::MathFlow,
    ]);
    let lines = page
        .numbered()
        .filter(|(number, line)| line.starts_with('#') && !ignored.has(*number));
    for (number, line) in lines {
        let Some(parts) = CLOSED.as_ref().and_then(|closed| closed.captures(line)) else {
            continue;
        };
        let size = |part: usize| parts.get(part).map_or(0, |part| part.len());
        let is_left = size(2) == 0;
        let is_right = size(4) == 0 || size(5) > 0;
        if is_left {
            let end = line.ceil_char_boundary(size(1).saturating_add(1));
            out.span(number, 0..end, "");
        } else if is_right {
            let end = line.len().saturating_sub(size(7));
            let start = end.saturating_sub(size(6)).saturating_sub(1);
            out.span(number, line.floor_char_boundary(start)..end, "");
        }
    }
}

pub(super) fn md022(page: &Page<'_>, options: &HeadingBlanks, out: &mut Out<'_>) {
    let count = page.lines.len();
    let is_blank_above = |line: usize, above: usize| {
        line.checked_sub(above).filter(|at| *at > 0).map_or_else(
            || {
                let past = above.saturating_sub(line);
                let at = page.front.len().checked_sub(past.saturating_add(1));
                let in_front = at.and_then(|at| page.front.get(at));
                !options.include_front_matter || in_front.is_none_or(|line| is_blank(line))
            },
            |at| page.is_blank(at),
        )
    };
    for (id, heading) in page.tree.of(HEADINGS) {
        let level = level(page, id);
        if let Some(wanted) = options.lines_above.of(level) {
            let found = (1..=wanted)
                .take_while(|above| is_blank_above(heading.start_line, *above))
                .count();
            if found != wanted {
                out.line(
                    heading.start_line,
                    format!("expected {wanted} above, found {found}"),
                );
            }
        }
        if let Some(wanted) = options.lines_below.of(level) {
            let found = (1..=wanted)
                .map(|below| heading.end_line.saturating_add(below))
                .take_while(|line| *line > count || page.is_blank(*line))
                .count();
            if found != wanted {
                out.line(
                    heading.start_line,
                    format!("expected {wanted} below, found {found}"),
                );
            }
        }
    }
}

pub(super) fn md023(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let kinds = &[Kind::AtxHeading, Kind::LinePrefix, Kind::SetextHeading];
    let mut before: Option<&Token> = None;
    for (_, token) in page.tree.of(kinds) {
        if let Some(space) = before
            && space.kind == Kind::LinePrefix
            && token.kind != Kind::LinePrefix
            && space.start_line == token.start_line
        {
            out.span(
                space.start_line,
                page.column(space)..page.end_column(space),
                "",
            );
        }
        before = Some(token);
    }
}

pub(super) fn md024(page: &Page<'_>, options: &DuplicateHeading, out: &mut Out<'_>) {
    let mut known: Vec<FxHashSet<String>> = vec![FxHashSet::default(); 7];
    let mut last = 1;
    for (id, heading) in page.tree.of(HEADINGS) {
        let text = text(page, id);
        if options.siblings_only {
            let level = level(page, id);
            let renewed = if level > last {
                last.saturating_add(1)..level.saturating_add(1)
            } else {
                level.saturating_add(1)..last.saturating_add(1)
            };
            for level in known.get_mut(renewed).unwrap_or_default() {
                level.clear();
            }
            last = level;
        }
        if let Some(known) = known.get_mut(last) {
            if known.contains(&text) {
                out.line(heading.start_line, text);
            } else {
                _ = known.insert(text);
            }
        }
    }
}

const fn holds_nothing(token: &Token) -> bool {
    matches!(
        token.kind,
        Kind::BlockQuotePrefix
            | Kind::Invisible
            | Kind::LineEnding
            | Kind::LineEndingBlank
            | Kind::LinePrefix
            | Kind::ListItemIndent
            | Kind::UndefinedReference
            | Kind::UndefinedCollapsed
            | Kind::UndefinedFull
            | Kind::UndefinedShortcut
    )
}

pub(super) const fn is_content(token: &Token) -> bool {
    !holds_nothing(token)
}

fn is_comment(page: &Page<'_>, token: &Token) -> bool {
    token.kind == Kind::HtmlFlow && is_html_comment(page.tree.text(token))
}

pub(super) fn md025(page: &Page<'_>, options: &SingleTitle, out: &mut Out<'_>) {
    let titles: Vec<(usize, &Token)> = page
        .tree
        .of(HEADINGS)
        .filter(|(id, _)| level(page, *id) == options.level && !is_docfx_tab(page, *id))
        .collect();
    let Some((first, _)) = titles.first() else {
        return;
    };
    let in_front = page.has_title(options.front_matter_title.as_deref());
    let top: Vec<(usize, &Token)> = page.tree.top().collect();
    let before = top
        .iter()
        .position(|(id, _)| id == first)
        .unwrap_or_else(|| top.len().saturating_sub(1));
    let is_first = top
        .iter()
        .take(before)
        .all(|(_, token)| holds_nothing(token) || is_comment(page, token));
    if in_front || is_first {
        for (id, heading) in titles.iter().skip(usize::from(!in_front)) {
            out.line(heading.start_line, text(page, *id));
        }
    }
}

pub(super) fn md026(page: &Page<'_>, options: &HeadingPunctuation, out: &mut Out<'_>) {
    for (_, heading) in page.tree.of(&[Kind::HeadingText]) {
        let text = page.tree.text(heading);
        let rest = text.trim_end_matches(|c| options.punctuation.contains(c));
        if rest.len() < text.len() && !matches(&ENTITY, text) && !matches(&EMOJI_NAME, text) {
            let end = page.end_column(heading);
            let marks = text.get(rest.len()..).unwrap_or_default();
            let rest = rest.trim_end_matches(is_space);
            let length = text.len().saturating_sub(rest.len());
            out.span(
                heading.end_line,
                end.saturating_sub(length)..end,
                format!("`{marks}`"),
            );
        }
    }
}

pub(super) fn md041(page: &Page<'_>, options: &FirstHeading, out: &mut Out<'_>) {
    if page.has_title(options.front_matter_title.as_deref()) {
        return;
    }
    for (id, token) in page.tree.top() {
        if holds_nothing(token) || is_comment(page, token) {
            continue;
        }
        let found = if HEADINGS.contains(&token.kind) {
            Some(level(page, id))
        } else {
            html::heading_level(page, id, token)
        };
        if found.is_none() && options.allow_preamble {
            continue;
        }
        if found != Some(options.level) {
            out.line(token.start_line, "");
        }
        return;
    }
}

const NO_HEADING: &str = "[No heading]";
const MOST_LOOPS: usize = 1000;

fn is_heading_pattern(heading: &str) -> bool {
    let is_loop = !heading.is_empty() && heading.chars().all(|c| c == '^');
    matches!(heading, "*" | "+" | "?") || is_loop || parts(heading).is_some()
}

fn parts(heading: &str) -> Option<(usize, &str)> {
    let rest = heading.trim_start_matches(['#', '%']);
    let level = heading.len().saturating_sub(rest.len());
    let text = rest.trim_start_matches(is_space);
    ((1..=6).contains(&level) && text.len() < rest.len() && !text.is_empty())
        .then_some((level, text))
}

fn is_expected(found: &str, expected: &str, options: &RequiredHeadings) -> bool {
    if expected.starts_with('%') {
        return parts(found).zip(parts(expected)).is_some_and(
            |((level, text), (wanted, pattern))| {
                level == wanted
                    && regex::RegexBuilder::new(pattern)
                        .case_insensitive(!options.match_case)
                        .build()
                        .is_ok_and(|pattern| pattern.is_match(text))
            },
        );
    }
    if options.match_case {
        found == expected
    } else {
        found.to_lowercase() == expected.to_lowercase()
    }
}

struct Required<'a> {
    headings: Vec<&'a str>,
    at: usize,
}

impl<'a> Required<'a> {
    fn next(&mut self, skips_loops: bool) -> &'a str {
        loop {
            let next = self.headings.get(self.at).copied().unwrap_or(NO_HEADING);
            self.at = self.at.saturating_add(1);
            if !skips_loops || !next.starts_with('^') {
                return next;
            }
        }
    }

    fn after_loop(
        &mut self,
        found: &str,
        mark: &str,
        options: &RequiredHeadings,
    ) -> (&'a str, bool) {
        let here = self.at;
        let next = self.next(true);
        if is_expected(found, next, options) {
            return (next, false);
        }
        let before = self.headings.get(..here.saturating_sub(1));
        let start = before
            .unwrap_or_default()
            .iter()
            .rposition(|heading| *heading == mark);
        match start {
            Some(start) => {
                self.at = start.saturating_add(1);
                (self.next(false), true)
            }
            None => (next, true),
        }
    }
}

pub(super) fn md043(page: &Page<'_>, options: &RequiredHeadings, out: &mut Out<'_>) {
    let Some(headings) = &options.headings else {
        return;
    };
    let usable = |heading: &'_ String| is_heading_pattern(heading);
    let mut required = Required {
        headings: headings
            .iter()
            .map(|heading| {
                if usable(heading) {
                    &**heading
                } else {
                    "[Invalid syntax]"
                }
            })
            .collect(),
        at: 0,
    };
    let mut loops = 0_usize;
    let mut takes_anything = false;
    for (id, heading) in page.tree.of(HEADINGS) {
        let found = format!("{} {}", "#".repeat(level(page, id)), text(page, id));
        let mut expected = required.next(false);
        if expected.starts_with('^') {
            let (next, is_loop) = required.after_loop(&found, expected, options);
            expected = next;
            loops = loops.saturating_add(usize::from(is_loop));
        }
        if loops > MOST_LOOPS {
            out.line(heading.start_line, "too many loops");
            return;
        }
        match expected {
            "*" => {
                let next = required.next(true);
                if !is_expected(&found, next, options) {
                    takes_anything = true;
                    required.at = required.at.saturating_sub(1);
                }
            }
            "+" => takes_anything = true,
            "?" => {}
            _ if is_expected(&found, expected, options) => takes_anything = false,
            _ if takes_anything => required.at = required.at.saturating_sub(1),
            _ => {
                out.line(
                    heading.start_line,
                    format!("expected `{expected}`, found `{found}`"),
                );
                return;
            }
        }
    }
    let missing = required
        .headings
        .iter()
        .skip(required.at)
        .find(|heading| **heading != "*" && !heading.starts_with('^'));
    if let Some(missing) = missing {
        out.line(
            page.lines.len(),
            format!("expected `{missing}`, found the end of the file"),
        );
    }
}
