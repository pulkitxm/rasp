use oxc_formatter_core::{
    DispatchRequest, InputKind, arena_cow_str,
    builders::{
        FormatOnce, dedent_to_root, embedded_root, empty_line, exact_line_breaks, group,
        hard_line_break, if_group_breaks, if_group_fits_on_line, indent, literal_line_break,
        mark_as_root, prefix_align, soft_line_break, soft_line_break_or_space, space_align, text,
        token,
    },
    dispatch_ir, format_args,
    spec::{is_suppression_marker, parse_front_matter},
    text_width, write, write_front_matter,
};

use crate::{
    options::ProseWrap,
    print::{
        MarkdownFormatter, ends_in_closing_hashes, fence_run, format_with, max_run,
        write_code_lines, write_indented_lines, write_lines,
    },
};

use super::{
    ast::{Align, Kind, Node},
    chars::trim_end,
    markers::holds_marker,
    path::Path,
    phrasing::{Phrasing, Piece, print_label, print_title, print_url},
    preprocess::{item_marker, slice},
};

pub const JSX_ROOT: &str = "rasp-mdx-root";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MdxCode {
    Jsx,
    CheckedJsx,
    CheckedEsm,
    Esm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Markup {
    #[default]
    Formatted,
    Checked,
    AsWritten,
}

type Fmt<'b, 'a> = MarkdownFormatter<'b, 'a>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ignore {
    Next,
    Start,
    End,
}

fn ignore_comment(node: &Node) -> Option<Ignore> {
    let comment = match &node.kind {
        Kind::Html(value) => value.strip_prefix("<!--")?.strip_suffix("-->")?.trim(),
        Kind::EsComment(value) => value,
        Kind::Paragraph if node.children.len() == 1 => match &node.children[0].kind {
            Kind::EsComment(value) => value,
            _ => return None,
        },
        _ => return None,
    };
    if is_suppression_marker(comment) {
        return Some(Ignore::Next);
    }
    let (comment, edge) = comment.rsplit_once('-')?;
    match edge {
        "start" if is_suppression_marker(comment) => Some(Ignore::Start),
        "end" if is_suppression_marker(comment) => Some(Ignore::End),
        _ => None,
    }
}

pub fn ignores_next(node: &Node) -> bool {
    ignore_comment(node) == Some(Ignore::Next)
}

fn source<'a>(f: &Fmt<'_, 'a>) -> &'a str {
    f.context().source_text().as_str()
}

fn arena<'a>(value: &str, f: &Fmt<'_, 'a>) -> &'a str {
    f.allocator().alloc_str(value)
}

fn is_loose(item: &Node) -> bool {
    matches!(item.kind, Kind::ListItem { spread: true, .. })
}

fn blank_between(path: &Path<'_>, previous: &Node, parent: &Node) -> bool {
    let node = path.node;
    let gap = node.position.start.line.saturating_sub(previous.position.end.line);
    let in_item = matches!(parent.kind, Kind::ListItem { .. });
    if is_loose(previous)
        || (node.is_list()
            && in_item
            && matches!(previous.kind, Kind::Code { .. } | Kind::Paragraph)
            && gap > 1)
    {
        return true;
    }
    let adjacent = gap == 1;
    let html = |node: &Node| matches!(node.kind, Kind::Html(_));
    let same = matches!(
        (&previous.kind, &node.kind),
        (Kind::ListItem { .. }, Kind::ListItem { .. })
            | (Kind::Definition { .. }, Kind::Definition { .. })
    );
    !(same
        || (in_item && (node.is_list() || !is_loose(parent)))
        || ignore_comment(previous) == Some(Ignore::Next)
        || (html(node) && html(previous) && adjacent)
        || (html(node) && in_item && previous.kind == Kind::Paragraph && adjacent))
}

fn write_gap(blank: bool, f: &mut Fmt<'_, '_>) {
    if blank {
        write!(f, empty_line());
    } else {
        write!(f, hard_line_break());
    }
}

fn write_children<'a>(
    path: &Path<'_>,
    f: &mut Fmt<'_, 'a>,
    write_child: &dyn Fn(&Path<'_>, &mut Fmt<'_, 'a>),
) {
    for child in path.children() {
        if let Some(previous) = child.previous() {
            let blank = blank_between(&child, previous, path.node);
            write_gap(blank, f);
        }
        write_child(&child, f);
    }
}

pub fn write_root(root: &Node, f: &mut Fmt<'_, '_>) {
    let path = Path::root(root);
    let children = &root.children;
    let mut index = 0;
    let mut ends = (0..children.len())
        .filter(|&at| ignore_comment(&children[at]) == Some(Ignore::End))
        .peekable();
    while index < children.len() {
        let child = path.child(index);
        if let Some(previous) = child.previous() {
            let blank = blank_between(&child, previous, root);
            write_gap(blank, f);
        }
        let end = (ignore_comment(child.node) == Some(Ignore::Start))
            .then(|| {
                while ends.next_if(|&end| end <= index).is_some() {}
                ends.peek().copied()
            })
            .flatten();
        if let Some(end) = end {
            let kept = source(f)
                .get(child.node.position.start.offset..children[end].position.end.offset)
                .unwrap_or_default();
            write!(f, text(kept));
            index = end + 1;
            continue;
        }
        write_block(&child, f);
        index += 1;
    }
}

fn holds_markers(source: &str, paragraph: &Node) -> bool {
    slice(source, paragraph.position).is_ok_and(holds_marker)
}

fn phrasing(path: &Path<'_>, f: &Fmt<'_, '_>) -> Vec<Piece> {
    let mut options = *f.options();
    let keeps_lines = path.node.kind == Kind::Paragraph && holds_markers(source(f), path.node);
    if keeps_lines {
        options.prose_wrap = ProseWrap::Preserve;
    }
    let mut phrasing =
        Phrasing { source: source(f), options, keeps_lines, pieces: Vec::new(), failure: None };
    phrasing.children(path);
    if let Some(reason) = phrasing.failure {
        f.context().fail(reason);
    }
    phrasing.pieces
}

fn write_piece(piece: &Piece, f: &mut Fmt<'_, '_>) {
    match piece {
        Piece::Text(value) => {
            let value = arena(value, f);
            if !value.is_empty() {
                write!(f, text(value));
            }
        }
        Piece::Line => write!(f, soft_line_break_or_space()),
        Piece::SoftLine => write!(f, soft_line_break()),
        Piece::HardLine | Piece::Break => write!(f, hard_line_break()),
        Piece::Verbatim => write!(f, dedent_to_root(&hard_line_break())),
        Piece::Literal => write!(f, mark_as_root(&literal_line_break())),
    }
}

const fn is_separator(piece: &Piece) -> bool {
    matches!(piece, Piece::Line | Piece::SoftLine | Piece::HardLine)
}

fn write_fill(pieces: &[Piece], f: &mut Fmt<'_, '_>) {
    if !pieces.iter().any(is_separator) {
        for piece in pieces {
            write_piece(piece, f);
        }
        return;
    }
    let mut fill = f.fill();
    let mut separator = &Piece::Line;
    for run in pieces.split_inclusive(is_separator) {
        let (content, next) = match run.split_last() {
            Some((last, content)) if is_separator(last) => (content, last),
            _ => (run, separator),
        };
        fill.entry(
            &format_with(|f| write_piece(separator, f)),
            &format_with(|f| {
                for piece in content {
                    write_piece(piece, f);
                }
            }),
        );
        separator = next;
    }
    if pieces.last().is_some_and(is_separator) {
        fill.entry(&format_with(|f| write_piece(separator, f)), &format_with(|_| {}));
    }
    fill.finish();
}

fn write_raw<'a>(value: &'a str, path: &Path<'_>, f: &mut Fmt<'_, 'a>) {
    if path.parent.is_some_and(|parent| parent.node.kind == Kind::Root) {
        write!(f, text(value));
        return;
    }
    for (index, line) in value.split('\n').enumerate() {
        if index > 0 {
            write!(f, mark_as_root(&literal_line_break()));
        }
        if !line.is_empty() {
            write!(f, text(line));
        }
    }
}

