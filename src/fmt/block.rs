use std::ops::Range;

const TAGS: [&str; 2] = ["script", "style"];

struct Block {
    tag: &'static str,
    in_comment: bool,
    open: Range<usize>,
    body: Range<usize>,
}

pub(super) struct Own<'a> {
    text: &'a str,
    front: Option<Range<usize>>,
    blocks: Vec<Block>,
}

fn starts_with(text: &str, word: &str) -> bool {
    text.get(..word.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(word))
}

fn tag_at(rest: &str) -> Option<&'static str> {
    let name = rest.strip_prefix('<')?;
    TAGS.into_iter().find(|tag| {
        starts_with(name, tag)
            && name
                .get(tag.len()..)
                .is_some_and(|after| after.starts_with(['>', '/', ' ', '\t', '\r', '\n']))
    })
}

fn end_of_open(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut braces = 0_usize;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (Some(open), _) if open == c => quote = None,
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '{') => braces += 1,
            (None, '}') => braces = braces.saturating_sub(1),
            (None, '>') if braces == 0 => return Some(at + 1),
            _ => {}
        }
    }
    None
}

fn ends(text: &str, tag: &str) -> Vec<usize> {
    text.match_indices("</")
        .map(|(at, _)| at)
        .filter(|at| {
            text.get(at + 2..)
                .is_some_and(|name| starts_with(name, tag))
        })
        .collect()
}

fn comments(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (at, _) in text.match_indices("<!--") {
        if found.last().is_some_and(|last| last.end > at) {
            continue;
        }
        let end = text.get(at..).and_then(|rest| rest.find("-->"));
        let Some(end) = end else {
            break;
        };
        found.push(at..at + end + 3);
    }
    found
}

fn blocks(text: &str) -> Vec<Block> {
    let comments = comments(text);
    let is_in_comment = |at: usize| {
        let after = comments.partition_point(|comment| comment.start <= at);
        after
            .checked_sub(1)
            .and_then(|last| comments.get(last))
            .is_some_and(|comment| comment.contains(&at))
    };
    let ends = TAGS.map(|tag| (tag, ends(text, tag)));
    text.match_indices('<')
        .filter_map(|(at, _)| {
            let rest = text.get(at..)?;
            let tag = tag_at(rest)?;
            let start = at + end_of_open(rest)?;
            let open = at..start;
            if text.get(open.clone())?.ends_with("/>") {
                return None;
            }
            let (_, ends) = ends.iter().find(|(name, _)| *name == tag)?;
            let end = *ends.get(ends.partition_point(|end| *end < start))?;
            Some(Block {
                tag,
                in_comment: is_in_comment(at),
                open,
                body: start..end,
            })
        })
        .collect()
}

const fn blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

pub(super) fn blanked(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' => "\n".to_owned(),
            _ => " ".repeat(c.len_utf8()),
        })
        .collect()
}

pub(super) fn front_start(text: &str) -> Option<usize> {
    let mut rest = text.trim_start_matches(blank);
    while let Some(comment) = rest.strip_prefix("<!--") {
        rest = comment.split_once("-->")?.1.trim_start_matches(blank);
    }
    rest.starts_with("---").then(|| text.len() - rest.len())
}

fn front_matter(text: &str) -> Option<Range<usize>> {
    let start = front_start(text)? + 3;
    let code = text.get(start..)?;
    let end = code.find("\n---").or_else(|| code.find("---"))?;
    Some(start..start + end)
}

fn attribute<'a>(tag: &'a str, wanted: &str) -> Option<&'a str> {
    let mut rest = tag.split_once(char::is_whitespace)?.1;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))?;
        let (name, after) = rest.split_at_checked(end)?;
        let Some(value) = after.trim_start().strip_prefix('=') else {
            rest = after;
            if end == 0 {
                return None;
            }
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next()? {
            quote @ ('"' | '\'') => value.get(1..)?.split_once(quote)?,
            '{' => value.split_at_checked(value.find('}')? + 1)?,
            _ => value.split_at_checked(value.find(|c: char| c.is_whitespace() || c == '>')?)?,
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
        rest = after;
    }
}

