use super::options::{EmphasisHeading, EmphasisStyle, MarkerKind, NoOptions};
use super::page::{Page, is_space};
use super::rules::Out;
use super::tokens::{Kind, Token};

fn says_something(page: &Page<'_>, token: &Token) -> bool {
    match token.kind {
        Kind::HtmlText => false,
        Kind::Data => !page.tree.text(token).trim_matches(is_space).is_empty(),
        _ => true,
    }
}

pub(super) fn md036(page: &Page<'_>, options: &EmphasisHeading, out: &mut Out<'_>) {
    for (id, paragraph) in page.tree.with_html(&[Kind::Paragraph]) {
        let is_on_top = paragraph
            .parent
            .and_then(|parent| page.tree.get(parent))
            .is_none_or(|parent| parent.kind == Kind::HtmlFlow && parent.parent.is_none());
        if !is_on_top {
            continue;
        }
        let mut parts = page.tree.children(id);
        let mut parts = parts
            .by_ref()
            .filter(|(_, part)| says_something(page, part));
        let (Some((only, _)), None) = (parts.next(), parts.next()) else {
            continue;
        };
        for (text, token) in page
            .tree
            .path(only, &[&[Kind::EmphasisText, Kind::StrongText]])
        {
            let mut inside = page.tree.children(text).map(|(_, child)| child.kind);
            let is_plain = (inside.next(), inside.next()) == (Some(Kind::Data), None);
            let written = page.tree.text(token);
            if is_plain && !written.ends_with(|c| options.punctuation.contains(c)) {
                out.span(token.start_line, page.on_first_line(token), "");
            }
        }
    }
}

const MARKERS: &[&str] = &["_", "__", "___", "*", "**", "***"];

pub(super) fn md037(page: &Page<'_>, _: &NoOptions, out: &mut Out<'_>) {
    let bare = page
        .tree
        .of(&[Kind::Data])
        .filter(|(_, data)| MARKERS.contains(&page.tree.text(data)));
    let mut bare: Vec<(Option<usize>, &str, &Token)> = bare
        .filter_map(|(_, data)| Some((Some(data.parent?), page.tree.text(data), data)))
        .collect();
    bare.sort_by_key(|(parent, marker, data)| (*parent, *marker, data.start));
    for group in bare.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        let (pairs, _) = group.as_chunks();
        for [(_, _, start), (_, _, end)] in pairs {
            let line = page.line(start.start_line);
            let from = page.end_column(start);
            let inside = line.get(from..).unwrap_or_default();
            let text = inside.trim_start_matches(is_space);
            if !text.is_empty() && text.len() < inside.len() {
                let to = line.len().saturating_sub(text.len());
                out.span(start.start_line, from..to, "");
            }
            let line = page.line(end.start_line);
            let to = page.column(end);
            let inside = line.get(..to).unwrap_or_default();
            let text = inside.trim_end_matches(is_space);
            if !text.is_empty() && text.len() < inside.len() {
                out.span(end.start_line, text.len()..to, "");
            }
        }
    }
}

const fn marker_name(kind: MarkerKind) -> &'static str {
    match kind {
        MarkerKind::Consistent => "consistent",
        MarkerKind::Asterisk => "asterisk",
        MarkerKind::Underscore => "underscore",
    }
}

fn is_in_a_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn check_markers(
    page: &Page<'_>,
    options: &EmphasisStyle,
    out: &mut Out<'_>,
    (emphasis, sequence): (Kind, Kind),
) {
    let mut wanted = options.style;
    for (id, _) in page.tree.of(&[emphasis]) {
        let sequences = page.tree.path(id, &[&[sequence]]);
        let (Some((_, first)), Some((_, last))) = (sequences.first(), sequences.last()) else {
            continue;
        };
        let found = if page.tree.text(first).starts_with('*') {
            MarkerKind::Asterisk
        } else {
            MarkerKind::Underscore
        };
        if wanted == MarkerKind::Consistent {
            wanted = found;
        }
        let before = page
            .line(first.start_line)
            .get(..page.column(first))
            .and_then(|before| before.chars().next_back());
        let after = page
            .line(last.end_line)
            .get(page.end_column(last)..)
            .and_then(|after| after.chars().next());
        let needs_asterisks =
            wanted == MarkerKind::Underscore && (is_in_a_word(before) || is_in_a_word(after));
        if found == wanted || needs_asterisks {
            continue;
        }
        let detail = format!(
            "expected {}, found {}",
            marker_name(wanted),
            marker_name(found)
        );
        for marker in [first, last] {
            out.span(
                marker.start_line,
                page.column(marker)..page.end_column(marker),
                &*detail,
            );
        }
    }
}

pub(super) fn md049(page: &Page<'_>, options: &EmphasisStyle, out: &mut Out<'_>) {
    check_markers(page, options, out, (Kind::Emphasis, Kind::EmphasisSequence));
}

pub(super) fn md050(page: &Page<'_>, options: &EmphasisStyle, out: &mut Out<'_>) {
    check_markers(page, options, out, (Kind::Strong, Kind::StrongSequence));
}