fn write_jsx(value: &str, path: &Path<'_>, f: &mut Fmt<'_, '_>) {
    let code = match f.context().markup() {
        Markup::Formatted => Some(MdxCode::Jsx),
        Markup::Checked => Some(MdxCode::CheckedJsx),
        Markup::AsWritten => None,
    };
    let code = code.filter(|_| {
        !value.contains(JSX_ROOT)
            && !numbers_items_behind_tabs(value)
            && !is_directly_below_a_container(path)
    });
    let source = format!("<{JSX_ROOT}>{value}</{JSX_ROOT}>");
    write_code_or_raw(outside_list(value, path.previous()), &source, code, path, f);
}

fn outside_list<'v>(value: &'v str, previous: Option<&Node>) -> &'v str {
    let Some(Kind::List { ordered, .. }) = previous.map(|node| &node.kind) else { return value };
    let item_indent = if *ordered { 3 } else { 2 };
    let unindented = value.trim_start_matches(' ');
    if value.len() - unindented.len() >= item_indent { unindented } else { value }
}

fn is_directly_below_a_container(path: &Path<'_>) -> bool {
    path.previous().zip(path.parent).is_some_and(|(previous, parent)| {
        (previous.is_list() || previous.kind == Kind::Blockquote)
            && !blank_between(path, previous, parent.node)
    })
}

