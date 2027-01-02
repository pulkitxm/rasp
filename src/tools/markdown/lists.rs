use rustc_hash::FxHashMap;

use super::headings::is_content;
use super::options::{
    BulletIndent, BulletKind, BulletStyle, MarkerSpace, NoOptions, NumberKind, NumberStyle,
};
use super::page::{Page, is_space};
use super::rules::Out;
use super::tokens::{Kind, LISTS, Token};

const fn bullet_name(style: BulletKind) -> &'static str {
    match style {
        BulletKind::Dash => "dash",
        BulletKind::Plus => "plus",
        BulletKind::Asterisk => "asterisk",
        BulletKind::Consistent => "consistent",
        BulletKind::Sublist => "sublist",
    }
}

const fn other_bullet(style: BulletKind) -> BulletKind {
    match style {
        BulletKind::Dash => BulletKind::Plus,
        BulletKind::Plus => BulletKind::Asterisk,
        _ => BulletKind::Dash,
    }
}

fn nesting(page: &Page<'_>, mut id: usize) -> usize {
    let mut nesting = 0_usize;
    while let Some((above, _)) = page.tree.above(id, LISTS) {
        nesting = nesting.saturating_add(1);
        id = above;
    }
    nesting
}

pub(super) fn md004(page: &Page<'_>, options: &BulletStyle, out: &mut Out<'_>) {
    let mut wanted = options.style;
    let mut by_nesting: FxHashMap<usize, BulletKind> = FxHashMap::default();
    for (id, _) in page.tree.of(&[Kind::ListUnordered]) {
        let nesting = if options.style == BulletKind::Sublist {
            nesting(page, id)
        } else {
            0
        };
        let markers = page
            .tree
            .path(id, &[&[Kind::ListItemPrefix], &[Kind::ListItemMarker]]);
        for (_, marker) in markers {
            let found = match page.tree.text(marker) {
                "-" => BulletKind::Dash,
                "+" => BulletKind::Plus,
                _ => BulletKind::Asterisk,
            };
            if options.style == BulletKind::Sublist {
                let above = nesting.checked_sub(1).and_then(|at| by_nesting.get(&at));
                let own = if above == Some(&found) {
                    other_bullet(found)
                } else {
                    found
                };
                wanted = *by_nesting.entry(nesting).or_insert(own);
            } else if wanted == BulletKind::Consistent {
                wanted = found;
            }
            if found != wanted {
                let (wanted, found) = (bullet_name(wanted), bullet_name(found));
                out.span(
                    marker.start_line,
                    page.column(marker)..page.end_column(marker),
                    format!("expected {wanted}, found {found}"),
                );
            }
        }
    }
}

fn items<'t>(page: &'t Page<'_>, list: usize) -> Vec<(usize, &'t Token)> {
    page.tree.path(list, &[&[Kind::ListItemPrefix]])
}

pub(super) fn md005(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, list) in page.tree.of(LISTS) {
        let indent = page.column(list);
        let mut end = None;
        let mut is_right_aligned = false;
        for (_, item) in items(page, id) {
            let found = page.column(item);
            let marker = page.tree.text(item).trim_matches(is_space).len();
            let found_end = found.saturating_add(marker);
            let wanted_end = *end.get_or_insert(found_end);
            let (expected, found) = if list.kind == Kind::ListUnordered {
                (indent, found)
            } else if found == indent && !is_right_aligned {
                continue;
            } else if wanted_end == found_end {
                is_right_aligned = true;
                continue;
            } else if is_right_aligned {
                (wanted_end, found_end)
            } else {
                (indent, found)
            };
            if expected != found {
                out.span(
                    item.start_line,
                    0..page.end_column(item),
                    format!("expected {expected} spaces, found {found}"),
                );
            }
        }
    }
}

fn bullet_nesting(page: &Page<'_>, mut id: usize) -> Option<usize> {
    let kinds = &[Kind::BlockQuote, Kind::ListOrdered, Kind::ListUnordered];
    let mut nesting = 0_usize;
    while let Some((above, token)) = page.tree.above(id, kinds) {
        match token.kind {
            Kind::ListUnordered => nesting = nesting.saturating_add(1),
            Kind::ListOrdered => return None,
            _ => break,
        }
        id = above;
    }
    Some(nesting)
}

