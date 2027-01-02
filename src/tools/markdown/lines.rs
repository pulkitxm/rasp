use super::links::references;
use super::options::{
    HardTabs, ListItems, LongLines, MultipleBlanks, NoOptions, RuleStyle, TrailingSpaces,
};
use super::page::{Lines, Page, is_space, units};
use super::rules::Out;
use super::tokens::{HEADINGS, Kind, LISTS, Token};

const CODE: &[Kind] = &[Kind::CodeFenced, Kind::CodeIndented];

pub(super) type Position = (usize, usize);

#[derive(Debug, Clone, Copy)]
pub(super) struct Area {
    pub(super) start: Position,
    pub(super) end: Position,
}

impl Area {
    pub(super) fn of(page: &Page<'_>, token: &Token) -> Self {
        Self {
            start: (token.start_line, page.column(token)),
            end: (token.end_line, page.end_column(token)),
        }
    }

    pub(super) const fn in_line(line: usize, column: usize, length: usize) -> Self {
        Self {
            start: (line, column),
            end: (line, column.saturating_add(length).saturating_sub(1)),
        }
    }

    pub(super) fn meets(self, other: Self) -> bool {
        if self.start <= other.start {
            other.start <= self.end
        } else {
            self.start <= other.end
        }
    }
}

fn inside_fences(page: &Page<'_>, lines: &mut Lines) {
    for (_, code) in page.tree.of(&[Kind::CodeFenced]) {
        lines.add(code.start_line.saturating_add(1)..=code.end_line.saturating_sub(1));
    }
}

fn in_lists(page: &Page<'_>) -> Lines {
    let mut lines = Lines::default();
    for (id, list) in page.tree.of(LISTS) {
        lines.add(list.start_line..=list.end_line);
        let children: Vec<(usize, &Token)> = page.tree.children(id).collect();
        let mut is_trailing = true;
        for (_, child) in children.iter().rev() {
            match child.kind {
                Kind::Paragraph | Kind::Definition => is_trailing = false,
                Kind::ListItemIndent if is_trailing => lines.remove(child.start_line),
                Kind::ListItemPrefix => is_trailing = true,
                _ => {}
            }
        }
    }
    lines
}

pub(super) fn md009(page: &Page<'_>, options: &TrailingSpaces, out: &mut Out<'_>) {
    let mut code = Lines::default();
    if !options.code_blocks {
        code = page.lines_of(&[Kind::CodeIndented]);
        inside_fences(page, &mut code);
    }
    let lists = if options.list_item_empty_lines {
        in_lists(page)
    } else {
        Lines::default()
    };
    let (mut paragraphs, mut code_texts) = (Lines::default(), Lines::default());
    if options.strict {
        for (_, token) in page.tree.of(&[Kind::Paragraph, Kind::CodeText]) {
            let lines = if token.kind == Kind::Paragraph {
                &mut paragraphs
            } else {
                &mut code_texts
            };
            lines.add(token.start_line..=token.end_line.saturating_sub(1));
        }
    }
    let expected = if options.br_spaces < 2 {
        0
    } else {
        options.br_spaces
    };
    for (number, line) in page.numbered() {
        let kept = line.trim_end_matches(is_space);
        if kept.len() == line.len() || code.has(number) || lists.has(number) {
            continue;
        }
        let found = line.chars().count().saturating_sub(kept.chars().count());
        let is_useless = options.strict && (!paragraphs.has(number) || code_texts.has(number));
        if found != expected || is_useless {
            let wanted = if expected == 0 {
                "0".to_owned()
            } else {
                format!("0 or {expected}")
            };
            out.span(
                number,
                kept.len()..line.len(),
                format!("expected {wanted}, found {found}"),
            );
        }
    }
}

fn code_areas(page: &Page<'_>, options: &HardTabs) -> Vec<Area> {
    let kinds: &[Kind] = match (
        options.code_blocks,
        options.ignore_code_languages.is_empty(),
    ) {
        (true, true) => &[],
        (true, false) => &[Kind::CodeFenced],
        (false, _) => &[Kind::CodeFenced, Kind::CodeIndented, Kind::CodeText],
    };
    let is_ignored = |language: &str| {
        let language = language.to_lowercase();
        let mut languages = options.ignore_code_languages.iter();
        languages.any(|ignored| ignored.to_lowercase() == language)
    };
    page.tree
        .of(kinds)
        .filter(|(id, token)| {
            token.kind != Kind::CodeFenced
                || options.ignore_code_languages.is_empty()
                || page
                    .tree
                    .path(
                        *id,
                        &[&[Kind::CodeFencedFence], &[Kind::CodeFencedFenceInfo]],
                    )
                    .iter()
                    .all(|(_, info)| is_ignored(page.tree.text(info)))
        })
        .map(|(_, token)| {
            if token.kind == Kind::CodeFenced {
                Area {
                    start: (token.start_line.saturating_add(1), 0),
                    end: (token.end_line.saturating_sub(1), usize::MAX),
                }
            } else {
                Area::of(page, token)
            }
        })
        .collect()
}

pub(super) fn md010(page: &Page<'_>, options: &HardTabs, out: &mut Out<'_>) {
    if !page.text.contains('\t') {
        return;
    }
    let areas = code_areas(page, options);
    for (number, line) in page.numbered() {
        let mut from = 0;
        while let Some(at) = line.get(from..).and_then(|rest| rest.find('\t')) {
            let start = from.saturating_add(at);
            let rest = line.get(start..).unwrap_or_default();
            let length = rest
                .len()
                .saturating_sub(rest.trim_start_matches('\t').len());
            from = start.saturating_add(length);
            let tabs = Area::in_line(number, start, length);
            if !areas.iter().any(|area| area.meets(tabs)) {
                out.span(number, start..from, "");
            }
        }
    }
}