fn numbers_items_behind_tabs(value: &str) -> bool {
    value.contains('\t')
        && value.lines().any(|line| {
            let item = line.trim_start_matches([' ', '\t']);
            let behind = item.trim_start_matches(|c: char| c.is_ascii_digit());
            line[..line.len() - item.len()].contains('\t')
                && behind.len() < item.len()
                && behind.starts_with(". ")
        })
}

fn write_code_or_raw(
    value: &str,
    source: &str,
    code: Option<MdxCode>,
    path: &Path<'_>,
    f: &mut Fmt<'_, '_>,
) {
    let source = arena(source, f);
    let code = code.filter(|_| f.session().formats_embedded_languages());
    let embedded = code.and_then(|code| {
        dispatch_ir(
            f,
            DispatchRequest {
                language: "jsx",
                text: source,
                input_kind: InputKind::Fragment,
                parent_context: Some(&code),
                preformatted: None,
                host_language: false,
            },
        )
    });
    if let Some(ir) = embedded {
        f.write_elements(ir);
    } else {
        let raw = arena(trim_end(value), f);
        write_raw(raw, path, f);
    }
}

fn write_block(path: &Path<'_>, f: &mut Fmt<'_, '_>) {
    let node = path.node;
    let ignored = path.previous().is_some_and(ignores_next);
    if ignored {
        match slice(source(f), node.position) {
            Ok(raw) => write!(f, text(raw)),
            Err(reason) => f.context().fail(reason),
        }
        return;
    }
    match &node.kind {
        Kind::Paragraph => write_fill(&phrasing(path, f), f),
        Kind::Heading(depth) => {
            write!(f, token(&"######"[..*depth]));
            let pieces = phrasing(path, f);
            if !pieces.is_empty() {
                write!(f, token(" "));
                write_fill(&pieces, f);
                if let [first, .., last] | [first @ last] = node.children.as_slice() {
                    let content = first.position.start.offset..last.position.end.offset;
                    if source(f).get(content).is_some_and(ends_in_closing_hashes) {
                        write!(f, token(" #"));
                    }
                }
            }
        }
        Kind::ThematicBreak => {
            let list = path.ancestors().find(|ancestor| ancestor.node.is_list());
            let first =
                path.index == 0 && path.parent.is_some_and(|parent| parent.node.kind == Kind::Root);
            let stars = list.map_or(first, |list| list.same_list_index() % 2 == 0);
            write!(f, token(if stars { "***" } else { "---" }));
        }
        Kind::Blockquote => {
            if node.children.is_empty() {
                write!(f, token(">"));
                return;
            }
            let body = format_with(|f| write_children(path, f, &write_block));
            write!(f, [token("> "), prefix_align(&"> ", &mark_as_root(&body))]);
        }
        Kind::List { .. } => write_list(path, f),
        Kind::Code { .. } => write_code(path, f),
        Kind::Html(value) => {
            let last =
                path.is_last() && path.parent.is_some_and(|parent| parent.node.kind == Kind::Root);
            let value = arena(if last { trim_end(value) } else { value }, f);
            if value.starts_with("<!--") && value.ends_with("-->") {
                write_indented_lines(value, f);
            } else {
                write_raw(value, path, f);
            }
        }
        Kind::Jsx(value) => write_jsx(value, path, f),
        Kind::Expression(value) => {
            let value = arena(value, f);
            write_raw(value, path, f);
        }
        Kind::Import(value) | Kind::Export(value) => {
            let code = match f.context().markup() {
                Markup::Formatted => MdxCode::Esm,
                Markup::Checked | Markup::AsWritten => MdxCode::CheckedEsm,
            };
            write_code_or_raw(value, value, Some(code), path, f);
        }
        Kind::FrontMatter => {
            let raw = slice(source(f), node.position).unwrap_or_default();
            if let Some(front_matter) = parse_front_matter(raw) {
                write_front_matter(&front_matter, &["yaml", "toml"], f);
            }
        }
        Kind::Math(value) => {
            write!(f, [token("$$"), hard_line_break()]);
            if !value.is_empty() {
                let value = arena(value, f);
                write_indented_lines(value, f);
                write!(f, exact_line_breaks(1));
            }
            write!(f, token("$$"));
        }
        Kind::Definition { label, url, title } => {
            let label = arena(&print_label(label), f);
            let url = arena(&print_url(url, true), f);
            let title = title.as_ref().filter(|title| !title.is_empty()).map(|title| {
                let title = print_title(title, *f.options());
                arena(&title, f)
            });
            let always = f.options().prose_wrap == ProseWrap::Always;
            let gap = format_with(|f| {
                if always {
                    write!(f, soft_line_break_or_space());
                } else {
                    write!(f, token(" "));
                }
            });
            let body = format_with(|f| {
                write!(f, [gap, text(url)]);
                if let Some(title) = title {
                    write!(f, [gap, text(title)]);
                }
            });
            write!(f, group(&format_args!(text(label), token(":"), indent(&body))));
        }
        Kind::FootnoteDefinition(label) => write_footnote(path, label, f),
        Kind::Table(align) => write_table(path, align, f),
        Kind::Liquid(value) => {
            let value = arena(value, f);
            write_indented_lines(value, f);
        }
        _ => f.context().fail("a line of text stands where a block should"),
    }
}

