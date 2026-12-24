use std::ops::Range;
use std::sync::LazyLock;

use oxc_formatter_core::spec::parse_page_front_matter;
use regex::Regex;

static OPEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?:\{%-?\s*|\{\{[<%]\s*)(highlight|codeblock|code|mermaid)\b").ok()
});
static CLOSE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{%-?\s*end(\w+)\s*-?%\}|\{\{[<%]\s*/\s*(\w+)\s*[>%]\}\}").ok());

pub(super) fn format_markdown<E>(
    text: &str,
    format: impl Fn(&str) -> Result<String, E>,
) -> Result<String, E> {
    let blocks = blocks(text);
    if blocks.is_empty() {
        return format(text);
    }
    if text.contains('\r') {
        return format_markdown(&text.replace("\r\n", "\n").replace('\r', "\n"), format);
    }
    let Some(mark) = ('\u{E000}'..='\u{F8FF}').find(|mark| !text.contains(*mark)) else {
        return Ok(text.to_owned());
    };
    let mut hidden = String::with_capacity(text.len());
    let mut kept = Vec::with_capacity(blocks.len());
    let mut at = 0;
    for block in blocks {
        let code = text.get(block.clone()).unwrap_or_default();
        let placeholder = placeholder(code, mark);
        hidden.push_str(text.get(at..block.start).unwrap_or_default());
        hidden.push_str(&placeholder);
        let above = text.get(..block.start).unwrap_or_default();
        let is_long_tag = !OPEN.as_ref().is_some_and(|open| open.is_match(code));
        let column = is_long_tag.then(|| item_column(above)).flatten();
        kept.push((code, placeholder, column));
        at = block.end;
    }
    hidden.push_str(text.get(at..).unwrap_or_default());
    let formatted = format(&hidden)?;
    Ok(restore(&formatted, &kept, mark).unwrap_or_else(|| text.to_owned()))
}

struct Tag {
    opener: &'static str,
    closer: &'static str,
    next_closer: Option<usize>,
}

impl Tag {
    const fn new(opener: &'static str, closer: &'static str) -> Self {
        Self {
            opener,
            closer,
            next_closer: None,
        }
    }

    const fn is_shortcode(&self) -> bool {
        self.opener.len() == 3
    }

    fn over_lines(&mut self, text: &str, at: usize) -> Option<Range<usize>> {
        let inside = at + self.opener.len();
        let next = self
            .next_closer
            .filter(|&next| next >= inside)
            .unwrap_or_else(|| {
                let rest = text.get(inside..).unwrap_or_default();
                rest.find(self.closer)
                    .map_or(usize::MAX, |found| inside + found)
            });
        self.next_closer = Some(next);
        let code = text.get(inside..next)?;
        let is_text = code.contains(self.opener)
            || code.contains(['`', '~'])
            || !self.is_shortcode() && code.lines().any(|line| line.trim().is_empty());
        (!is_text).then(|| at..next + self.closer.len())
    }
}

fn leaves_a_tag_open(text: &str) -> bool {
    text.match_indices('{').any(|(at, _)| {
        let tag = text.get(at..).unwrap_or_default();
        let closer = match tag.as_bytes().get(1) {
            Some(b'{') => "}}",
            Some(b'%') => "%}",
            _ => return false,
        };
        !tag.split('\n').next().unwrap_or(tag).contains(closer)
    })
}

fn open_tag<'a>(line: &str, tags: &'a mut [Tag]) -> Option<(usize, &'a mut Tag)> {
    let text = line.trim_start_matches([' ', '\t', '>']);
    let bare = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let item = bare
        .strip_prefix(['-', '*', '+', '.', ')'])
        .filter(|rest| rest.starts_with([' ', '\t']))
        .map_or(text, |rest| rest.trim_start_matches([' ', '\t']));
    let (at, tag) = tags.iter_mut().find_map(|tag| {
        let at = if tag.is_shortcode() {
            line.rfind(tag.opener)
        } else {
            item.starts_with(tag.opener)
                .then_some(line.len() - item.len())
        };
        Some((at?, tag))
    })?;
    let is_open = !line.get(at..)?.contains(tag.closer);
    let is_shown = line.get(..at)?.matches('`').count() % 2 == 1;
    (is_open && !is_shown).then_some((at, tag))
}

fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    if !text.contains("{%") && !text.contains("{{") {
        return blocks;
    }
    let open = OPEN.as_ref().filter(|open| open.is_match(text));
    if open.is_none() && !leaves_a_tag_open(text) {
        return blocks;
    }
    let mut tags = [
        Tag::new("{{<", ">}}"),
        Tag::new("{{%", "%}}"),
        Tag::new("{%", "%}"),
        Tag::new("{{", "}}"),
    ];
    let front_matter = parse_page_front_matter(text.trim_start_matches('\u{feff}'))
        .map_or(0, |front| front.raw.len());
    let mut fence: Option<&str> = None;
    let mut start = 0;
    while let Some(rest) = text.get(start..).filter(|rest| !rest.is_empty()) {
        let line = rest.split_inclusive('\n').next().unwrap_or(rest);
        let end = start + line.len();
        let code = line.trim_start_matches([' ', '\t', '>']).trim_end();
        if let Some(marker) = fence {
            if code.starts_with(marker) && code.trim_matches(|c| marker.starts_with(c)).is_empty() {
                fence = None;
            }
            start = end;
            continue;
        }
        fence = fence_marker(code);
        let block = open
            .and_then(|open| open.captures(line))
            .filter(|_| fence.is_none())
            .and_then(|tag| Some((tag.get(0)?.start(), tag.get(1)?)))
            .filter(|(at, _)| line.get(..*at).unwrap_or_default().matches('`').count() % 2 == 0)
            .and_then(|(at, name)| {
                let after = start + name.end();
                CLOSE
                    .as_ref()?
                    .captures_iter(text.get(after..)?)
                    .find(|tag| {
                        tag.get(1)
                            .or_else(|| tag.get(2))
                            .is_some_and(|closed| closed.as_str() == name.as_str())
                    })
                    .and_then(|tag| Some(start + at..after + tag.get(0)?.end()))
            })
            .or_else(|| {
                if fence.is_some() || start < front_matter || !leaves_a_tag_open(line) {
                    return None;
                }
                let (at, tag) = open_tag(line, &mut tags)?;
                tag.over_lines(text, start + at)
            });
        start = block.map_or(end, |block| {
            let next = block.end;
            blocks.push(block);
            next
        });
    }
    blocks
}

fn fence_marker(line: &str) -> Option<&str> {
    let first = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = line.len() - line.trim_start_matches(first).len();
    let info = line.get(length..)?;
    (length > 2 && !(first == '`' && info.contains('`')))
        .then(|| line.get(..length))
        .flatten()
}

fn placeholder(code: &str, mark: char) -> String {
    let (open, close) = if code.starts_with("{%") {
        ("{% ", " %}")
    } else {
        ("{{< ", " >}}")
    };
    let edges = open.len() + close.len();
    let width = if code.contains('\n') {
        1
    } else {
        code.chars().count().saturating_sub(edges).max(1)
    };
    [open, &String::from(mark).repeat(width), close].concat()
}

fn item_column(above: &str) -> Option<usize> {
    let before = above.rsplit('\n').next()?;
    before
        .bytes()
        .all(|byte| byte.is_ascii_digit() || b" -*+.)".contains(&byte))
        .then_some(before.len())
}

fn moved(code: &str, from: usize, to: usize) -> String {
    let mut lines = code.split('\n');
    let mut moved = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        moved.push('\n');
        let spaces = line.len() - line.trim_start_matches(' ').len();
        if !line.trim().is_empty() {
            moved.push_str(&" ".repeat(to.saturating_sub(from)));
        }
        let cut = from.saturating_sub(to).min(spaces);
        moved.push_str(line.get(cut..).unwrap_or_default());
    }
    moved
}

fn restore(formatted: &str, kept: &[(&str, String, Option<usize>)], mark: char) -> Option<String> {
    let mut out = String::with_capacity(formatted.len());
    let mut rest = formatted;
    for (code, placeholder, column) in kept {
        let (before, after) = rest.split_once(placeholder.as_str())?;
        out.push_str(before);
        match column.and_then(|from| Some((from, item_column(&out)?))) {
            Some((from, to)) if from != to => out.push_str(&moved(code, from, to)),
            _ => out.push_str(code),
        }
        rest = after;
    }
    out.push_str(rest);
    (!out.contains(mark)).then_some(out)
}
