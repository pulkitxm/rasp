use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use super::tags::{Dialect, Tag, Value};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Words {
    pub(crate) title: bool,
    pub(crate) from: Option<&'static str>,
    pub(crate) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Change {
    Set(&'static str, String),
    Flag(&'static str),
    Rename(String, &'static str),
    Copy(&'static str, &'static str, String),
    Caption(String),
    Extend(&'static str, String),
    Head(Words),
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

fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('&', "&amp;").replace('"', "&quot;"))
}

pub(crate) fn runs_as_code(value: &str, dialect: Dialect) -> bool {
    match dialect {
        Dialect::Svelte => value.contains(['{', '}']),
        Dialect::Template | Dialect::Markdown | Dialect::Angular => ["{{", "{%", "{#", "<%", "<?"]
            .iter()
            .any(|open| value.contains(open)),
        Dialect::Html | Dialect::Vue | Dialect::Astro | Dialect::Jsx => false,
    }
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
    let before = source.get(..at).unwrap_or_default().trim_end();
    let value = if !tag.conditional && at > tag.name_end && before.ends_with('=') {
        "\"\""
    } else {
        ""
    };
    Edit {
        span: at..at,
        text: format!("{value}{}{text}{tail}", gap(source, tag)),
    }
}

fn copied(source: &str, tag: &Tag, from: &str, to: &str) -> Option<String> {
    let attr = tag.attr(from).filter(|_| !tag.conditional)?;
    let name = source.get(attr.name_span.clone())?;
    let value = source.get(attr.name_span.end..attr.span.end)?;
    let whole = source.get(attr.span.clone())?;
    if whole.starts_with('{') {
        return Some(format!("{to}={whole}"));
    }
    if value.is_empty() && attr.value == Value::Dynamic {
        return name
            .strip_suffix(from)
            .map(|bound| format!("{bound}{to}=\"{from}\""));
    }
    let at = name.to_ascii_lowercase().find(from)?;
    Some(format!(
        "{}{to}{}{value}",
        name.get(..at)?,
        name.get(at + from.len()..)?
    ))
}

fn extended(source: &str, tag: &Tag, name: &str, more: &str) -> Option<Edit> {
    let attr = tag
        .attr(name)
        .filter(|attr| matches!(attr.value, Value::Static(_)))?;
    let span = attr.value_span.clone()?;
    let raw = source.get(span.clone())?;
    if raw.starts_with('{') {
        return None;
    }
    let inner = raw.trim_end_matches(['"', '\'']).trim_end();
    let at = span.start + inner.len();
    let more = if raw.contains("&amp;") {
        more.replace('&', "&amp;")
    } else {
        more.to_owned()
    };
    Some(Edit {
        span: at..at,
        text: more,
    })
}

fn only_the_difference(source: &str, span: &Range<usize>, value: &str) -> Option<Edit> {
    let quote = ['"', '\''];
    let was = source.get(span.clone())?;
    let mark = was.chars().next().filter(|mark| quote.contains(mark))?;
    let inside = value.strip_prefix(quote)?.strip_suffix(quote)?;
    if !was.ends_with(mark) || was.contains('&') || value.contains('&') || inside.contains(mark) {
        return None;
    }
    let value = format!("{mark}{inside}{mark}");
    let alike = |old: &mut dyn Iterator<Item = char>, new: &mut dyn Iterator<Item = char>| {
        old.zip(new)
            .take_while(|(old, new)| old == new)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>()
    };
    let start = alike(&mut was.chars(), &mut value.chars());
    let (old, new) = (was.get(start..)?, value.get(start..)?);
    let end = alike(&mut old.chars().rev(), &mut new.chars().rev());
    Some(Edit {
        span: span.start + start..span.end - end,
        text: new.get(..new.len() - end)?.to_owned(),
    })
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl Words {
    pub(crate) fn tag(&self) -> String {
        if self.title {
            format!("<title>{}</title>", escaped(&self.text))
        } else {
            format!(
                "<meta name=\"description\" content=\"{}\">",
                escaped(&self.text).replace('"', "&quot;")
            )
        }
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

fn first_child(source: &str, parent: &Tag, text: &str) -> Option<Edit> {
    if source.get(parent.span.clone())?.ends_with("/>") {
        return None;
    }
    let at = parent.span.end;
    Some(Edit {
        span: at..at,
        text: child_indent(source, parent).map_or_else(
            || text.to_owned(),
            |indent| format!("{}{indent}{text}", newline(source, at)),
        ),
    })
}

fn last_child(source: &str, parent: &Tag, text: &str) -> Option<Edit> {
    let end = parent.close?;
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
            let value = quoted(value);
            match tag.attr(name) {
                None => Some(insert(
                    source,
                    tag,
                    &format!("{}={value}", written_name(name, dialect)),
                )),
                Some(attr) if attr.value == Value::Dynamic => None,
                Some(attr) => Some(match attr.value_span.clone() {
                    Some(span) => only_the_difference(source, &span, &value)
                        .unwrap_or(Edit { span, text: value }),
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
        Change::Rename(from, to) => {
            let span = tag.attr(from)?.name_span.clone();
            let name = source.get(span.clone())?;
            let at = name.to_ascii_lowercase().find(from.as_str())?;
            Some(Edit {
                span: span.start + at..span.start + at + from.len(),
                text: written_name(to, dialect).to_owned(),
            })
        }
        Change::Copy(from, to, _) => {
            copied(source, tag, from, to).map(|text| insert(source, tag, &text))
        }
        Change::Caption(text) => Some(insert(source, tag, &format!("alt={}", quoted(text)))),
        Change::Extend(name, more) => extended(source, tag, name, more),
        Change::Head(words) => last_child(source, tag, &words.tag()),
        Change::First(text) => first_child(source, tag, text),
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

pub(crate) fn in_order<'a>(edits: &[&'a Edit]) -> Vec<&'a Edit> {
    let mut seen: HashSet<(usize, usize, &str)> = HashSet::with_capacity(edits.len());
    let mut ordered: Vec<&Edit> = edits
        .iter()
        .copied()
        .filter(|edit| seen.insert((edit.span.start, edit.span.end, &edit.text)))
        .collect();
    ordered.sort_by_key(|edit| (edit.span.start, edit.span.end));
    ordered
}

pub(crate) fn apply(source: &str, edits: &[&Edit]) -> Option<String> {
    let ordered = in_order(edits);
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

#[derive(Debug, Default)]
pub(crate) struct Taken<'a>(BTreeMap<(usize, usize), &'a Edit>);

impl<'a> Taken<'a> {
    pub(crate) fn has_room_for(&self, edit: &Edit) -> bool {
        let (start, end) = (edit.span.start, edit.span.end);
        self.0
            .range(..(end.max(start + 1), 0))
            .next_back()
            .is_none_or(|((from, to), other)| *other == edit || *to <= start || end <= *from)
    }

    pub(crate) fn add(&mut self, edit: &'a Edit) {
        _ = self.0.insert((edit.span.start, edit.span.end), edit);
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, apply, edit, newline};
    use crate::audit::fix::tags::{Dialect, scan};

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
            ("<img width='' src=a>", "<img width='10' src=a>"),
            ("<img src=a alt=>", "<img src=a alt=\"\" width=\"10\">"),
            ("<img src='a?b='>", "<img src='a?b=' width=\"10\">"),
        ] {
            assert_eq!(change(before, "img", &set), after, "{before}");
        }
        let copy = Change::Copy("title", "alt", "x".to_owned());
        assert_eq!(
            change("<img src=a title='x \"y\"'>", "img", &copy),
            "<img src=a title='x \"y\"' alt='x \"y\"'>",
            "copied as it is written"
        );
        let swap = Change::Extend("href", "&display=swap".to_owned());
        for (before, after) in [
            (
                "<link href=\"a?b\" rel=x>",
                "<link href=\"a?b&display=swap\" rel=x>",
            ),
            ("<link href=a?b>", "<link href=a?b&display=swap>"),
            (
                "<link href='a?b&amp;c'>",
                "<link href='a?b&amp;c&amp;display=swap'>",
            ),
        ] {
            assert_eq!(change(before, "link", &swap), after, "{before}");
        }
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

    fn changed(source: &str, dialect: Dialect, tag: &str, change: &Change) -> Option<String> {
        let tags = scan(source, dialect);
        let tag = tags.iter().find(|found| found.name == tag)?;
        apply(source, &[&edit(source, dialect, tag, change)?])
    }

    #[test]
    fn a_renamed_attribute_stays_bound() {
        let rename = Change::Rename("aria-labeledby".to_owned(), "aria-labelledby");
        for (dialect, source, after) in [
            (
                Dialect::Vue,
                "<p :aria-labeledby=\"id\">",
                "<p :aria-labelledby=\"id\">",
            ),
            (
                Dialect::Vue,
                "<p v-bind:aria-labeledby=\"id\">",
                "<p v-bind:aria-labelledby=\"id\">",
            ),
            (
                Dialect::Angular,
                "<p [attr.aria-labeledby]=\"id\">",
                "<p [attr.aria-labelledby]=\"id\">",
            ),
            (
                Dialect::Svelte,
                "<p aria-labeledby={id}>",
                "<p aria-labelledby={id}>",
            ),
        ] {
            assert_eq!(
                changed(source, dialect, "p", &rename).as_deref(),
                Some(after)
            );
        }
    }

    #[test]
    fn a_short_attribute_is_copied_with_its_name() {
        let copy = Change::Copy("title", "alt", String::new());
        for (dialect, source, after) in [
            (
                Dialect::Svelte,
                "<img {title}>",
                "<img {title} alt={title}>",
            ),
            (Dialect::Astro, "<img {title}>", "<img {title} alt={title}>"),
            (Dialect::Vue, "<img :title>", "<img :title :alt=\"title\">"),
            (
                Dialect::Vue,
                "<img :title=\"x\">",
                "<img :title=\"x\" :alt=\"x\">",
            ),
        ] {
            assert_eq!(
                changed(source, dialect, "img", &copy).as_deref(),
                Some(after)
            );
        }
    }

    #[test]
    fn nothing_is_put_into_a_head_that_has_no_inside() {
        let last = Change::Last("<title>x</title>".to_owned());
        let first = Change::First("<title>x</title>".to_owned());
        let whole = "<head><!-- </head> --></head><header></header>";
        assert_eq!(
            changed(whole, Dialect::Astro, "head", &last).as_deref(),
            Some("<head><!-- </head> --><title>x</title></head><header></header>")
        );
        let open = "<head><meta><body><header></header></body>";
        assert_eq!(
            changed(open, Dialect::Template, "head", &last),
            None,
            "open"
        );
        let closed = "<head /><header></header>";
        assert_eq!(
            changed(closed, Dialect::Astro, "head", &last),
            None,
            "empty"
        );
        assert_eq!(
            changed(closed, Dialect::Astro, "head", &first),
            None,
            "empty"
        );
    }
}