fn write_footnote(path: &Path<'_>, label: &str, f: &mut Fmt<'_, '_>) {
    let label = arena(&format!("[^{label}]:"), f);
    write!(f, text(label));
    let children = &path.node.children;
    if children.is_empty() {
        return;
    }
    let single_line = |node: &Node| node.position.start.line == node.position.end.line;
    let on_label_line = matches!(children.as_slice(), [only] if only.kind == Kind::Paragraph
    && match f.options().prose_wrap {
        ProseWrap::Never => true,
        ProseWrap::Preserve => single_line(only),
        ProseWrap::Always => false,
    });
    if on_label_line {
        write!(f, token(" "));
        write_children(path, f, &write_block);
        return;
    }
    let body = format_with(|f| {
        write_children(path, f, &|child, f| {
            if child.index == 0 {
                let first = format_with(|f| write_block(child, f));
                write!(f, group(&format_args!(soft_line_break_or_space(), first)));
            } else {
                write_block(child, f);
            }
        });
    });
    write!(f, space_align(4, &mark_as_root(&body)));
}

fn write_code<'a>(path: &Path<'_>, f: &mut Fmt<'_, 'a>) {
    let node = path.node;
    let Kind::Code { lang, meta, value, indented } = &node.kind else { return };
    let is_top_level = path.parent.is_some_and(|parent| parent.node.kind == Kind::Root);
    if *indented {
        let raw = slice(source(f), node.position).unwrap_or_default();
        if is_top_level && value.contains('`') && raw.contains('\t') {
            write!(f, text(raw.trim_start_matches('\n')));
            return;
        }
        let value = arena(value, f);
        let body = format_with(|f| {
            write!(f, token("    "));
            write_code_lines(value, f);
        });
        write!(f, space_align(4, &body));
        return;
    }
    let ends_source = node.position.end.offset == source(f).len();
    let value = match value.strip_suffix('\n') {
        Some(trimmed) if ends_source => trimmed,
        _ => value,
    };
    let value = arena(value, f);
    let info = [lang, meta];
    let backtick = info.iter().any(|part| part.as_ref().is_some_and(|part| part.contains('`')));
    let marker = if backtick || f.context().in_js_template() { b'~' } else { b'`' };
    let embedded = lang
        .as_ref()
        .and_then(|lang| crate::print::format_embedded(lang, meta.as_deref(), value, marker, f));
    let (embedded, value) = match embedded {
        Some(_) if value.trim().is_empty() => (None, value),
        embedded => (embedded, value),
    };
    let run = embedded.as_ref().map_or_else(|| max_run(value, marker), |embedded| embedded.1);
    let fence = arena_cow_str(&fence_run(marker, (run + 1).max(3)), f);
    let info: Vec<&str> = info.into_iter().flatten().map(String::as_str).collect();
    let open = arena(&format!("{fence}{}", info.join(" ")), f);
    let fenced = FormatOnce::new(|f: &mut Fmt<'_, 'a>| {
        write!(f, [text(open), hard_line_break()]);
        if let Some((ir, _)) = embedded {
            f.write_elements(ir);
            write!(f, [hard_line_break(), text(fence)]);
        } else {
            write_code_lines(value, f);
            write!(f, [exact_line_breaks(1), text(fence)]);
        }
    });
    write!(f, embedded_root(&fenced));
}