pub(super) fn md007(page: &Page<'_>, options: &BulletIndent, out: &mut Out<'_>) {
    let kinds = &[
        Kind::BlockQuotePrefix,
        Kind::ListItemPrefix,
        Kind::ListUnordered,
    ];
    let first = if options.start_indented {
        options.start_indent.unwrap_or(options.indent)
    } else {
        0
    };
    let mut nestings: FxHashMap<usize, usize> = FxHashMap::default();
    let mut quote: Option<&Token> = None;
    for (id, token) in page.tree.of(kinds) {
        match token.kind {
            Kind::BlockQuotePrefix => quote = Some(token),
            Kind::ListUnordered => {
                if let Some(nesting) = bullet_nesting(page, id) {
                    _ = nestings.insert(id, nesting);
                }
            }
            _ => {
                let nesting = token.parent.and_then(|parent| nestings.get(&parent));
                let Some(nesting) = nesting else {
                    continue;
                };
                let is_in_note = page.tree.above(id, &[Kind::FootnoteDefinition]).is_some();
                let expected = if is_in_note { 4_usize } else { 0 }
                    .saturating_add(first)
                    .saturating_add(nesting.saturating_mul(options.indent));
                let quoted = quote
                    .filter(|quote| quote.end_line == token.start_line)
                    .map_or(0, |quote| page.end_column(quote));
                let found = page.column(token).saturating_sub(quoted);
                if found != expected {
                    out.span(
                        token.start_line,
                        0..page.end_column(token),
                        format!("expected {expected} spaces, found {found}"),
                    );
                }
            }
        }
    }
}

fn number<'a>(page: &Page<'a>, item: usize) -> &'a str {
    page.tree
        .first(item, &[&[Kind::ListItemValue]])
        .unwrap_or_default()
}

pub(super) fn md029(page: &Page<'_>, options: &NumberStyle, out: &mut Out<'_>) {
    for (id, _) in page.tree.of(&[Kind::ListOrdered]) {
        let items = items(page, id);
        let numbers: Vec<u64> = items
            .iter()
            .map(|(item, _)| number(page, *item).parse().unwrap_or_default())
            .collect();
        let (first, is_counting) = match *numbers {
            [0, _, ..] => (0, true),
            [_, second, ..] => (1, second != 1),
            _ => (1, false),
        };
        let (start, step, example) = match options.style {
            NumberKind::Zero => (0, 0, "0/0/0"),
            NumberKind::One => (1, 0, "1/1/1"),
            NumberKind::OneOrOrdered if !is_counting => (1, 0, "1/1/1"),
            NumberKind::Ordered | NumberKind::OneOrOrdered => (first, 1, "1/2/3"),
        };
        let mut expected = start;
        for ((_, item), found) in items.iter().zip(numbers) {
            if found != expected {
                out.span(
                    item.start_line,
                    page.column(item)..page.end_column(item),
                    format!("expected {expected}, found {found}, style {example}"),
                );
            }
            expected = expected.saturating_add(step);
        }
    }
}

pub(super) fn md030(page: &Page<'_>, options: &MarkerSpace, out: &mut Out<'_>) {
    for (id, list) in page.tree.of(LISTS) {
        let items = items(page, id);
        let height = list
            .end_line
            .saturating_sub(list.start_line)
            .saturating_add(1);
        let expected = match (list.kind == Kind::ListOrdered, height == items.len()) {
            (true, true) => options.ol_single,
            (true, false) => options.ol_multi,
            (false, true) => options.ul_single,
            (false, false) => options.ul_multi,
        };
        for (item_id, item) in items {
            let spaces = page
                .tree
                .path(item_id, &[&[Kind::ListItemPrefixWhitespace]]);
            for (_, space) in spaces {
                let found = page.tree.text(space).len().max(1);
                if found != expected {
                    out.span(
                        space.start_line,
                        page.column(item)..page.end_column(item),
                        format!("expected {expected}, found {found}"),
                    );
                }
            }
        }
    }
}

pub(super) fn md032(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let mut next = 0;
    for (id, list) in page.tree.of(LISTS) {
        if id < next {
            continue;
        }
        next = page.tree.after(id);
        let first = list.start_line;
        if !page.is_blank(first.saturating_sub(1)) {
            out.line(first, "expected a blank line above");
        }
        let mut hidden = 0;
        let last = page
            .tree
            .below(id)
            .filter(|(id, token)| {
                if *id < hidden {
                    return false;
                }
                if !is_content(token) {
                    hidden = page.tree.after(*id);
                    return false;
                }
                true
            })
            .last()
            .map_or(list.end_line, |(_, token)| token.end_line);
        if !page.is_blank(last.saturating_add(1)) {
            out.line(last, "expected a blank line below");
        }
    }
}