impl Block {
    fn is_foreign(&self, text: &str) -> bool {
        let part = |range: &Range<usize>| text.get(range.clone()).unwrap_or_default();
        let open = part(&self.open);
        let is_postcss = matches!(attribute(open, "lang"), Some("postcss" | "pcss"));
        let is_other_style = self.tag == "style"
            && attribute(open, "type").is_some_and(|kind| !matches!(kind, "" | "text/css"));
        let is_flow = self.tag == "script" && super::oxc::has_flow_pragma(part(&self.body));
        let is_expression = attribute(open, "type").is_some_and(|kind| kind.ends_with("json"))
            && part(&self.body)
                .trim_start()
                .strip_prefix('{')
                .is_some_and(|code| !code.trim_start().starts_with(['"', '}']));
        is_flow || is_postcss || is_other_style || is_expression
    }
}

pub(super) fn tag_of(ext: &str) -> &'static str {
    if matches!(ext, "css" | "scss" | "less" | "pcss" | "postcss") {
        "style"
    } else {
        "script"
    }
}

pub(super) enum Place {
    At(usize),
    Elsewhere,
    Unknown,
}

fn is_same(one: &str, other: &str) -> bool {
    let mut others = other.chars().filter(|c| !blank(*c));
    one.chars()
        .filter(|c| !blank(*c))
        .all(|c| others.next() == Some(c))
        && others.next().is_none()
}

impl<'a> Own<'a> {
    pub(super) fn of(text: &'a str) -> Self {
        Self {
            text,
            front: front_matter(text),
            blocks: blocks(text),
        }
    }

    pub(super) fn body(&self, tag: &str, code: &str) -> Option<Range<usize>> {
        let holds = |body: &Range<usize>| {
            self.text
                .get(body.clone())
                .is_some_and(|body| is_same(body, code))
        };
        let mut found = self
            .blocks
            .iter()
            .filter(|block| block.tag == tag && holds(&block.body))
            .filter(|block| !block.is_foreign(self.text));
        let first = found.next()?;
        if first.in_comment {
            found.find(|block| !block.in_comment)
        } else {
            None
        }
        .or(Some(first))
        .map(|block| block.body.clone())
    }

    pub(super) fn place(&self, code: &str) -> Place {
        let front = self.front.clone().filter(|front| {
            self.text
                .get(front.clone())
                .is_some_and(|front| is_same(front, code))
        });
        let own = front.or_else(|| TAGS.into_iter().find_map(|tag| self.body(tag, code)));
        let Some(body) = own else {
            return Place::Elsewhere;
        };
        self.text
            .get(body.start..)
            .and_then(|rest| rest.find(code))
            .filter(|at| *at <= body.len())
            .map_or(Place::Unknown, |at| Place::At(body.start + at))
    }
}

#[cfg(test)]
mod tests {
    use super::{Own, Place, front_start};

    fn place(text: &str, code: &str) -> Place {
        Own::of(text).place(code)
    }

    fn is_whole(text: &str, tag: &str, code: &str) -> bool {
        Own::of(text).body(tag, code).is_some()
    }

    #[test]
    fn a_block_is_found_behind_a_comment_that_names_its_tag() {
        let text = "<!-- a <style> tag -->\n<style>\na {\n</style>\n";
        assert!(is_whole(text, "style", "a {"));
        assert!(!is_whole(text, "style", "a"));
        assert!(matches!(place(text, "\na {\n"), Place::At(30)));
    }