fn write_list<'a>(path: &Path<'_>, f: &mut Fmt<'_, 'a>) {
    let node = path.node;
    let Kind::List { ordered, start, aligned, indented_code } = node.kind else { return };
    let alternate = path.same_list_index() % 2 == 1;
    let tab_width = usize::from(f.options().indent_width.value());
    let number_of = |index: usize, f: &Fmt<'_, 'a>| {
        node.children.get(index).map(|item| item_marker(item, source(f)))
    };
    let mut repeats = false;
    if ordered && node.children.len() > 1 {
        let numbers: Result<Vec<u64>, _> = (0..3)
            .filter_map(|index| number_of(index, f))
            .map(|marker| marker.map(|marker| marker.number))
            .collect();
        match numbers {
            Ok(numbers) => {
                repeats = numbers[1] == 1 && (numbers[0] != 0 || numbers.get(2) == Some(&1));
            }
            Err(reason) => f.context().fail(reason),
        }
    }
    write_children(path, f, &|item, f| {
        let mut prefix = if ordered {
            let number = match item.index {
                0 => start,
                _ if repeats => 1,
                index => start + index as u64,
            };
            format!("{number}{} ", if alternate { ')' } else { '.' })
        } else {
            (if alternate { "* " } else { "- " }).to_string()
        };
        if ordered && (aligned || indented_code) && tab_width > 0 {
            let extra = prefix.len().next_multiple_of(tab_width) - prefix.len();
            if extra < 4 {
                prefix.push_str(&"   "[..extra]);
            }
        }
        let checkbox = match item.node.kind {
            Kind::ListItem { checked: Some(true), .. } => "[x] ",
            Kind::ListItem { checked: Some(false), .. } => "[ ] ",
            _ => "",
        };
        if item.node.children.is_empty() {
            let marker = arena(format!("{prefix}{checkbox}").trim_end(), f);
            write!(f, text(marker));
            return;
        }
        let prefix = arena(&prefix, f);
        write!(f, text(prefix));
        let body = format_with(|f| write_item(item, checkbox, prefix.len(), tab_width, f));
        let children = &item.node.children;
        let hanging_comment = children.len() == 2
            && matches!(children[1].kind, Kind::Html(_))
            && children[0].position.start.column != children[1].position.start.column;
        if hanging_comment {
            write!(f, body);
        } else {
            write!(f, space_align(prefix.len(), &mark_as_root(&body)));
        }
    });
}

