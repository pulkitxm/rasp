use std::collections::HashMap;
use std::ops::Range;

const TAGS: [&str; 2] = ["script", "style"];
const TRIED_ENDS: usize = 4;

struct Block {
    tag: &'static str,
    in_comment: bool,
    open: Range<usize>,
    body: Range<usize>,
}

pub(super) struct Own<'a> {
    text: &'a str,
    front: Option<usize>,
    blocks: Vec<Block>,
    by_code: HashMap<(&'static str, String), Vec<usize>>,
    unclear: Vec<(&'static str, usize)>,
}

fn starts_with(text: &str, word: &str) -> bool {
    text.get(..word.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(word))
}

fn is_named(name: &str, tag: &str) -> bool {
    starts_with(name, tag)
        && name
            .get(tag.len()..)
            .is_some_and(|after| after.starts_with(['>', '/', ' ', '\t', '\r', '\n']))
}

fn tag_at(rest: &str) -> Option<&'static str> {
    let name = rest.strip_prefix('<')?;
    TAGS.into_iter().find(|tag| is_named(name, tag))
}

fn end_of_open(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut braces = 0_usize;
    let mut comment_end = 0;
    for (at, c) in text.char_indices() {
        if at < comment_end {
            continue;
        }
        match (quote, c) {
            (None, '/') if braces > 0 => {
                let rest = text.get(at..).unwrap_or_default();
                let length = if rest.starts_with("//") {
                    rest.find('\n')
                } else if let Some(comment) = rest.strip_prefix("/*") {
                    comment.find("*/").map(|length| length + 4)
                } else {
                    None
                };
                comment_end = length.map_or(0, |length| at + length);
            }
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
        .filter(|at| text.get(at + 2..).is_some_and(|name| is_named(name, tag)))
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

fn blocks(text: &str) -> (Vec<Block>, Vec<(&'static str, usize)>) {
    let comments = comments(text);
    let is_in_comment = |at: usize| {
        let after = comments.partition_point(|comment| comment.start <= at);
        after
            .checked_sub(1)
            .and_then(|last| comments.get(last))
            .is_some_and(|comment| comment.contains(&at))
    };
    let ends = TAGS.map(|tag| (tag, ends(text, tag)));
    let mut blocks = Vec::new();
    let mut unclear = Vec::new();
    for (at, _) in text.match_indices('<') {
        let Some(tag) = text.get(at..).and_then(tag_at) else {
            continue;
        };
        let mut after = ends
            .iter()
            .filter(|(name, _)| *name == tag)
            .flat_map(|(_, ends)| ends.iter().skip(ends.partition_point(|end| *end < at)))
            .take(TRIED_ENDS)
            .peekable();
        if after.peek().is_none() {
            continue;
        }
        let found = after.find_map(|end| {
            let start = at + end_of_open(text.get(at..*end)?)?;
            Some((start, *end))
        });
        let Some((start, end)) = found else {
            unclear.push((tag, at));
            continue;
        };
        if !text.get(at..start).unwrap_or_default().ends_with("/>") {
            blocks.push(Block {
                tag,
                in_comment: is_in_comment(at),
                open: at..start,
                body: start..end,
            });
        }
    }
    (blocks, unclear)
}

pub(super) const fn blank(c: char) -> bool {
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

pub(super) fn above_front(text: &str) -> Option<(&str, &str)> {
    let (above, rest) = text.split_at_checked(front_start(text)?)?;
    (!above.trim_matches(blank).is_empty()).then_some((above, rest))
}

fn may_follow_a_name(name: &str, after: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let is_keyword = matches!(
        name,
        "async" | "await" | "class" | "function" | "new" | "typeof" | "void"
    );
    !after.starts_with([':', '"', '\'']) && !after.starts_with(is_word)
        || (is_keyword && !after.starts_with(':'))
}

fn is_expression(code: &str) -> bool {
    let Some(inside) = code.trim_start().strip_prefix('{') else {
        return false;
    };
    if inside.starts_with(['{', '%']) {
        return true;
    }
    let inside = inside.trim_start();
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let after = inside.trim_start_matches(is_name);
    let name = inside.strip_suffix(after).unwrap_or_default();
    inside.starts_with(|c: char| is_name(c) || matches!(c, '(' | '[' | '`'))
        && may_follow_a_name(name, after.trim_start())
        && code.trim_end().ends_with('}')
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
            && is_expression(part(&self.body));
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

fn rest_after<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let mut rest = text.trim_start_matches(blank);
    for c in start.chars().filter(|c| !blank(*c)) {
        rest = rest.strip_prefix(c)?.trim_start_matches(blank);
    }
    Some(rest)
}

fn without_blanks(code: &str) -> String {
    code.chars().filter(|c| !blank(*c)).collect()
}

impl<'a> Own<'a> {
    pub(super) fn of(text: &'a str) -> Self {
        let (blocks, unclear) = blocks(text);
        let mut by_code: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, block) in blocks.iter().enumerate() {
            let body = text.get(block.body.clone()).unwrap_or_default();
            by_code
                .entry((block.tag, without_blanks(body)))
                .or_default()
                .push(at);
        }
        Self {
            text,
            front: front_start(text).map(|at| at + 3),
            blocks,
            by_code,
            unclear,
        }
    }

    fn holding(&self, tag: &'static str, code: &str) -> impl Iterator<Item = (&Block, bool)> {
        self.by_code
            .get(&(tag, without_blanks(code)))
            .into_iter()
            .flatten()
            .filter_map(|at| self.blocks.get(*at))
            .map(|block| (block, block.is_foreign(self.text)))
    }

    pub(super) fn may_hold(&self, code: &str) -> bool {
        TAGS.into_iter().any(|tag| {
            let first = self.unclear.iter().find(|(name, _)| *name == tag);
            let text = first.and_then(|(_, at)| self.text.get(*at..));
            text.is_some_and(|text| {
                text.match_indices(code).any(|(at, _)| {
                    text.get(at + code.len()..)
                        .and_then(|after| after.trim_start_matches(blank).strip_prefix("</"))
                        .is_some_and(|name| is_named(name, tag))
                })
            })
        })
    }

    pub(super) fn body(&self, tag: &'static str, code: &str) -> Option<Range<usize>> {
        let mut own = self
            .holding(tag, code)
            .filter(|(_, is_foreign)| !is_foreign)
            .map(|(block, _)| block);
        let first = own.next()?;
        let block = if first.in_comment {
            own.find(|block| !block.in_comment).unwrap_or(first)
        } else {
            first
        };
        Some(block.body.clone())
    }

    pub(super) fn place(&self, code: &str) -> Place {
        let front = self.front.filter(|front| {
            self.text
                .get(*front..)
                .and_then(|rest| rest_after(rest, code))
                .is_some_and(|rest| rest.starts_with("---"))
        });
        let body = || TAGS.into_iter().find_map(|tag| self.body(tag, code));
        let Some(start) = front.or_else(|| Some(body()?.start)) else {
            return if self.text.contains(code) && !self.may_hold(code) {
                Place::Elsewhere
            } else {
                Place::Unknown
            };
        };
        self.text
            .get(start..)
            .and_then(|rest| rest.find(code))
            .map_or(Place::Unknown, |at| Place::At(start + at))
    }
}

#[cfg(test)]
mod tests {
    use super::{Own, Place, front_start};

    fn place(text: &str, code: &str) -> Place {
        Own::of(text).place(code)
    }

    fn is_whole(text: &str, tag: &'static str, code: &str) -> bool {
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
            "\n// Types come from @flow-typed packages.\nconst a = ;\n",
            "\nconst A = () => <ScriptLoader>a</ScriptLoader>;\nconst a = ;\n",
        ] {
            for open in [
                "<script>",
                "<script lang=\"ts\" generics=\"T extends Record<string, U>, U\">",
                "<script define:vars={{ a: 1 /* it's > */, b: \"/*\" }}>",
                "<script define:vars={{ a: 1, // it's\n b: 2 }}>",
                "<script define:vars={{ a: '</script>' }}>",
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
        for expression in [
            "{JSON.stringify(x)}",
            "{{ data | json }}",
            "{% data %}",
            "{data}",
            "{await load()}",
            "{a ? b : c}",
        ] {
            assert!(!block(expression), "{expression}");
        }
        for broken in [
            "{ \"a\": }",
            "{ name: }",
            "{ name \"a\" }",
            "{ name a }",
            "{ 'a': }",
            "{ // a\n}",
            "{ a",
            "{,}",
        ] {
            assert!(block(broken), "{broken}");
        }
    }

    #[test]
    fn front_matter_that_holds_its_own_fence_is_found() {
        for (code, fence) in [
            ("/*\n---\n*/\nconst a = ;", "\n---\n"),
            ("const a = `\n---\n`;\nconst b = ;", "\n---\n"),
            ("const a = 1 //---\nconst b = ;", "---"),
        ] {
            let text = format!("---\n{code}{fence}\n<p>b</p>\n");
            assert!(matches!(place(&text, code), Place::At(4)), "{text}");
        }
    }

    #[test]
    fn a_block_with_an_unclear_opening_tag_is_not_called_elsewhere() {
        let open = "<script define:vars={{ a: /[/*']/, b: 2 }}>";
        let text = format!("{open}\nconst a = ;\n</script>\n<docs>\nlet b = ;\n</docs>\n");
        assert!(matches!(place(&text, "\nconst a = ;\n"), Place::Unknown));
        assert!(matches!(place(&text, "\nlet b = ;\n"), Place::Elsewhere));
    }

    #[test]
    fn many_different_blocks_are_told_apart_quickly() {
        let code = |n: usize| format!("\na{n} {{\n");
        let blocks: Vec<String> = (0..4_000)
            .map(|n| format!("<style lang=\"postcss\">{}</style>\n", code(n)))
            .collect();
        let text = blocks.concat();
        let own = Own::of(&text);
        let started = std::time::Instant::now();
        for n in 0..4_000 {
            assert!(own.body("style", &code(n)).is_none());
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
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
