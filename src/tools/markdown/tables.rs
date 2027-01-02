use oxc_formatter_core::string_width;

use super::options::{ColumnKind, ColumnStyle, NoOptions, PipeKind, PipeStyle};
use super::page::Page;
use super::rules::Out;
use super::tokens::{Kind, ROWS, Token};

const fn pipe_name(kind: PipeKind) -> &'static str {
    match kind {
        PipeKind::Consistent => "consistent",
        PipeKind::LeadingOnly => "leading_only",
        PipeKind::TrailingOnly => "trailing_only",
        PipeKind::LeadingAndTrailing => "leading_and_trailing",
        PipeKind::NoLeadingOrTrailing => "no_leading_or_trailing",
        PipeKind::PerTable => "per_table",
    }
}

const fn pipes(kind: PipeKind) -> (bool, bool) {
    (
        !matches!(kind, PipeKind::NoLeadingOrTrailing | PipeKind::TrailingOnly),
        !matches!(kind, PipeKind::NoLeadingOrTrailing | PipeKind::LeadingOnly),
    )
}

fn cells<'t>(page: &'t Page<'_>, row: usize) -> Vec<(usize, &'t Token)> {
    page.tree.path(row, &[&[Kind::TableCell]])
}

fn has_pipe(page: &Page<'_>, cell: usize, is_end: bool) -> bool {
    let mut parts = page
        .tree
        .children(cell)
        .map(|(_, part)| part.kind)
        .filter(|kind| !matches!(kind, Kind::LinePrefix | Kind::Whitespace));
    let part = if is_end { parts.last() } else { parts.next() };
    part == Some(Kind::TableCellDivider)
}

pub(super) fn md055(page: &Page<'_>, options: &PipeStyle, out: &mut Out<'_>) {
    let mut wanted = options.style;
    let mut table = None;
    for (id, row) in page.tree.of(ROWS) {
        let own = page.tree.above(id, &[Kind::Table]).map(|(table, _)| table);
        if options.style == PipeKind::PerTable && own != table {
            wanted = PipeKind::Consistent;
            table = own;
        }
        let cells = cells(page, id);
        let (Some((first, _)), Some((last, _))) = (cells.first(), cells.last()) else {
            continue;
        };
        let has = (has_pipe(page, *first, false), has_pipe(page, *last, true));
        let found = match has {
            (true, true) => PipeKind::LeadingAndTrailing,
            (true, false) => PipeKind::LeadingOnly,
            (false, true) => PipeKind::TrailingOnly,
            (false, false) => PipeKind::NoLeadingOrTrailing,
        };
        if wanted == PipeKind::Consistent {
            wanted = found;
        }
        let needs = pipes(wanted);
        let (start, end) = (page.column(row), page.end_column(row));
        for (has, needs, name, span) in [
            (has.0, needs.0, "leading", start..start.saturating_add(1)),
            (has.1, needs.1, "trailing", end.saturating_sub(1)..end),
        ] {
            if has != needs {
                let (wanted, found) = (pipe_name(wanted), pipe_name(found));
                let problem = if needs { "missing" } else { "unexpected" };
                out.span(
                    row.start_line,
                    span,
                    format!("expected {wanted}, found {found}, {problem} {name} pipe"),
                );
            }
        }
    }
}

pub(super) fn md056(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (id, _) in page.tree.of(&[Kind::Table]) {
        let mut wanted = None;
        for (row_id, row) in page.tree.below(id) {
            if !ROWS.contains(&row.kind) {
                continue;
            }
            let cells = cells(page, row_id);
            let found = cells.len();
            let wanted = *wanted.get_or_insert(found);
            let end = page.end_column(row);
            let (start, problem) = match cells.get(wanted) {
                Some((_, extra)) => (page.column(extra), "the rest is not shown"),
                None if found < wanted => (end.saturating_sub(1), "the rest stays empty"),
                None => continue,
            };
            out.span(
                row.end_line,
                start..end,
                format!("expected {wanted}, found {found}, {problem}"),
            );
        }
    }
}

pub(super) fn md058(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    for (_, table) in page.tree.of(&[Kind::Table]) {
        if !page.is_blank(table.start_line.saturating_sub(1)) {
            out.line(table.start_line, "expected a blank line above");
        }
        if !page.is_blank(table.end_line.saturating_add(1)) {
            out.line(table.end_line, "expected a blank line below");
        }
    }
}

struct Misplaced {
    line: usize,
    column: usize,
    about: &'static str,
}

