pub(crate) const MAX_NESTING: usize = 1000;

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

const BODY_KEYWORDS: &[&[u8]] = &[b"do", b"else", b"for", b"if", b"while", b"with"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Syntax {
    Script,
    Markup,
    Plain,
}

pub(crate) fn nesting(text: &str, syntax: Syntax) -> usize {
    let deepest = match syntax {
        Syntax::Script => script(text.as_bytes()),
        Syntax::Markup => brackets(text.as_bytes(), true),
        Syntax::Plain => brackets(text.as_bytes(), false),
    };
    text.lines().map(line_depth).fold(deepest, usize::max)
}

fn line_depth(line: &str) -> usize {
    let rest = line.trim_start();
    let quotes = rest
        .bytes()
        .take_while(|byte| matches!(byte, b'>' | b' ' | b'\t'))
        .filter(|&byte| byte == b'>')
        .count();
    line.len() - rest.len() + quotes
}

fn brackets(bytes: &[u8], markup: bool) -> usize {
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
    deepest
}

fn is_void(tag: &[u8]) -> bool {
    let name: Vec<u8> = tag
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .map(u8::to_ascii_lowercase)
        .collect();
    VOID_ELEMENTS.iter().any(|void| void.as_bytes() == name)
}

fn script(bytes: &[u8]) -> usize {
    let mut chains = vec![0_usize];
    let mut depth = 0_usize;
    let mut deepest = 0_usize;
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let next = bytes.get(index + 1).copied();
        index = match byte {
            b'"' | b'\'' | b'`' => skip_string(bytes, index + 1, byte),
            b'/' if next == Some(b'/') => skip_past(bytes, index, b"\n"),
            b'/' if next == Some(b'*') => skip_past(bytes, index + 2, b"*/"),
            b'\\' => index + 2,
            b'(' | b'[' | b'{' => {
                chains.push(0);
                depth += 1;
                index + 1
            }
            b')' | b']' | b'}' => {
                if chains.len() > 1 {
                    depth -= 1 + chains.pop().unwrap_or(0);
                }
                if byte == b'}' {
                    depth -= reset(&mut chains);
                }
                index + 1
            }
            b';' => {
                depth -= reset(&mut chains);
                index + 1
            }
            _ if byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$') => {
                let end = bytes
                    .iter()
                    .skip(index)
                    .position(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$')))
                    .map_or(bytes.len(), |length| index + length);
                let word = bytes.get(index..end).unwrap_or_default();
                let member = bytes
                    .get(..index)
                    .and_then(|before| before.iter().rev().find(|c| !c.is_ascii_whitespace()))
                    == Some(&b'.');
                if !member && BODY_KEYWORDS.contains(&word) {
                    if let Some(chain) = chains.last_mut() {
                        *chain += 1;
                    }
                    depth += 1;
                }
                end
            }
            _ => index + 1,
        };
        deepest = deepest.max(depth);
    }
    deepest
}

fn reset(chains: &mut [usize]) -> usize {
    chains.last_mut().map_or(0, std::mem::take)
}

fn skip_string(bytes: &[u8], mut index: usize, quote: u8) -> usize {
    while let Some(&byte) = bytes.get(index) {
        match byte {
            b'\\' => index += 2,
            b'\n' if quote != b'`' => return index + 1,
            _ if byte == quote => return index + 1,
            _ => index += 1,
        }
    }
    index
}

fn skip_past(bytes: &[u8], index: usize, end: &[u8]) -> usize {
    bytes
        .get(index..)
        .and_then(|rest| rest.windows(end.len()).position(|window| window == end))
        .map_or(bytes.len(), |at| index + at + end.len())
}

#[cfg(test)]
mod tests {
    use super::{Syntax, nesting};

    #[test]
    fn counts_brackets_tags_indentation_and_quotes() {
        assert_eq!(nesting("x = [[[1]], [2]];\n", Syntax::Plain), 3);
        assert_eq!(
            nesting("<div><p>a<br>b<img/></p></div>\n", Syntax::Markup),
            2
        );
        assert_eq!(nesting("<div><p>a</p></div>\n", Syntax::Plain), 0);
        assert_eq!(nesting("a:\n  b:\n    c: 1\n", Syntax::Plain), 4);
        assert_eq!(nesting(">>> quoted\n", Syntax::Markup), 3);
    }

    #[test]
    fn counts_statement_bodies_without_braces_in_scripts() {
        let loops = "for (let i = 0; i < 1; i++) ".repeat(50);
        assert_eq!(nesting(&format!("{loops}x++;\n"), Syntax::Script), 51);
        assert_eq!(
            nesting(
                "if (a) b(); else if (c) d();\nfor (;;) {}\n",
                Syntax::Script
            ),
            3
        );
        assert_eq!(
            nesting(
                "for(i=0;i<n;i++){if(x){y()}}\nwhile (a) { b(); }\n",
                Syntax::Script
            ),
            5
        );
        assert_eq!(
            nesting(
                "s = \"((((\"; // ((((\n/* [[[ */ t = '{{{';\n",
                Syntax::Script
            ),
            0
        );
        assert_eq!(nesting("a.if.for.while = 1;\n", Syntax::Script), 0);
    }
}
