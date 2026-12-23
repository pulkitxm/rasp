use std::ops::Range;

const TAGS: [&str; 2] = ["script", "style"];

struct Block {
    tag: &'static str,
    open: Range<usize>,
    body: Range<usize>,
}

pub(super) struct Own<'a> {
    text: &'a str,
    front: Option<Range<usize>>,
    blocks: Vec<(&'static str, Range<usize>)>,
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

fn end_of_body(text: &str, from: usize, tag: &str) -> Option<usize> {
    let body = text.get(from..)?;
    body.match_indices("</")
        .find(|(at, _)| {
            body.get(at + 2..)
                .is_some_and(|name| starts_with(name, tag))
        })
        .map(|(at, _)| from + at)
}

fn blocks(text: &str) -> Vec<Block> {
    let mut found = Vec::new();
    let mut at = front_matter(text).map_or(0, |code| code.end);
    while let Some(rest) = text.get(at..) {
        let Some(next) = rest.find('<') else {
            break;
        };
        let is_quoted = rest
            .get(..next)
            .is_some_and(|before| before.ends_with(['"', '\'', '`']));
        at += next;
        let rest = rest.get(next..).unwrap_or_default();
        if rest.starts_with("<!--") {
            at = rest.find("-->").map_or(text.len(), |end| at + end + 3);
            continue;
        }
        let block = tag_at(rest)
            .filter(|_| !is_quoted)
            .and_then(|tag| Some((tag, at + end_of_open(rest)?)));
        let Some((tag, start)) = block else {
            at += 1;
            continue;
        };
        if text.get(..start).is_some_and(|open| open.ends_with("/>")) {
            at = start;
            continue;
        }
        let Some(end) = end_of_body(text, start, tag) else {
            break;
        };
        found.push(Block {
            tag,
            open: at..start,
            body: start..end,
        });
        at = end + 2;
    }
    found
}

fn front_matter(text: &str) -> Option<Range<usize>> {
    let blank = |c: char| c.is_whitespace() || c == '\u{feff}';
    let start = text.len() - text.trim_start_matches(blank).len() + 3;
    let code = text.trim_start_matches(blank).strip_prefix("---")?;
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
        is_flow || is_postcss || is_other_style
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

impl<'a> Own<'a> {
    pub(super) fn of(text: &'a str) -> Self {
        let blocks = blocks(text)
            .into_iter()
            .filter(|block| !block.is_foreign(text))
            .map(|block| (block.tag, block.body))
            .collect();
        Self {
            text,
            front: front_matter(text),
            blocks,
        }
    }

    pub(super) fn bodies(&self, tag: &str) -> impl Iterator<Item = Range<usize>> {
        self.blocks
            .iter()
            .filter(move |(own, _)| *own == tag)
            .map(|(_, body)| body.clone())
    }

    pub(super) fn is_whole(&self, tag: &str, code: &str) -> bool {
        let bare = |text: &str| text.replace('\r', "").trim().to_owned();
        let code = bare(code);
        self.bodies(tag)
            .filter_map(|body| self.text.get(body))
            .any(|body| bare(body) == code)
    }

    pub(super) fn place(&self, code: &str) -> Place {
        let bodies = self.blocks.iter().map(|(_, body)| body);
        let own = self.front.iter().chain(bodies).find_map(|body| {
            let end = (body.end + code.len()).min(self.text.len());
            let end = (body.end..=end)
                .rev()
                .find(|end| self.text.is_char_boundary(*end))?;
            let at = body.start + self.text.get(body.start..end)?.find(code)?;
            body.contains(&at).then_some(at)
        });
        match own {
            Some(at) => Place::At(at),
            None if self.text.contains(code) => Place::Elsewhere,
            None => Place::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Own, Place};

    fn place(text: &str, code: &str) -> Place {
        Own::of(text).place(code)
    }

    fn is_whole(text: &str, tag: &str, code: &str) -> bool {
        Own::of(text).is_whole(tag, code)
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
        assert!(matches!(place(text, "other"), Place::Unknown));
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
}
