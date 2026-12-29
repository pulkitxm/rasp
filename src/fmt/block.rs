use std::collections::HashMap;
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
    front: Option<usize>,
    blocks: Vec<Block>,
    by_code: HashMap<(&'static str, Code), Vec<usize>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Code {
    length: u32,
    hash: u64,
}

impl Code {
    const BASE: u64 = 0x9e37_79b9_7f4a_7c15;

    fn of(code: &str) -> Self {
        Self::default().after(code)
    }

    fn after(self, before: &str) -> Self {
        before
            .chars()
            .rev()
            .filter(|c| !blank(*c))
            .fold(self, |code, c| Self {
                length: code.length.wrapping_add(1),
                hash: code
                    .hash
                    .wrapping_mul(Self::BASE)
                    .wrapping_add(u64::from(u32::from(c))),
            })
    }

    const fn up_to(self, rest: Self) -> Self {
        let length = self.length.wrapping_sub(rest.length);
        let shift = Self::BASE.wrapping_pow(length);
        Self {
            length,
            hash: self.hash.wrapping_sub(rest.hash.wrapping_mul(shift)),
        }
    }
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

struct Opens {
    from: usize,
    tag: Vec<usize>,
}

impl Opens {
    const NEVER: usize = usize::MAX;

    fn of(text: &str, place: Range<usize>) -> Self {
        let from = place.start;
        let part = text.get(place).unwrap_or_default();
        let bytes = part.as_bytes();
        let mut tag = vec![Self::NEVER; bytes.len() + 1];
        let mut braces = vec![Self::NEVER; bytes.len() + 1];
        let known = |ends: &[usize], at: usize| ends.get(at).copied().unwrap_or(Self::NEVER);
        let mut quotes = [
            (b'"', Self::NEVER),
            (b'\'', Self::NEVER),
            (b'`', Self::NEVER),
        ];
        let mut line = Self::NEVER;
        let mut comment = Self::NEVER;
        let mut comment_after = Self::NEVER;
        for (at, byte) in bytes.iter().enumerate().rev() {
            let next = at + 1;
            let mut after = (next, next);
            let mut found = (None, None);
            match byte {
                b'/' => {
                    let end = match bytes.get(next) {
                        Some(b'/') => line,
                        Some(b'*') if comment == next => comment_after.saturating_add(2),
                        Some(b'*') => comment.saturating_add(2),
                        _ => Self::NEVER,
                    };
                    if end != Self::NEVER {
                        after.1 = end;
                        let before = part.get(..at).unwrap_or_default().chars().next_back();
                        if before.is_none_or(char::is_whitespace) {
                            after.0 = end;
                        }
                    }
                }
                b'\n' => line = at,
                b'*' if bytes.get(next) == Some(&b'/') => {
                    comment_after = std::mem::replace(&mut comment, at);
                }
                b'>' => found.0 = Some(from + next),
                b'}' => found.1 = Some(at),
                b'{' => {
                    let end = known(&braces, next).saturating_add(1);
                    after = (end, end);
                }
                _ => {
                    if let Some((_, place)) = quotes.iter_mut().find(|(quote, _)| quote == byte) {
                        let end = std::mem::replace(place, at).saturating_add(1);
                        after = (end, end);
                    }
                }
            }
            let ends = (
                found.0.unwrap_or_else(|| known(&tag, after.0)),
                found.1.unwrap_or_else(|| known(&braces, after.1)),
            );
            if let (Some(tag), Some(brace)) = (tag.get_mut(at), braces.get_mut(at)) {
                (*tag, *brace) = ends;
            }
        }
        Self { from, tag }
    }

