use std::ops::Range;

use super::markup::{Attr, Dialect, Tag, Value};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Change {
    Set(&'static str, String),
    Flag(&'static str),
    Rename(String, &'static str),
    Remove(&'static str),
    First(String),
    Last(String),
    Before(String),
    After(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) span: Range<usize>,
    pub(crate) text: String,
}

fn quoted(value: &str, dialect: Dialect) -> String {
    let escaped = if dialect == Dialect::Jsx {
        value.replace('"', "&quot;")
    } else {
        value.replace('&', "&amp;").replace('"', "&quot;")
    };
    format!("\"{escaped}\"")
}

fn written_name(name: &'static str, dialect: Dialect) -> &'static str {
    if dialect != Dialect::Jsx {
        return name;
    }
    match name {
        "fetchpriority" => "fetchPriority",
        "crossorigin" => "crossOrigin",
        "charset" => "charSet",
        _ => name,
    }
}

fn gap(source: &str, tag: &Tag) -> String {
    let Some(last) = tag.attrs.last() else {
        return " ".to_owned();
    };
    let before = tag
        .attrs
        .iter()
        .rev()
        .nth(1)
        .map_or(tag.name_end, |attr| attr.span.end);
    source
        .get(before..last.span.start)
        .filter(|gap| gap.contains('\n') && gap.trim().is_empty())
        .map_or_else(|| " ".to_owned(), str::to_owned)
}

fn insert(source: &str, tag: &Tag, text: &str) -> Edit {
    let at = tag.insert_at(source);
    let unquoted = tag
        .attrs
        .last()
        .filter(|attr| {
            source
                .get(attr.span.clone())
                .is_some_and(|text| !text.ends_with(['"', '\'', '}']))
        })
        .is_some_and(|attr| source.get(attr.span.end..attr.span.end + 1) == Some("/"));
    let tail = if unquoted { " " } else { "" };
    Edit {
        span: at..at,
        text: format!("{}{text}{tail}", gap(source, tag)),
    }
}

fn written_again(source: &str, tag: &Tag, attr: &Attr) -> bool {
    source
        .get(attr.span.end..tag.span.end)
        .is_some_and(|rest| rest.to_ascii_lowercase().contains(&attr.name))
}

fn removal(source: &str, attr: &Attr) -> Edit {
    let before = source.get(..attr.span.start).unwrap_or_default();
    let glued = source
        .get(attr.span.end..)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|next| !next.is_whitespace() && !matches!(next, '/' | '>'));
    Edit {
        span: before.trim_end().len()..attr.span.end,
        text: if glued { " " } else { "" }.to_owned(),
    }
}

fn line_indent(source: &str, at: usize) -> &str {
    let start = source
        .get(..at)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |newline| newline + 1);
    let line = source.get(start..at).unwrap_or_default();
    if line.trim().is_empty() { line } else { "" }
}

fn own_line(source: &str, at: usize) -> bool {
    let start = source
        .get(..at)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |newline| newline + 1);
    source
        .get(start..at)
        .is_some_and(|line| line.trim().is_empty())
        && start > 0
}

pub(crate) fn newline(source: &str, at: usize) -> &'static str {
    let (before, after) = source.split_at_checked(at).unwrap_or((source, ""));
    let nearest = before.rfind('\n').map_or_else(
        || after.split_once('\n').map(|(line, _)| line),
        |end| before.get(..end),
    );
    if nearest.is_some_and(|line| line.ends_with('\r')) {
        "\r\n"
    } else {
        "\n"
    }
}

fn child_indent(source: &str, parent: &Tag) -> Option<String> {
    let rest = source.get(parent.span.end..)?;
    let content = rest.trim_start();
    let gap = rest.get(..rest.len() - content.len())?;
    if content.starts_with("</") {
        return None;
    }
    gap.contains('\n')
        .then(|| gap.rsplit('\n').next().unwrap_or_default().to_owned())
}

fn first_child(source: &str, parent: &Tag, text: &str) -> Edit {
    let at = parent.span.end;
    Edit {
        span: at..at,
        text: child_indent(source, parent).map_or_else(
            || text.to_owned(),
            |indent| format!("{}{indent}{text}", newline(source, at)),
        ),
    }
}

fn last_child(source: &str, parent: &Tag, text: &str) -> Option<Edit> {
    let rest = source.get(parent.span.end..)?;
    let close = format!("</{}", parent.name);
    let lower = rest.to_ascii_lowercase();
    let end = parent.span.end + lower.find(&close.to_ascii_lowercase())?;
    let before = source.get(..end)?;
    let at = if own_line(source, end) {
        before.trim_end().len()
    } else {
        end
    };
    let text = child_indent(source, parent)
        .filter(|_| own_line(source, end))
        .map_or_else(
            || text.to_owned(),
            |indent| format!("{}{indent}{text}", newline(source, at)),
        );
    Some(Edit { span: at..at, text })
}

pub(crate) fn edit(source: &str, dialect: Dialect, tag: &Tag, change: &Change) -> Option<Edit> {
    match change {
        Change::Set(name, value) => {
            let value = quoted(value, dialect);
            match tag.attr(name) {
                None => Some(insert(
                    source,
                    tag,
                    &format!("{}={value}", written_name(name, dialect)),
                )),
                Some(attr) if attr.value == Value::Dynamic => None,
                Some(attr) => Some(match attr.value_span.clone() {
                    Some(span) => Edit { span, text: value },
                    None => Edit {
                        span: attr.span.end..attr.span.end,
                        text: format!("={value}"),
                    },
                }),
            }
        }
        Change::Flag(name) => tag
            .attr(name)
            .is_none()
            .then(|| insert(source, tag, written_name(name, dialect))),
        Change::Rename(from, to) => tag.attr(from).map(|attr| Edit {
            span: attr.name_span.clone(),
            text: written_name(to, dialect).to_owned(),
        }),
        Change::Remove(name) => tag
            .attr(name)
            .filter(|attr| !written_again(source, tag, attr))
            .map(|attr| removal(source, attr)),
        Change::First(text) => Some(first_child(source, tag, text)),
        Change::Last(text) => last_child(source, tag, text),
        Change::Before(text) => {
            let at = tag.span.start;
            let indent = line_indent(source, at);
            let text = if own_line(source, at) || at == 0 {
                format!("{text}{}{indent}", newline(source, at))
            } else {
                text.clone()
            };
            Some(Edit { span: at..at, text })
        }
        Change::After(text) => {
            let at = tag.span.end;
            let start = tag.span.start;
            let text = if own_line(source, start) {
                format!(
                    "{}{}{text}",
                    newline(source, at),
                    line_indent(source, start)
                )
            } else {
                text.clone()
            };
            Some(Edit { span: at..at, text })
        }
    }
}

pub(crate) fn apply(source: &str, edits: &[&Edit]) -> Option<String> {
    let mut ordered: Vec<&Edit> = Vec::new();
    for edit in edits {
        if !ordered.contains(edit) {
            ordered.push(edit);
        }
    }
    ordered.sort_by_key(|edit| (edit.span.start, edit.span.end));
    let mut out = String::with_capacity(source.len() + 64);
    let mut from = 0;
    for edit in ordered {
        out.push_str(source.get(from..edit.span.start)?);
        out.push_str(&edit.text);
        from = edit.span.end;
    }
    out.push_str(source.get(from..)?);
    Some(out)
}

pub(crate) fn overlaps(one: &Edit, other: &Edit) -> bool {
    one != other && one.span.start.max(other.span.start) < one.span.end.min(other.span.end)
}

#[cfg(test)]
mod tests {
    use super::{Change, apply, edit, newline};
    use crate::audit::markup::{Dialect, scan};

    fn change(source: &str, tag: &str, change: &Change) -> String {
        let tags = scan(source, Dialect::Html);
        let tag = tags.iter().find(|found| found.name == tag).unwrap();
        let edit = edit(source, Dialect::Html, tag, change).unwrap();
        apply(source, &[&edit]).unwrap()
    }

    #[test]
    fn attributes_follow_the_way_the_tag_is_written() {
        let set = Change::Set("width", "10".to_owned());
        for (before, after) in [
            ("<img>", "<img width=\"10\">"),
            ("<img src=a.png>", "<img src=a.png width=\"10\">"),
            ("<img src=\"a.png\"/>", "<img src=\"a.png\" width=\"10\"/>"),
            ("<img src=a.png />", "<img src=a.png width=\"10\" />"),
            (
                "<img src=\"a.png\" />",
                "<img src=\"a.png\" width=\"10\" />",
            ),
            (
                "<img\n  src=\"a.png\"\n  alt=\"\"\n>",
                "<img\n  src=\"a.png\"\n  alt=\"\"\n  width=\"10\"\n>",
            ),
            ("<img width src=a>", "<img width=\"10\" src=a>"),
            ("<img width='' src=a>", "<img width=\"10\" src=a>"),
        ] {
            assert_eq!(change(before, "img", &set), after, "{before}");
        }
        assert_eq!(
            change("<p id=a  role='x'>", "p", &Change::Remove("role")),
            "<p id=a>"
        );
        assert_eq!(
            change("<p hidden id='a'class='x'>", "p", &Change::Remove("id")),
            "<p hidden class='x'>",
            "glued"
        );
        let twice = "<p role=a role=b>";
        let tags = scan(twice, Dialect::Html);
        assert_eq!(
            edit(twice, Dialect::Html, &tags[0], &Change::Remove("role")),
            None,
            "the second one would take over"
        );
        assert_eq!(newline("a\r\nb\nc\n", 4), "\r\n", "nearest line");
        assert_eq!(newline("a\r\nb\nc\n", 6), "\n", "nearest line");
        assert_eq!(
            change(
                "<p aria-labeledby=\"x\">",
                "p",
                &Change::Rename("aria-labeledby".to_owned(), "aria-labelledby")
            ),
            "<p aria-labelledby=\"x\">"
        );
    }

    #[test]
    fn children_go_on_their_own_line_when_the_others_do() {
        let first = Change::First("<meta charset=\"utf-8\">".to_owned());
        assert_eq!(
            change("<head>\n  <title>x</title>\n</head>", "head", &first),
            "<head>\n  <meta charset=\"utf-8\">\n  <title>x</title>\n</head>"
        );
        assert_eq!(
            change("<head><title>x</title></head>", "head", &first),
            "<head><meta charset=\"utf-8\"><title>x</title></head>"
        );
        let last = Change::Last("<link>".to_owned());
        assert_eq!(
            change("<head>\n  <title>x</title>\n</head>", "head", &last),
            "<head>\n  <title>x</title>\n  <link>\n</head>"
        );
        assert_eq!(
            change(
                "<html><head></head>",
                "html",
                &Change::Before("<!doctype html>".to_owned())
            ),
            "<!doctype html>\n<html><head></head>"
        );
    }
}
