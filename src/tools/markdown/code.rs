use super::options::{
    CodeKind, CodeLanguage, CodeStyle, FenceKind, FenceStyle, ListItems, NoOptions,
};
use super::page::{Page, is_space};
use super::rules::Out;
use super::tokens::{Kind, LISTS, Token};

const BLOCKS: &[Kind] = &[Kind::CodeFenced, Kind::CodeIndented];

fn dollar(text: &str) -> Option<(usize, usize)> {
    let code = text.trim_start_matches(is_space);
    let rest = code.strip_prefix('$')?;
    let command = rest.trim_start_matches(is_space);
    let start = text.len().saturating_sub(code.len());
    (command.len() < rest.len()).then(|| (start, text.len().saturating_sub(command.len())))
}

pub(super) fn md014(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, _) in page.tree.of(BLOCKS) {
        let dollars: Option<Vec<(usize, usize, usize)>> = page
            .tree
            .children(id)
            .filter(|(_, line)| line.kind == Kind::CodeFlowValue)
            .map(|(_, line)| {
                let (start, end) = dollar(page.tree.text(line))?;
                let column = page.column(line);
                Some((
                    line.start_line,
                    column.saturating_add(start),
                    column.saturating_add(end),
                ))
            })
            .collect();
        for (line, start, end) in dollars.unwrap_or_default() {
            out.span(line, start..end, "");
        }
    }
}

pub(super) fn md031(page: &Page<'_>, options: &ListItems, out: &mut Out<'_>) {
    for (id, code) in page.tree.of(&[Kind::CodeFenced]) {
        if !options.list_items && page.tree.above(id, LISTS).is_some() {
            continue;
        }
        if !page.is_blank(code.start_line.saturating_sub(1)) {
            out.line(code.start_line, "expected a blank line above");
        }
        let after = code.end_line.saturating_add(1);
        if !page.is_blank(after) && !page.is_blank(code.end_line) {
            out.line(code.end_line, "expected a blank line below");
        }
    }
}

pub(super) fn md038(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, _) in page.tree.of(&[Kind::CodeText]) {
        let pieces = |kind: Kind| -> Vec<&Token> {
            let pieces = page.tree.children(id).map(|(_, piece)| piece);
            pieces.filter(|piece| piece.kind == kind).collect()
        };
        let data = pieces(Kind::CodeTextData);
        let padding = pieces(Kind::CodeTextPadding);
        let (Some(first), Some(last)) = (data.first(), data.last()) else {
            continue;
        };
        let text = page.tree.text(first);
        let code = text.trim_start_matches(is_space);
        let starts_with_tick = code.starts_with('`');
        let needed = usize::from(starts_with_tick && padding.is_empty());
        let before = if code.is_empty() {
            0
        } else {
            text.len().saturating_sub(code.len()).saturating_sub(needed)
        };
        let text = page.tree.text(last);
        let code = text.trim_end_matches(is_space);
        let ends_with_tick = code.ends_with('`');
        let needed = usize::from(ends_with_tick && padding.is_empty());
        let after = if code.is_empty() {
            0
        } else {
            text.len().saturating_sub(code.len()).saturating_sub(needed)
        };
        let has_padding = !padding.is_empty() && !starts_with_tick && !ends_with_tick;
        let pad = usize::from(has_padding && before > 0 && after > 0);
        if before > 0 {
            let start = page.column(first);
            out.span(
                first.start_line,
                start.saturating_sub(pad)..start.saturating_add(before),
                "at the start",
            );
        }
        if after > 0 {
            let end = page.end_column(last);
            out.span(
                last.end_line,
                end.saturating_sub(after)..end.saturating_add(pad),
                "at the end",
            );
        }
    }
}

pub(super) fn md040(page: &Page<'_>, options: &CodeLanguage, out: &mut Out<'_>) {
    for (id, code) in page.tree.of(&[Kind::CodeFenced]) {
        let info = page
            .tree
            .children(id)
            .find(|(_, child)| child.kind == Kind::CodeFencedFence)
            .map(|(fence, _)| {
                let first = |kind| page.tree.first(fence, &[&[kind]]);
                (
                    first(Kind::CodeFencedFenceInfo),
                    first(Kind::CodeFencedFenceMeta),
                )
            });
        let (language, rest) = info.unwrap_or_default();
        let allowed = &options.allowed_languages;
        match language {
            None | Some("") => out.line(code.start_line, ""),
            Some(language)
                if !allowed.is_empty() && !allowed.iter().any(|allowed| allowed == language) =>
            {
                out.line(code.start_line, format!("`{language}` is not allowed"));
            }
            _ => {}
        }
        if options.language_only
            && let Some(rest) = rest
        {
            out.line(
                code.start_line,
                format!("expected only a language, found `{rest}`"),
            );
        }
    }
}

const fn code_name(kind: CodeKind) -> &'static str {
    match kind {
        CodeKind::Consistent => "consistent",
        CodeKind::Fenced => "fenced",
        CodeKind::Indented => "indented",
    }
}

pub(super) fn md046(page: &Page<'_>, options: &CodeStyle, out: &mut Out<'_>) {
    let mut wanted = options.style;
    for (_, code) in page.tree.of(BLOCKS) {
        let found = if code.kind == Kind::CodeFenced {
            CodeKind::Fenced
        } else {
            CodeKind::Indented
        };
        if wanted == CodeKind::Consistent {
            wanted = found;
        }
        if found != wanted {
            let (wanted, found) = (code_name(wanted), code_name(found));
            out.line(code.start_line, format!("expected {wanted}, found {found}"));
        }
    }
}

const fn fence_name(kind: FenceKind) -> &'static str {
    match kind {
        FenceKind::Consistent => "consistent",
        FenceKind::Backtick => "backtick",
        FenceKind::Tilde => "tilde",
    }
}

pub(super) fn md048(page: &Page<'_>, options: &FenceStyle, out: &mut Out<'_>) {
    let mut wanted = options.style;
    for (_, code) in page.tree.of(&[Kind::CodeFenced]) {
        let found = if page.tree.text(code).starts_with('~') {
            FenceKind::Tilde
        } else {
            FenceKind::Backtick
        };
        if wanted == FenceKind::Consistent {
            wanted = found;
        }
        if found != wanted {
            let (wanted, found) = (fence_name(wanted), fence_name(found));
            out.line(code.start_line, format!("expected {wanted}, found {found}"));
        }
    }
}