    #[test]
    fn code_in_a_block_of_another_name_is_elsewhere() {
        let text = "<custom lang=\"js\">\nconst = ;\n</custom>\n<script>\nlet a\n</script>\n";
        assert!(matches!(place(text, "\nconst = ;\n"), Place::Elsewhere));
        assert!(matches!(place(text, "\nlet a\n"), Place::At(_)));
        assert!(matches!(place(text, "other"), Place::Elsewhere));
        for tag in [
            "<style lang=\"postcss\">",
            "<style scoped lang='pcss'>",
            "<style lang = \"postcss\">",
            "<style type=\"text/scss\">",
        ] {
            let text = format!("{tag}\na {{\n</style>\n");
            assert!(matches!(place(&text, "\na {\n"), Place::Elsewhere), "{tag}");
        }
        let plain = "<style type=\"text/css\" lang=\"scss\">\na {\n</style>\n";
        assert!(matches!(place(plain, "\na {\n"), Place::At(_)));
        let doc = "<script>\n/**\n  Text\n  @flow\n*/\ntype = 1\n</script>\n";
        let code = "\n/**\n  Text\n  @flow\n*/\ntype = 1\n";
        assert!(matches!(place(doc, code), Place::Elsewhere));
        let tabs = "<style\n\tscoped\n\tLANG=\"postcss\"\n>\na {\n</style>\n";
        assert!(matches!(place(tabs, "\na {\n"), Place::Elsewhere));
        let flow = "<script>\n// @flow\ntype = 1\n</script>\n";
        assert!(matches!(
            place(flow, "\n// @flow\ntype = 1\n"),
            Place::Elsewhere
        ));
        let astro = "---\nconst b = ;\n---\n<p>a</p>\n";
        assert!(matches!(place(astro, "const b = ;"), Place::At(4)));
    }

    #[test]
    fn a_block_that_mentions_its_own_tag_is_found() {
        for body in [
            "\n// see <script setup> docs\nconst a = ;\n",
            "\nlet s = \"<script>\", b = ;\n",
            "\n/* author: foo@flowers.com */\nconst a = ;\n",
        ] {
            for open in [
                "<script>",
                "<script lang=\"ts\" generics=\"T extends Record<string, U>, U\">",
            ] {
                let text = format!("<!-- <script>{body}</script> -->\n{open}{body}</script>\n");
                let start = text.rfind(body).unwrap();
                assert!(
                    matches!(place(&text, body), Place::At(at) if at == start),
                    "{text}"
                );
                assert!(is_whole(&text, "script", body), "{text}");
            }
        }
        let style = "\na { content: \"<style>\"; b: }\n";
        let text = format!("<style>{style}</style>\n");
        assert!(matches!(place(&text, style), Place::At(7)));
        for front in ["\u{feff}---\nconst a = ;\n---\n", "---\nconst a = ;---\n"] {
            let text = format!("{front}<p>a</p>\n");
            assert!(
                matches!(place(&text, "const a = ;"), Place::At(_)),
                "{text}"
            );
        }
    }

    #[test]
    fn a_tag_that_is_only_named_hides_no_block_and_speaks_for_none() {
        for before in [
            "<template>\n  <p>{{ 'use a <style> tag' }}</p>\n</template>\n",
            "<docs>\nPut it before the <style lang=\"postcss\"> block.\n</docs>\n",
            "<p>{'a <!-- b'}</p>\n",
            "<p title=\"<!--\">a <script></p>\n",
        ] {
            let plain = format!("{before}<style>\na {{\n</style>\n");
            assert!(
                matches!(place(&plain, "\na {\n"), Place::At(at) if at > before.len()),
                "{plain}"
            );
            let foreign = plain.replace("<style>\n", "<style lang=\"postcss\">\n");
            assert!(
                matches!(place(&foreign, "\na {\n"), Place::Elsewhere),
                "{foreign}"
            );
        }
    }

    #[test]
    fn an_expression_in_a_json_block_is_not_broken_json() {
        let block = |code: &str| {
            let text = format!("<script type=\"application/ld+json\">{code}</script>\n");
            is_whole(&text, "script", code)
        };
        assert!(!block("{JSON.stringify(x)}"));
        assert!(block("{ \"a\": }"));
    }

    #[test]
    fn front_matter_may_follow_a_comment() {
        for (text, at) in [
            ("<!-- a -->\n---\nlet a\n---\n", Some(11)),
            ("\u{feff}\n---\n---\n", Some(4)),
            ("<!-- a ---\n", None),
            ("<p>a</p>\n---\n", None),
        ] {
            assert_eq!(front_start(text), at, "{text}");
        }
    }
}
