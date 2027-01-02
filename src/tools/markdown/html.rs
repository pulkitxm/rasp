use super::options::InlineHtml;
use super::page::{Page, is_space};
use super::rules::Out;
use super::tokens::{Kind, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Tag<'a> {
    pub(super) name: &'a str,
    pub(super) is_end: bool,
}

pub(super) fn tag<'a>(page: &Page<'a>, token: &Token) -> Option<Tag<'a>> {
    (token.kind == Kind::HtmlText)
        .then(|| read_tag(page.tree.text(token)))
        .flatten()
}

fn read_tag(text: &str) -> Option<Tag<'_>> {
    let text = text.strip_prefix('<')?;
    let first = text.chars().next().filter(|c| !matches!(c, '!' | '>'))?;
    let rest = text.get(first.len_utf8()..)?;
    let end = rest
        .find(|c| matches!(c, '/' | '>') || is_space(c))
        .unwrap_or(rest.len());
    let name = text.get(..first.len_utf8().saturating_add(end))?;
    Some(name.strip_prefix('/').map_or(
        Tag {
            name,
            is_end: false,
        },
        |name| Tag { name, is_end: true },
    ))
}

pub(super) fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.match_indices(is_space).find_map(|(at, space)| {
        let rest = tag.get(at.saturating_add(space.len())..)?;
        let is_it = rest.get(..name.len())?.eq_ignore_ascii_case(name);
        let value = rest
            .get(name.len()..)
            .filter(|_| is_it)?
            .trim_start_matches(is_space)
            .strip_prefix('=')?
            .trim_start_matches(is_space);
        let value = value.strip_prefix(['\'', '"']).unwrap_or(value);
        let end = value
            .find(|c| matches!(c, '\'' | '"' | '>') || is_space(c))
            .unwrap_or(value.len());
        value.get(..end)
    })
}

pub(super) fn heading_level(page: &Page<'_>, id: usize, token: &Token) -> Option<usize> {
    if token.kind != Kind::HtmlFlow {
        return None;
    }
    let (_, first) = page
        .tree
        .below(id)
        .find(|(_, token)| token.kind == Kind::HtmlText)?;
    match tag(page, first)?.name.as_bytes() {
        [b'h' | b'H', level @ b'1'..=b'6'] => Some(usize::from(level.saturating_sub(b'0'))),
        _ => None,
    }
}

fn holds(names: &[String], name: &str) -> bool {
    let name = name.to_lowercase();
    names.iter().any(|allowed| allowed.to_lowercase() == name)
}

pub(super) fn md033(page: &Page<'_>, options: &InlineHtml, out: &mut Out<'_>) {
    let in_tables = options
        .table_allowed_elements
        .as_ref()
        .unwrap_or(&options.allowed_elements);
    for (id, token) in page.tree.with_html(&[Kind::HtmlText]) {
        let Some(Tag {
            name,
            is_end: false,
        }) = tag(page, token)
        else {
            continue;
        };
        let allowed = if page.tree.above(id, &[Kind::Table]).is_some() {
            in_tables
        } else {
            &options.allowed_elements
        };
        if !holds(allowed, name) {
            out.span(
                token.start_line,
                page.on_first_line(token),
                format!("`<{name}>`"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Tag, attribute, read_tag};

    #[test]
    fn a_tag_has_a_name() {
        for (text, name, is_end) in [
            ("<br>", "br", false),
            ("<br/>", "br", false),
            ("<a href='x'>", "a", false),
            ("</a>", "a", true),
        ] {
            assert_eq!(read_tag(text), Some(Tag { name, is_end }), "{text}");
        }
        assert_eq!(read_tag("<!-- a -->"), None);
    }

    #[test]
    fn an_attribute_has_a_value() {
        for (text, value) in [
            ("<a id=\"x\">", Some("x")),
            ("<a  ID = x>", Some("x")),
            ("<a\nid='x y'>", Some("x")),
            ("<a idle=\"x\">", None),
            ("<a data-id=\"x\">", None),
            ("<a id>", None),
        ] {
            assert_eq!(attribute(text, "id"), value, "{text}");
        }
    }
}
