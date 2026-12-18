pub(crate) const MAX_NESTING: usize = 1000;

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub(crate) fn nesting(text: &str, markup: bool) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0_usize;
    let mut deepest = 0_usize;
    for (index, &byte) in bytes.iter().enumerate() {
        let next = bytes.get(index + 1).copied();
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b'<' if markup && next == Some(b'/') => depth = depth.saturating_sub(1),
            b'<' if markup && next.is_some_and(|c| c.is_ascii_alphabetic()) => {
                if !is_void(bytes.get(index + 1..).unwrap_or_default()) {
                    depth += 1;
                }
            }
            b'/' if markup && next == Some(b'>') => depth = depth.saturating_sub(1),
            _ => {}
        }
        deepest = deepest.max(depth);
    }
    let lines = text.lines().map(|line| {
        let rest = line.trim_start();
        let quotes = rest
            .bytes()
            .take_while(|byte| matches!(byte, b'>' | b' ' | b'\t'))
            .filter(|&byte| byte == b'>')
            .count();
        line.len() - rest.len() + quotes
    });
    lines.fold(deepest, usize::max)
}

fn is_void(tag: &[u8]) -> bool {
    let name: Vec<u8> = tag
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .map(u8::to_ascii_lowercase)
        .collect();
    VOID_ELEMENTS.iter().any(|void| void.as_bytes() == name)
}

#[cfg(test)]
mod tests {
    use super::nesting;

    #[test]
    fn counts_brackets_tags_indentation_and_quotes() {
        assert_eq!(nesting("x = [[[1]], [2]];\n", false), 3);
        assert_eq!(nesting("<div><p>a<br>b<img/></p></div>\n", true), 2);
        assert_eq!(nesting("<div><p>a</p></div>\n", false), 0);
        assert_eq!(nesting("a:\n  b:\n    c: 1\n", false), 4);
        assert_eq!(nesting(">>> quoted\n", false), 3);
        assert_eq!(nesting("for(i=0;i<n;i++){}\n", false), 1);
    }
}