pub(super) fn md012(page: &Page<'_>, options: &MultipleBlanks, out: &mut Out<'_>) {
    let code = page.lines_of(CODE);
    let mut count = 0_usize;
    for (number, line) in page.numbered() {
        let is_blank = !code.has(number) && line.trim_matches(is_space).is_empty();
        count = if is_blank { count.saturating_add(1) } else { 0 };
        if count > options.maximum {
            out.line(
                number,
                format!("expected {}, found {count}", options.maximum),
            );
        }
    }
}

struct Places {
    headings: Lines,
    code: Lines,
    tables: Lines,
    only_links: Lines,
    definitions: Lines,
}

impl Places {
    fn new(page: &Page<'_>) -> Self {
        let links = &[
            Kind::Autolink,
            Kind::Image,
            Kind::Link,
            Kind::LiteralAutolink,
        ];
        let mut only_links = page.lines_of(links);
        for (id, _) in page.tree.of(&[Kind::Paragraph]) {
            for (_, data) in page.tree.path(id, &[&[Kind::Data]]) {
                (data.start_line..=data.end_line).for_each(|line| only_links.remove(line));
            }
        }
        let mut definitions = Lines::default();
        for lines in &references(page).definition_lines {
            definitions.add(lines.clone());
        }
        Self {
            headings: page.lines_of(HEADINGS),
            code: page.lines_of(CODE),
            tables: page.lines_of(&[Kind::Table]),
            only_links,
            definitions,
        }
    }
}

fn cannot_wrap(line: &str) -> bool {
    line.trim_end_matches(|c| !is_space(c))
        .chars()
        .all(|c| matches!(c, '#' | '>') || is_space(c))
}

fn byte_of_unit(line: &str, unit: usize) -> usize {
    let mut left = unit;
    line.char_indices()
        .find_map(|(at, c)| {
            if left == 0 {
                return Some(at);
            }
            left = left.saturating_sub(c.len_utf16());
            None
        })
        .unwrap_or(line.len())
}

pub(super) fn md013(page: &Page<'_>, options: &LongLines, out: &mut Out<'_>) {
    let in_headings = options.heading_line_length.unwrap_or(options.line_length);
    let fits_code = options
        .code_block_line_length
        .unwrap_or(options.line_length);
    let least = options.line_length.min(in_headings).min(fits_code);
    if page.lines.iter().all(|line| line.len() < least) {
        return;
    }
    let places = Places::new(page);
    for (number, line) in page.numbered() {
        if line.len() < least {
            continue;
        }
        let is_code = places.code.has(number);
        let is_heading = places.headings.has(number);
        let most = if is_code {
            fits_code
        } else if is_heading {
            in_headings
        } else {
            options.line_length
        };
        let is_left_out = (is_code && !options.code_blocks)
            || (is_heading && !options.headings)
            || (places.tables.has(number) && !options.tables)
            || places.definitions.has(number);
        if most == 0 || is_left_out {
            continue;
        }
        let written = page.written(number);
        let length = units(written);
        let before = line.trim_end_matches(|c| !matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' '));
        let counted = if options.strict || options.stern {
            length
        } else {
            units(written.get(..before.len()).unwrap_or_default()).saturating_add(1)
        };
        let is_allowed = !options.strict
            && ((options.stern && cannot_wrap(line)) || places.only_links.has(number));
        if counted > most && length != most && !is_allowed {
            out.span(
                number,
                byte_of_unit(written, most)..written.len(),
                format!("expected {most}, found {length}"),
            );
        }
    }
}

pub(super) fn md027(page: &Page<'_>, options: &ListItems, out: &mut Out<'_>) {
    for (id, space) in page.tree.of(&[Kind::LinePrefix]) {
        let parent = space.parent.and_then(|parent| page.tree.get(parent));
        let is_code = parent.is_some_and(|parent| parent.kind == Kind::CodeIndented);
        let before = page.tree.before(id);
        if is_code || before.is_none_or(|(_, token)| token.kind != Kind::BlockQuotePrefix) {
            continue;
        }
        let is_in_list = || {
            let next = page.tree.following(id).next();
            next.is_some_and(|(_, next)| LISTS.contains(&next.kind))
                || page.tree.above(id, LISTS).is_some()
        };
        if options.list_items || !is_in_list() {
            out.span(
                space.start_line,
                page.column(space)..page.end_column(space),
                "",
            );
        }
    }
}

pub(super) fn md028(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, _) in page.tree.of(&[Kind::BlockQuote]) {
        let mut blank = Vec::new();
        for (_, next) in page.tree.following(id) {
            match next.kind {
                Kind::LineEndingBlank => blank.push(next.start_line),
                Kind::LineEnding | Kind::ListItemIndent | Kind::LinePrefix => {}
                Kind::BlockQuote => {
                    for line in blank {
                        out.line(line, "");
                    }
                    break;
                }
                _ => break,
            }
        }
    }
}

pub(super) fn md035(page: &Page<'_>, options: &RuleStyle, out: &mut Out<'_>) {
    let mut wanted = options.style.trim();
    for (_, rule) in page.tree.of(&[Kind::ThematicBreak]) {
        let found = page.tree.text(rule);
        if matches!(wanted, "consistent" | "") {
            wanted = found;
        }
        if found != wanted {
            out.line(
                rule.start_line,
                format!("expected `{wanted}`, found `{found}`"),
            );
        }
    }
}

pub(super) fn md047(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let last = page.lines.len();
    if !page.is_blank(last) {
        let line = page.written(last);
        let start = line.char_indices().next_back().map_or(0, |(at, _)| at);
        out.span(last, start..line.len(), "");
    }
}