fn not_aligned(page: &Page<'_>, rows: &[(usize, &Token)], about: &'static str) -> Vec<Misplaced> {
    let pipes = |(id, row): &(usize, &Token)| -> Vec<(usize, usize)> {
        let line = page.line(row.start_line);
        page.tree
            .below(*id)
            .filter(|(_, pipe)| pipe.kind == Kind::TableCellDivider)
            .map(|(_, pipe)| {
                let column = page.column(pipe);
                let before = line.get(..column).unwrap_or_default();
                (column, string_width(before))
            })
            .collect()
    };
    let Some((head, rows)) = rows.split_first() else {
        return Vec::new();
    };
    let head = pipes(head);
    let mut misplaced = Vec::new();
    for row in rows {
        let mut wanted: Vec<usize> = head.iter().map(|(_, width)| *width).collect();
        wanted.sort_unstable();
        wanted.dedup();
        for (column, width) in pipes(row) {
            if wanted.is_empty() {
                break;
            }
            if let Ok(at) = wanted.binary_search(&width) {
                _ = wanted.remove(at);
            } else {
                misplaced.push(Misplaced {
                    line: row.1.start_line,
                    column,
                    about,
                });
            }
        }
    }
    misplaced
}

#[derive(Default)]
struct Spaced {
    compact: Vec<Misplaced>,
    tight: Vec<Misplaced>,
}

impl Spaced {
    fn check(&mut self, page: &Page<'_>, id: usize, row: &Token) {
        let kinds = [Kind::TableCellDivider, Kind::TableContent, Kind::Whitespace];
        let parts: Vec<&Token> = page
            .tree
            .below(id)
            .map(|(_, part)| part)
            .filter(|part| kinds.contains(&part.kind))
            .collect();
        for (at, pipe) in parts.iter().enumerate() {
            if pipe.kind != Kind::TableCellDivider {
                continue;
            }
            let (line, column) = (row.start_line, page.column(pipe));
            let mut add = |space: &Token, [missing, extra, any]: [&'static str; 3]| {
                let at = |about| Misplaced {
                    line,
                    column,
                    about,
                };
                if space.kind == Kind::Whitespace {
                    if page.tree.text(space).chars().count() != 1 {
                        self.compact.push(at(extra));
                    }
                    self.tight.push(at(any));
                } else {
                    self.compact.push(at(missing));
                }
            };
            let before = at.checked_sub(1).and_then(|at| parts.get(at));
            if let Some(before) = before {
                add(
                    before,
                    [
                        "no space left of the pipe for style `compact`",
                        "more than one space left of the pipe for style `compact`",
                        "a space left of the pipe for style `tight`",
                    ],
                );
            }
            let after = parts.get(at.saturating_add(1));
            if let Some(after) = after
                && (after.kind != Kind::Whitespace || after.end != row.end)
            {
                add(
                    after,
                    [
                        "no space right of the pipe for style `compact`",
                        "more than one space right of the pipe for style `compact`",
                        "a space right of the pipe for style `tight`",
                    ],
                );
            }
        }
    }
}

pub(super) fn md060(page: &Page<'_>, options: &ColumnStyle, out: &mut Out<'_>) {
    let allows = |style| options.style == ColumnKind::Any || options.style == style;
    let is_aligned_allowed = allows(ColumnKind::Aligned);
    for (id, _) in page.tree.of(&[Kind::Table]) {
        let rows: Vec<(usize, &Token)> = page
            .tree
            .below(id)
            .filter(|(_, row)| ROWS.contains(&row.kind))
            .collect();
        let aligned = is_aligned_allowed.then(|| {
            let about = "the pipe is not below the one in the header for style `aligned`";
            not_aligned(page, &rows, about)
        });
        if aligned.as_ref().is_some_and(Vec::is_empty) {
            continue;
        }
        let mut spaced = Spaced::default();
        if options.aligned_delimiter {
            let about = "the pipe is not below the one in the header for `aligned_delimiter`";
            let head = rows.get(..2).unwrap_or(&rows);
            spaced.compact = not_aligned(page, head, about);
            spaced.tight = not_aligned(page, head, about);
        }
        for (row_id, row) in &rows {
            spaced.check(page, *row_id, row);
        }
        let candidates = [
            aligned,
            allows(ColumnKind::Compact).then_some(spaced.compact),
            allows(ColumnKind::Tight).then_some(spaced.tight),
        ];
        let fewest = candidates.into_iter().flatten().min_by_key(Vec::len);
        for pipe in fewest.unwrap_or_default() {
            out.span(
                pipe.line,
                pipe.column..pipe.column.saturating_add(1),
                pipe.about,
            );
        }
    }
}