    fn end(&self, at: usize) -> Option<usize> {
        let end = self.tag.get(at.checked_sub(self.from)?)?;
        (*end != Self::NEVER).then_some(*end)
    }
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

fn blocks(text: &str) -> Vec<Block> {
    let comments = comments(text);
    let is_in_comment = |at: usize| {
        let after = comments.partition_point(|comment| comment.start <= at);
        after
            .checked_sub(1)
            .and_then(|last| comments.get(last))
            .is_some_and(|comment| comment.contains(&at))
    };
    let mut found: Vec<Block> = TAGS
        .into_iter()
        .flat_map(|tag| {
            let ends = ends(text, tag);
            let starts: Vec<(usize, usize)> = text
                .match_indices('<')
                .filter(|(at, _)| text.get(*at..).and_then(tag_at) == Some(tag))
                .map_while(|(at, _)| Some((at, *ends.get(ends.partition_point(|end| *end < at))?)))
                .collect();
            let mut found = Vec::new();
            for same in starts.chunk_by(|a, b| a.1 == b.1) {
                let Some(&(first, end)) = same.first() else {
                    continue;
                };
                let opens = Opens::of(text, first..end);
                found.extend(same.iter().filter_map(|&(at, _)| {
                    let start = opens.end(at)?;
                    let open = at..start;
                    (!text.get(open.clone())?.ends_with("/>")).then(|| Block {
                        tag,
                        in_comment: is_in_comment(at),
                        open,
                        body: start..end,
                    })
                }));
            }
            found
        })
        .collect();
    found.sort_unstable_by_key(|block| block.open.start);
    found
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

pub(super) fn is_expression(code: &str) -> bool {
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

fn is_same_code(a: &str, b: &str) -> bool {
    let code = |c: &char| !blank(*c);
    a.chars().filter(code).eq(b.chars().filter(code))
}

fn codes(text: &str, blocks: &[Block]) -> HashMap<usize, Code> {
    let mut places: Vec<usize> = blocks
        .iter()
        .flat_map(|block| [block.body.start, block.body.end])
        .collect();
    places.sort_unstable();
    places.dedup();
    let mut end = text.len();
    let mut code = Code::default();
    places
        .into_iter()
        .rev()
        .map(|at| {
            code = code.after(text.get(at..end).unwrap_or_default());
            end = at;
            (at, code)
        })
        .collect()
}

impl<'a> Own<'a> {
    pub(super) fn of(text: &'a str) -> Self {
        let blocks = blocks(text);
        let codes = codes(text, &blocks);
        let code_from = |at: usize| codes.get(&at).copied().unwrap_or_default();
        let mut by_code: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, block) in blocks.iter().enumerate() {
            let code = code_from(block.body.start).up_to(code_from(block.body.end));
            by_code.entry((block.tag, code)).or_default().push(at);
        }
        Self {
            text,
            front: front_start(text).map(|at| at + 3),
            blocks,
            by_code,
        }
    }

    fn holding(&self, tag: &'static str, code: &str) -> impl Iterator<Item = (&Block, bool)> {
        self.by_code
            .get(&(tag, Code::of(code)))
            .into_iter()
            .flatten()
            .filter_map(|at| self.blocks.get(*at))
            .filter(|block| {
                let body = self.text.get(block.body.clone()).unwrap_or_default();
                is_same_code(body, code)
            })
            .map(|block| (block, block.is_foreign(self.text)))
    }

    fn between_tags(&self, tag: &str, code: &str) -> Option<Range<usize>> {
        self.text
            .rmatch_indices(code)
            .map(|(at, _)| at..at + code.len())
            .find(|place| {
                let before = self.text.get(..place.start).unwrap_or_default();
                let after = self.text.get(place.end..).unwrap_or_default();
                before.trim_end_matches(blank).ends_with('>')
                    && after
                        .trim_start_matches(blank)
                        .strip_prefix("</")
                        .is_some_and(|name| is_named(name, tag))
            })
    }

    fn body(&self, tag: &'static str, code: &str) -> Option<Range<usize>> {
        let mut own = self.holding(tag, code).peekable();
        if own.peek().is_none() {
            return self.between_tags(tag, code);
        }
        let mut own = own
            .filter(|(_, is_foreign)| !is_foreign)
            .map(|(block, _)| block);
        let first = own.next()?;
        if !first.in_comment {
            return Some(first.body.clone());
        }
        own.find(|block| !block.in_comment)
            .map(|block| block.body.clone())
            .or_else(|| self.between_tags(tag, code))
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
            let is_held = TAGS
                .into_iter()
                .any(|tag| self.holding(tag, code).next().is_some());
            return if is_held || self.text.contains(code) {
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
                "<script define:vars={{ a: /[/*']/, b: 2 }}>",
                "<script define:vars={{ a: `${'`'}` }}>",
                "<script /* it's */ async>",
                "<script /* a > b */ async>",
                "<script\n // it's\n async>",
                "<script src=/a//b.js>",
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
    fn a_foreign_block_that_is_indented_speaks_for_its_own_code() {
        let text = "<style lang=\"postcss\">\n  a {\n    color: red;\n  }\n</style>\n";
        assert!(matches!(
            place(text, "\na {\n  color: red;\n}\n"),
            Place::Elsewhere
        ));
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
    fn many_different_blocks_are_told_apart_quickly() {
        let code = |n: usize| format!("\na{n} {{\n");
        let page = |count: usize| {
            let blocks =
                (0..count).map(|n| format!("<style lang=\"postcss\">{}</style>\n", code(n)));
            (count, blocks.collect::<String>())
        };
        crate::growth::in_a_straight_line("blocks", 4_000, page, |(count, text)| {
            let own = Own::of(text);
            for n in 0..*count {
                assert!(own.body("style", &code(n)).is_none());
            }
        });
    }

    #[test]
    fn blocks_that_open_and_never_close_are_read_quickly() {
        for open in [
            "<style>a ",
            "<style \"",
            "<style '\"",
            "<style {",
            "<style {`",
            "<style /* ",
            "<style { // ",
            "<style {}>a ",
        ] {
            let page = |count: usize| format!("{}</style>\n", open.repeat(count));
            crate::growth::in_a_straight_line(open, 4_000, page, |text| {
                drop(Own::of(text));
            });
        }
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