fn write_item(
    path: &Path<'_>,
    checkbox: &'static str,
    prefix: usize,
    tab_width: usize,
    f: &mut Fmt<'_, '_>,
) {
    write!(f, token(checkbox));
    let alignment = tab_width.saturating_sub(prefix).min(3);
    write_children(path, f, &|child, f| {
        let body = format_with(|f| write_block(child, f));
        if child.index == 0 && !child.node.is_list() {
            write!(f, space_align(checkbox.len(), &body));
        } else if child.node.is_indented_code() {
            write!(f, body);
        } else {
            write!(f, [token(&"   "[..alignment]), space_align(alignment, &body)]);
        }
    });
}

struct Cell<'a> {
    text: &'a str,
    width: usize,
}

fn cell_text(path: &Path<'_>, f: &Fmt<'_, '_>) -> String {
    let mut out = String::new();
    for piece in phrasing(path, f) {
        match piece {
            Piece::Text(value) => out.push_str(&value),
            Piece::SoftLine => {}
            _ => out.push(' '),
        }
    }
    out
}

fn write_table<'a>(path: &Path<'_>, align: &[Option<Align>], f: &mut Fmt<'_, 'a>) {
    let mut widths: Vec<usize> = Vec::new();
    let rows: Vec<Vec<Cell<'a>>> = path
        .children()
        .map(|row| {
            row.children()
                .map(|cell| {
                    let text = arena(&cell_text(&cell, f), f);
                    let width = text_width(text, f.options().indent_width) as usize;
                    if widths.len() <= cell.index {
                        widths.push(3);
                    }
                    widths[cell.index] = widths[cell.index].max(width);
                    Cell { text, width }
                })
                .collect()
        })
        .collect();
    let side = |column: usize| align.get(column).copied().flatten();
    let row_line = |cells: &[Cell<'a>], compact: bool| {
        let cells: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(column, cell)| {
                let spaces = if compact { 0 } else { widths[column] - cell.width };
                let before = match side(column) {
                    Some(Align::Right) => spaces,
                    Some(Align::Center) => spaces / 2,
                    _ => 0,
                };
                format!("{}{}{}", " ".repeat(before), cell.text, " ".repeat(spaces - before))
            })
            .collect();
        format!("| {} |", cells.join(" | "))
    };
    let delimiter = |compact: bool| {
        let cells: Vec<String> = widths
            .iter()
            .enumerate()
            .map(|(column, width)| {
                let side = side(column);
                let first =
                    if matches!(side, Some(Align::Center | Align::Left)) { ':' } else { '-' };
                let last =
                    if matches!(side, Some(Align::Center | Align::Right)) { ':' } else { '-' };
                format!("{first}{}{last}", "-".repeat(if compact { 1 } else { width - 2 }))
            })
            .collect();
        format!("| {} |", cells.join(" | "))
    };
    let lines = |compact: bool, f: &Fmt<'_, 'a>| -> Vec<&'a str> {
        let mut lines = vec![arena(&row_line(&rows[0], compact), f), arena(&delimiter(compact), f)];
        lines.extend(rows[1..].iter().map(|row| arena(&row_line(row, compact), f)));
        lines
    };
    let aligned = lines(false, f);
    if f.options().prose_wrap != ProseWrap::Never {
        write_lines(aligned, hard_line_break(), f);
        return;
    }
    let compact = lines(true, f);
    let separator = hard_line_break().without_expand_parent();
    write!(
        f,
        group(&format_args!(
            if_group_breaks(&format_with(|f| write_lines(compact.iter().copied(), separator, f))),
            if_group_fits_on_line(&format_with(|f| write_lines(
                aligned.iter().copied(),
                separator,
                f
            ))),
        ))
    );
}
