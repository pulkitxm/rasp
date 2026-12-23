use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn file(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 2000);
    Box::new(move |source, found| {
        let count = source.line_count();
        if count > max {
            found.line(1, format!("The file has {count} lines, the limit is {max}"));
        }
    })
}

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
fn width(text: &str, tab_width: usize) -> usize {
    if text.is_ascii() && !text.contains('\t') {
        return text.len();
    }
    text.encode_utf16()
        .take(text.chars().count())
        .fold(0, |width, unit| {
            if unit == u16::from(b'\t') {
                (width / tab_width + 1) * tab_width
            } else {
                width + 1
            }
        })
}

pub(super) fn line(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 80);
    let ignored = options.pattern("ignorePattern", "^(package|import) .*");
    let tab_width = options.number("tabWidth", 0);
    Box::new(move |source, found| {
        let tab_width = if tab_width == 0 {
            source.file.tab_width
        } else {
            tab_width
        };
        for (line, text) in source.lines() {
            if text.len() * tab_width <= max {
                continue;
            }
            let width = width(text, tab_width);
            if width > max && !ignored.finds(text) {
                let message = format!("The line is {width} columns wide, the limit is {max}");
                found.line(line, message);
            }
        }
    })
}

fn braces(source: &Source<'_, '_>, block: Ref) -> Option<(u32, u32)> {
    let start = source.start(block);
    let end = source.tree.child(block, Kind::Rcurly)?;
    Some((start, source.start(end)))
}

fn line_span(source: &Source<'_, '_>, (start, end): (u32, u32)) -> usize {
    source.file.line_index(end) - source.file.line_index(start) + 1
}

fn lines_with_code(source: &Source<'_, '_>, (start, end): (u32, u32)) -> usize {
    let file = source.file;
    let mut count = 0;
    let mut next = 0;
    for token in file.tokens(start, end + 1) {
        let first = file.line_index(token.start).max(next);
        let last = file.line_index(token.end - 1);
        count += (last + 1).saturating_sub(first);
        next = next.max(last + 1);
    }
    count
}

pub(super) fn method(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 150);
    let counts_empty = options.flag("countEmpty", true);
    let kinds = options.tokens(&[Kind::MethodDef, Kind::CtorDef, Kind::CompactCtorDef], &[]);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at)) {
                continue;
            }
            let body = source.child(at, Kind::Slist);
            let Some(braces) = body.and_then(|body| braces(source, body)) else {
                continue;
            };
            let mut count = line_span(source, braces);
            if count > max && !counts_empty {
                count = lines_with_code(source, braces);
            }
            if count > max {
                let name = source.name(at);
                let message = format!("`{name}` has {count} lines, the limit is {max}");
                found.node(source, at, message);
            }
        }
    })
}

pub(super) fn anonymous_class(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 20);
    drop(options.tokens(&[Kind::LiteralNew], &[]));
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::LiteralNew {
                continue;
            }
            let body = source.child(at, Kind::Objblock);
            let Some(braces) = body.and_then(|body| braces(source, body)) else {
                continue;
            };
            let count = line_span(source, braces);
            if count > max {
                let message = format!("The class has {count} lines, the limit is {max}");
                found.node(source, at, message);
            }
        }
    })
}

fn leaf(source: &Source<'_, '_>, at: Ref, child: impl Fn(Ref) -> Option<Ref>) -> u32 {
    let leaf = std::iter::successors(Some(at), |at| child(*at)).last();
    source.start(leaf.unwrap_or(at))
}

pub(super) fn lambda(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 10);
    drop(options.tokens(&[Kind::Lambda], &[]));
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let Some(body) = source.last(at).filter(|_| source.kind(at) == Kind::Lambda) else {
                continue;
            };
            let end = leaf(source, body, |at| source.last(at));
            let start = if source.kind(body) == Kind::Slist {
                source.start(body)
            } else {
                leaf(source, body, |at| source.first(at))
            };
            let first = source.file.line_index(start);
            let count = (source.file.line_index(end) + 1).saturating_sub(first);
            if count > max {
                let message = format!("The lambda body has {count} lines, the limit is {max}");
                found.node(source, at, message);
            }
        }
    })
}
