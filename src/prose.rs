use std::sync::LazyLock;

use regex::Regex;

type Span = (usize, usize);

static INLINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?s:``.+?``)|`(?:[^`\n]|\n[^`\n])+`|\]\([^)\n]*\)|\[\[[^\]\n]*\]\]|</?[a-zA-Z][^<>]*>|(?is:<pre\b.*?(?:</pre|\z))|https?://\S+",
    )
    .ok()
});

pub(crate) fn inline_values(text: &str) -> impl Iterator<Item = Span> {
    INLINE
        .iter()
        .flat_map(|regex| regex.find_iter(text))
        .map(|found| (found.start(), found.end()))
}

struct Fence<'a> {
    mark: &'a str,
    start: usize,
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0, |offset, line| {
        let start = *offset;
        *offset += line.len();
        Some((start, line))
    })
}

fn indent_of(line: &str) -> usize {
    line.chars()
        .map_while(|c| match c {
            ' ' => Some(1),
            '\t' => Some(4),
            _ => None,
        })
        .sum()
}

fn fence_mark(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches([' ', '\t', '>']);
    let first = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = rest.len() - rest.trim_start_matches(first).len();
    (length >= 3)
        .then(|| rest.get(..length))
        .flatten()
        .filter(|_| first == '~' || !rest.get(length..).unwrap_or("").contains('`'))
}

fn closes(line: &str, mark: &str) -> bool {
    fence_mark(line).is_some_and(|close| {
        close.starts_with(mark)
            && line
                .trim_start_matches([' ', '\t', '>'])
                .trim_start_matches(close.chars().next().unwrap_or('`'))
                .trim()
                .is_empty()
    })
}

fn front_matter(text: &str) -> Option<Span> {
    let mark = ["---", "+++"].into_iter().find(|mark| {
        text.strip_prefix(mark)
            .is_some_and(|rest| rest.starts_with(['\n', '\r']))
    })?;
    let mut found = lines(text).skip(1);
    found
        .find(|(_, line)| line.trim_end() == mark)
        .map(|(start, line)| (0, start + line.len()))
}

fn starts_a_list_item(line: &str) -> bool {
    let rest = line.trim_start();
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let after = if after.len() < rest.len() {
        after.strip_prefix(['.', ')'])
    } else {
        rest.strip_prefix(['-', '*', '+'])
    };
    after.is_some_and(|after| after.is_empty() || after.starts_with([' ', '\t', '\n', '\r']))
}

pub(crate) fn markdown_code(text: &str) -> Vec<Span> {
    let mut found: Vec<Span> = front_matter(text).into_iter().collect();
    let body = found.first().map_or(0, |&(_, end)| end);
    let mut fence: Option<Fence<'_>> = None;
    let (mut is_math, mut in_list, mut in_code, mut after_blank) = (false, false, false, true);
    for (start, line) in lines(text).filter(|&(start, _)| start >= body) {
        let end = start + line.len();
        if let Some(open) = &fence {
            if closes(line, open.mark) {
                found.push((open.start, end));
                fence = None;
            }
            continue;
        }
        if let Some(mark) = fence_mark(line) {
            fence = Some(Fence { mark, start });
            continue;
        }
        let is_mark = line.trim() == "$$";
        if is_math || is_mark {
            found.push((start, end));
            is_math ^= is_mark;
            continue;
        }
        if line.trim().is_empty() {
            after_blank = true;
            continue;
        }
        let indent = indent_of(line);
        in_code = indent >= 4 && !in_list && (after_blank || in_code);
        if in_code {
            found.push((start, end));
        }
        if starts_a_list_item(line) && !in_code {
            in_list = true;
        } else if indent == 0 && after_blank {
            in_list = false;
        }
        after_blank = false;
    }
    found.extend(fence.map(|open| (open.start, text.len())));
    found
}

pub(crate) fn literal_blocks(text: &str) -> Vec<Span> {
    let mut found = Vec::new();
    let mut literal: Option<usize> = None;
    let mut delimiter: Option<&str> = None;
    for (start, line) in lines(text) {
        let end = start + line.len();
        let content = line.trim_end();
        if let Some(mark) = delimiter {
            found.push((start, end));
            if content == mark {
                delimiter = None;
            }
            continue;
        }
        let first = content.chars().next().unwrap_or(' ');
        if content.len() >= 4
            && matches!(first, '-' | '.' | '+' | '/')
            && content.trim_start_matches(first).is_empty()
            && has_partner(text, end, content)
        {
            delimiter = Some(content);
            found.push((start, end));
            continue;
        }
        if content.is_empty() {
            continue;
        }
        let indent = indent_of(line);
        if literal.is_some_and(|outer| indent > outer) {
            found.push((start, end));
            continue;
        }
        let trimmed = content.trim_start();
        literal = (trimmed.ends_with("::") || trimmed.starts_with(".. ")).then_some(indent);
        if trimmed.starts_with(".. ") || trimmed.starts_with(':') {
            found.push((start, end));
        }
    }
    found
}

fn has_partner(text: &str, from: usize, mark: &str) -> bool {
    text.get(from..)
        .unwrap_or("")
        .lines()
        .any(|line| line.trim_end() == mark)
}

#[cfg(test)]
mod tests {
    use super::{literal_blocks, markdown_code};

    fn cut(text: &str, spans: &[(usize, usize)]) -> Vec<String> {
        spans
            .iter()
            .map(|&(start, end)| text.get(start..end).unwrap().to_owned())
            .collect()
    }

    #[test]
    fn code_math_and_front_matter_are_found_in_markdown() {
        for (text, expected) in [
            ("---\na: b\n---\nc\n", vec!["---\na: b\n---\n"]),
            (
                "````md\n```\na\n```\nb\n````\nc\n",
                vec!["````md\n```\na\n```\nb\n````\n"],
            ),
            ("a\n\n    b\n    c\nd\n", vec!["    b\n", "    c\n"]),
            ("- a\n\n    b\n\nc\n\n    d\n", vec!["    d\n"]),
            ("a\n    b\n", vec![]),
            ("$$\na\n$$\nb\n", vec!["$$\n", "a\n", "$$\n"]),
            ("a `b` c\n", vec![]),
            ("~~~\na", vec!["~~~\na"]),
        ] {
            assert_eq!(cut(text, &markdown_code(text)), expected, "{text}");
        }
    }

    #[test]
    fn literal_blocks_are_found_in_other_prose() {
        for (text, expected) in [
            ("a::\n\n  b\n\n  c\nd\n", vec!["  b\n", "  c\n"]),
            (
                ".. code-block:: py\n\n   b\nd\n",
                vec![".. code-block:: py\n", "   b\n"],
            ),
            ("----\na\n----\nb\n", vec!["----\n", "a\n", "----\n"]),
            ("Title\n-----\n\na\n", vec![]),
            (":a: b\nc\n", vec![":a: b\n"]),
        ] {
            assert_eq!(cut(text, &literal_blocks(text)), expected, "{text}");
        }
    }
}
